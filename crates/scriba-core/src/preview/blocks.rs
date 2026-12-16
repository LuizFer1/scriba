use super::spans::{InlineSpan, SpanKind, mark_spans};
use super::{Block, BlockKind, Container, Image, InlineStyle, Link, Role, Segment};
use std::ops::Range;

use pulldown_cmark::{
    Alignment, BrokenLink, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd,
};

pub(super) fn parser_options() -> Options {
    Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// Tira do fim do intervalo as quebras de linha, que não pertencem ao bloco.
pub(super) fn trim_line_end(source: &str, range: Range<usize>) -> Range<usize> {
    let trimmed = source[range.clone()].trim_end_matches(['\n', '\r']);
    range.start..range.start + trimmed.len()
}

/// Bloco de texto em construção: junta o conteúdo e deixa os buracos entre
/// eventos como marcadores.
struct OpenBlock {
    range: Range<usize>,
    kind: BlockKind,
    segments: Vec<Segment>,
    cursor: usize,
    styles: Vec<InlineStyle>,
    links: Vec<Link>,
    images: Vec<Image>,
    /// Parágrafo sem evento próprio (item de lista "apertado"): o fim cresce a
    /// cada evento.
    implicit: bool,
}

impl OpenBlock {
    fn new(range: Range<usize>, kind: BlockKind) -> Self {
        Self {
            cursor: range.start,
            range,
            kind,
            segments: Vec::new(),
            styles: vec![InlineStyle::default()],
            links: Vec::new(),
            images: Vec::new(),
            implicit: false,
        }
    }

    fn style(&self) -> InlineStyle {
        self.styles.last().copied().unwrap_or_default()
    }

    fn push(&mut self, range: Range<usize>, role: Role, style: InlineStyle) {
        let range = range.start.max(self.cursor)..range.end.min(self.range.end);
        if range.start >= range.end {
            return;
        }
        if self.cursor < range.start {
            self.push_raw(
                self.cursor..range.start,
                Role::Marker,
                InlineStyle::default(),
            );
        }
        self.push_raw(range, role, style);
    }

    fn push_raw(&mut self, range: Range<usize>, role: Role, style: InlineStyle) {
        self.cursor = range.end;
        push_segment(&mut self.segments, range, role, style);
    }

    fn content(&mut self, range: Range<usize>) {
        let style = self.style();
        self.push(range, Role::Content, style);
    }

    /// Código inline: as crases (e o espaço de preenchimento) são marcadores.
    fn inline_code(&mut self, source: &str, range: Range<usize>) {
        let inner = code_body(source, range.clone());
        if inner.is_empty() {
            self.push(range, Role::Marker, InlineStyle::default());
            return;
        }
        let style = InlineStyle {
            code: true,
            ..self.style()
        };
        self.push(inner.clone(), Role::Content, style);
        self.push(inner.end..range.end, Role::Marker, InlineStyle::default());
    }

    fn finish(mut self, source: &str, containers: Vec<Container>) -> Block {
        if self.implicit {
            self.range = trim_line_end(source, self.range);
        }
        if self.cursor < self.range.end {
            self.push_raw(
                self.cursor..self.range.end,
                Role::Marker,
                InlineStyle::default(),
            );
        }
        clip_segments(&mut self.segments, &self.range);
        Block {
            range: self.range,
            kind: self.kind,
            containers,
            segments: self.segments,
            links: self.links,
            images: self.images,
        }
    }
}

/// Junta o segmento ao anterior quando os dois têm o mesmo papel e estilo.
pub(super) fn push_segment(
    segments: &mut Vec<Segment>,
    range: Range<usize>,
    role: Role,
    style: InlineStyle,
) {
    if range.start >= range.end {
        return;
    }
    if let Some(last) = segments.last_mut()
        && last.role == role
        && last.style == style
        && last.range.end == range.start
    {
        last.range.end = range.end;
        return;
    }
    segments.push(Segment { range, role, style });
}

pub(super) fn clip_segments(segments: &mut Vec<Segment>, range: &Range<usize>) {
    for segment in segments.iter_mut() {
        segment.range.start = segment.range.start.clamp(range.start, range.end);
        segment.range.end = segment.range.end.clamp(range.start, range.end);
    }
    segments.retain(|segment| segment.range.start < segment.range.end);
}

/// O texto de um código inline: sem as crases e o espaço de preenchimento.
pub(super) fn code_body(source: &str, range: Range<usize>) -> Range<usize> {
    let text = &source[range.clone()];
    let ticks = text.len() - text.trim_start_matches('`').len();
    let inner = range.start + ticks..range.end.saturating_sub(ticks);
    if inner.start >= inner.end {
        return range.start..range.start;
    }
    let body = &source[inner.clone()];
    if body.len() > 2 && body.starts_with(' ') && body.ends_with(' ') && body.trim() != "" {
        return inner.start + 1..inner.end - 1;
    }
    inner
}

/// Percorre os eventos do parser montando os blocos.
pub(super) struct Walker<'a> {
    source: &'a str,
    blocks: Vec<Block>,
    containers: Vec<Container>,
    open: Option<OpenBlock>,
    /// Profundidade de um bloco tratado como texto cru (tabela, HTML…).
    raw_depth: usize,
    /// Com `true`, cada célula de tabela vira um bloco.
    cells: bool,
    /// Com `true`, `[texto][ref]` num trecho procura a definição no documento todo.
    pub(super) references: bool,
    /// Início da imagem aberta, para recolher o texto alternativo.
    image: Option<usize>,
    pub(super) aligns: Vec<Alignment>,
    pub(super) rows: Vec<Vec<Block>>,
}

impl<'a> Walker<'a> {
    pub(super) fn new(source: &'a str, cells: bool) -> Self {
        Self {
            source,
            blocks: Vec::new(),
            containers: Vec::new(),
            open: None,
            raw_depth: 0,
            cells,
            references: false,
            image: None,
            aligns: Vec::new(),
            rows: Vec::new(),
        }
    }

    /// Analisa `source[range]`, com posições relativas ao documento inteiro.
    pub(super) fn run(&mut self, range: Range<usize>) {
        let base = range.start;
        let source = self.source;
        let references = self.references;
        // Um trecho (as células de uma tabela) não enxerga os `[ref]: url` do
        // resto do documento.
        let mut document = None;
        let resolve = |link: BrokenLink<'a>| {
            if !references || !source.contains("]:") {
                return None;
            }
            let document =
                document.get_or_insert_with(|| Parser::new_ext(source, parser_options()));
            let definition = document.reference_definitions().get(&link.reference)?;
            Some((definition.dest.to_string().into(), "".into()))
        };
        let parser =
            Parser::new_with_broken_link_callback(&source[range], parser_options(), Some(resolve));
        for (event, found) in parser.into_offset_iter() {
            self.event(event, found.start + base..found.end + base);
        }
        self.close();
    }

    fn close(&mut self) {
        if let Some(block) = self.open.take() {
            self.blocks
                .push(block.finish(self.source, self.containers.clone()));
        }
    }

    fn close_implicit(&mut self) {
        if self.open.as_ref().is_some_and(|block| block.implicit) {
            self.close();
        }
    }

    /// Devolve o bloco aberto ou abre um parágrafo implícito, que é o caso do
    /// texto de um item de lista "apertado".
    fn inline(&mut self, range: &Range<usize>) -> &mut OpenBlock {
        let block = self.open.get_or_insert_with(|| {
            let mut block = OpenBlock::new(range.start..range.start, BlockKind::Paragraph);
            block.implicit = true;
            block
        });
        if block.implicit {
            block.range.end = block.range.end.max(range.end);
        }
        block
    }

    fn open(&mut self, range: Range<usize>, kind: BlockKind) {
        self.close();
        self.open = Some(OpenBlock::new(trim_line_end(self.source, range), kind));
    }

    fn push_style(&mut self, range: &Range<usize>, change: impl FnOnce(&mut InlineStyle)) {
        let block = self.inline(range);
        let mut style = block.style();
        change(&mut style);
        block.styles.push(style);
    }

    fn event(&mut self, event: Event<'_>, range: Range<usize>) {
        if self.raw_depth > 0 {
            match event {
                Event::Start(_) => self.raw_depth += 1,
                Event::End(_) => self.raw_depth -= 1,
                _ => {}
            }
            return;
        }
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::TaskListMarker(done) => {
                if let Some(Container::ListItem { task, .. }) = self.containers.last_mut() {
                    *task = Some(done);
                }
            }
            Event::Rule => {
                self.close_implicit();
                let range = trim_line_end(self.source, range);
                let mut block = OpenBlock::new(range.clone(), BlockKind::Rule);
                block.push(range, Role::Marker, InlineStyle::default());
                self.blocks
                    .push(block.finish(self.source, self.containers.clone()));
            }
            Event::Code(_) => {
                let source = self.source;
                self.inline(&range).inline_code(source, range);
            }
            Event::Text(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_) => {
                self.inline(&range).content(range);
            }
        }
    }

    fn start(&mut self, tag: Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::Paragraph => self.open(range, BlockKind::Paragraph),
            Tag::Heading { level, .. } => {
                self.open(range, BlockKind::Heading(heading_level(level)));
            }
            Tag::CodeBlock(kind) => {
                let language = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .map(str::to_owned)
                        .filter(|language| !language.is_empty()),
                    pulldown_cmark::CodeBlockKind::Indented => None,
                };
                self.open(range, BlockKind::CodeBlock { language });
                if let Some(block) = self.open.as_mut() {
                    block.styles[0].code = true;
                }
            }
            Tag::BlockQuote(_) => {
                self.close_implicit();
                self.containers.push(Container::Quote);
            }
            Tag::List(_) => self.close_implicit(),
            Tag::Item => {
                self.close_implicit();
                let marker = self.source[range].trim_start();
                let ordered = marker.starts_with(|c: char| c.is_ascii_digit());
                self.containers.push(Container::ListItem {
                    ordered,
                    task: None,
                });
            }
            Tag::Emphasis => self.push_style(&range, |style| style.italic = true),
            Tag::Strong => self.push_style(&range, |style| style.bold = true),
            Tag::Strikethrough => self.push_style(&range, |style| style.strikethrough = true),
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => {
                let wiki = matches!(link_type, LinkType::WikiLink { .. });
                self.push_style(&range, |style| {
                    style.link = true;
                    style.wikilink = wiki;
                });
                self.inline(&range).links.push(Link {
                    range,
                    target: dest_url.into_string(),
                    wiki,
                });
            }
            Tag::Image { dest_url, .. } => {
                self.push_style(&range, |_| {});
                let embed = self.source[range.clone()].starts_with("![[");
                self.image = Some(range.start);
                self.inline(&range).images.push(Image {
                    range,
                    target: dest_url.into_string(),
                    alt: String::new(),
                    embed,
                });
            }
            Tag::Table(aligns) if self.cells => self.aligns = aligns,
            Tag::TableHead | Tag::TableRow if self.cells => self.rows.push(Vec::new()),
            Tag::TableCell if self.cells => self.open(range, BlockKind::Paragraph),
            Tag::Table(_) | Tag::HtmlBlock | Tag::MetadataBlock(_) | Tag::FootnoteDefinition(_) => {
                self.close();
                let range = trim_line_end(self.source, range);
                let mut block = OpenBlock::new(range.clone(), BlockKind::Raw);
                block.content(range);
                self.blocks
                    .push(block.finish(self.source, self.containers.clone()));
                self.raw_depth = 1;
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock => self.close(),
            TagEnd::TableCell if self.cells => {
                if let Some(block) = self.open.take()
                    && let Some(row) = self.rows.last_mut()
                {
                    row.push(block.finish(self.source, self.containers.clone()));
                }
            }
            TagEnd::BlockQuote(_) => {
                self.close_implicit();
                self.containers.pop();
            }
            TagEnd::List(_) => self.close_implicit(),
            TagEnd::Item => {
                // Item "apertado": o texto vem direto no item, sem parágrafo.
                self.close();
                self.containers.pop();
            }
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image => {
                let source = self.source;
                let image = if matches!(tag, TagEnd::Image) {
                    self.image.take()
                } else {
                    None
                };
                if let Some(block) = self.open.as_mut() {
                    if let Some(start) = image
                        && let Some(image) =
                            block.images.iter_mut().find(|i| i.range.start == start)
                    {
                        image.alt = block
                            .segments
                            .iter()
                            .filter(|segment| {
                                segment.role == Role::Content && segment.range.start >= start
                            })
                            .map(|segment| &source[segment.range.clone()])
                            .collect();
                    }
                    if block.styles.len() > 1 {
                        block.styles.pop();
                    }
                }
            }
            _ => {}
        }
    }
}

/// Divide o Markdown em blocos e segmentos.
pub fn analyze(source: &str) -> Vec<Block> {
    analyze_marked(source, &mark_spans(source))
}

/// Como [`analyze`], com os realces e comentários já calculados.
pub fn analyze_marked(source: &str, marks: &[InlineSpan]) -> Vec<Block> {
    let mut walker = Walker::new(source, false);
    walker.run(0..source.len());
    for block in &mut walker.blocks {
        if !marks.is_empty() {
            apply_marks(&mut block.segments, marks);
        }
        hide_block_ids(source, &mut block.segments);
    }
    walker.blocks
}

/// O `^id` no fim da linha, com o espaço que o precede, vira marcador. Um
/// segmento de código ou um `^` no meio do texto não contam.
fn hide_block_ids(source: &str, segments: &mut Vec<Segment>) {
    let mut out = Vec::with_capacity(segments.len());
    for segment in segments.drain(..) {
        let hidden = (segment.role == Role::Content && !segment.style.code)
            .then(|| block_id_start(source, &segment.range))
            .flatten();
        match hidden {
            Some(start) => {
                push_segment(
                    &mut out,
                    segment.range.start..start,
                    Role::Content,
                    segment.style,
                );
                push_segment(
                    &mut out,
                    start..segment.range.end,
                    Role::Marker,
                    InlineStyle::default(),
                );
            }
            None => out.push(segment),
        }
    }
    *segments = out;
}

/// Onde começa, dentro de `range`, o espaço e o `^id` que fecham a linha.
fn block_id_start(source: &str, range: &Range<usize>) -> Option<usize> {
    let text = &source[range.clone()];
    if !text.contains('^') || !source[range.end..].split('\n').next()?.trim().is_empty() {
        return None;
    }
    let end = range.start + text.trim_end().len();
    let line_start = source[..end].rfind('\n').map_or(0, |at| at + 1);
    let line = &source[line_start..end];
    let id = crate::links::block_id(line)?;
    let spaces = line[..id.start].trim_end().len() + line_start;
    (id.start + line_start >= range.start).then_some(spaces.max(range.start))
}

/// Divide os segmentos de conteúdo (fora de código) nos realces e comentários:
/// `==` e `%%` viram marcadores e o miolo ganha o estilo.
fn apply_marks(segments: &mut Vec<Segment>, marks: &[InlineSpan]) {
    let mut out = Vec::with_capacity(segments.len());
    for segment in segments.drain(..) {
        let first = marks.partition_point(|mark| mark.range.end <= segment.range.start);
        let hits: Vec<_> = marks[first..]
            .iter()
            .take_while(|mark| mark.range.start < segment.range.end)
            .collect();
        if segment.style.code {
            // Código dentro de um comentário também é comentário.
            let mut segment = segment;
            segment.style.comment |= hits.iter().any(|mark| {
                mark.kind == SpanKind::Comment
                    && mark.content.start <= segment.range.start
                    && segment.range.end <= mark.content.end
            });
            out.push(segment);
            continue;
        }
        if segment.role != Role::Content || hits.is_empty() {
            out.push(segment);
            continue;
        }
        let mut cuts = vec![segment.range.start, segment.range.end];
        for mark in &hits {
            cuts.extend([
                mark.range.start,
                mark.content.start,
                mark.content.end,
                mark.range.end,
            ]);
        }
        cuts.retain(|cut| (segment.range.start..=segment.range.end).contains(cut));
        cuts.sort_unstable();
        cuts.dedup();
        for piece in cuts.windows(2) {
            let range = piece[0]..piece[1];
            match covering_mark(&hits, &range) {
                None => push_segment(&mut out, range, Role::Content, segment.style),
                Some(mark)
                    if mark.content.start <= range.start && range.end <= mark.content.end =>
                {
                    let mut style = segment.style;
                    match mark.kind {
                        SpanKind::Comment => style.comment = true,
                        _ => style.highlight = true,
                    }
                    push_segment(&mut out, range, Role::Content, style);
                }
                Some(_) => push_segment(&mut out, range, Role::Marker, InlineStyle::default()),
            }
        }
    }
    *segments = out;
}

/// A marca que cobre `range`. Um comentário vence o realce em volta dele:
/// em `==a %%b%% c==` o `b` some na Leitura.
fn covering_mark<'a>(hits: &[&'a InlineSpan], range: &Range<usize>) -> Option<&'a InlineSpan> {
    let covers =
        |mark: &&&InlineSpan| mark.range.start <= range.start && range.end <= mark.range.end;
    let comment = hits
        .iter()
        .filter(covers)
        .find(|mark| mark.kind == SpanKind::Comment);
    comment.or_else(|| hits.iter().find(covers)).copied()
}

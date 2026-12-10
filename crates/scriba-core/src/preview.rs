//! Modelo do live preview, independente de interface.
//!
//! [`analyze`] divide o Markdown em blocos de texto e, dentro de cada bloco, em
//! segmentos que apontam para o texto de origem. Um segmento é conteúdo (o que
//! o leitor vê) ou marcador (`**`, `## `, `](url)`…), que o editor esconde
//! enquanto o cursor está fora do bloco.
//!
//! [`units`] completa os blocos com o que fica entre eles (marcadores de lista
//! e citação, linhas em branco, quebras de linha), de modo que as unidades
//! cobrem o documento inteiro e o cursor alcança qualquer byte.
//!
//! [`DisplayText`] monta o texto exibido de um bloco ou unidade e converte
//! posições entre origem e exibição, que é o que o editor precisa para
//! posicionar o cursor.

use crate::tasks::FieldKey;
use std::ops::Range;

use pulldown_cmark::{
    Alignment, BrokenLink, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd,
};

/// Caractere que representa, no texto exibido, um objeto (imagem).
pub const OBJECT: char = '\u{FFFC}';

/// Formatação acumulada de um trecho de conteúdo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub link: bool,
    pub wikilink: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Texto que aparece sempre.
    Content,
    /// Sintaxe do Markdown, visível só quando o bloco está revelado.
    Marker,
}

/// Trecho contíguo do texto de origem dentro de um bloco.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub range: Range<usize>,
    pub role: Role,
    pub style: InlineStyle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading(u8),
    CodeBlock {
        language: Option<String>,
    },
    Rule,
    /// Bloco ainda sem tratamento próprio (tabela, HTML, frontmatter…):
    /// mostrado como texto de origem.
    Raw,
}

/// Contêiner em volta de um bloco, do mais externo para o mais interno.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Container {
    Quote,
    ListItem {
        ordered: bool,
        /// `Some(feito)` quando o item é uma tarefa (`- [ ]` / `- [x]`).
        task: Option<bool>,
    },
}

/// Link dentro de um bloco.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Intervalo do link inteiro na origem, marcadores inclusive.
    pub range: Range<usize>,
    /// URL, ou o alvo do wikilink.
    pub target: String,
    pub wiki: bool,
}

/// Imagem (`![alt](caminho)`) ou embed (`![[alvo]]`) dentro de um bloco.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub range: Range<usize>,
    pub target: String,
    pub alt: String,
    /// Escrito como `![[…]]`.
    pub embed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Intervalo do bloco no texto de origem, sem a quebra de linha final.
    pub range: Range<usize>,
    pub kind: BlockKind,
    pub containers: Vec<Container>,
    /// Segmentos em ordem, cobrindo `range` sem buracos nem sobreposição.
    pub segments: Vec<Segment>,
    pub links: Vec<Link>,
    pub images: Vec<Image>,
}

fn parser_options() -> Options {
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
fn trim_line_end(source: &str, range: Range<usize>) -> Range<usize> {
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
fn push_segment(segments: &mut Vec<Segment>, range: Range<usize>, role: Role, style: InlineStyle) {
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

fn clip_segments(segments: &mut Vec<Segment>, range: &Range<usize>) {
    for segment in segments.iter_mut() {
        segment.range.start = segment.range.start.clamp(range.start, range.end);
        segment.range.end = segment.range.end.clamp(range.start, range.end);
    }
    segments.retain(|segment| segment.range.start < segment.range.end);
}

/// O texto de um código inline: sem as crases e o espaço de preenchimento.
fn code_body(source: &str, range: Range<usize>) -> Range<usize> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanKind {
    Bold,
    Italic,
    Strikethrough,
    Code,
    Link,
    WikiLink,
}

/// Um trecho formatado: o intervalo inteiro e o que há entre os marcadores.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineSpan {
    pub kind: SpanKind,
    pub range: Range<usize>,
    pub content: Range<usize>,
}

/// O que há entre os marcadores. Os eventos dos filhos não bastam: a barra de
/// um escape (`\#`) fica fora deles.
fn span_content(
    source: &str,
    kind: SpanKind,
    range: &Range<usize>,
    children: Option<Range<usize>>,
) -> Range<usize> {
    let marker = match kind {
        SpanKind::Bold => 2,
        SpanKind::Italic => 1,
        SpanKind::Strikethrough => {
            range.len() - source[range.clone()].trim_start_matches('~').len()
        }
        // `[texto](alvo)`: só o fim do texto depende dos filhos.
        SpanKind::Link => {
            let start = range.start + 1;
            return start..children.map_or(start, |children| children.end.max(start));
        }
        SpanKind::WikiLink | SpanKind::Code => {
            let start = range.start + 1;
            return children.unwrap_or(start..start);
        }
    };
    range.start + marker..range.end - marker
}

/// Todos os trechos formatados do documento, inclusive os aninhados.
pub fn inline_spans(source: &str) -> Vec<InlineSpan> {
    struct Open {
        kind: Option<SpanKind>,
        range: Range<usize>,
        content: Option<Range<usize>>,
    }
    // O conteúdo de quem está aberto vai do primeiro ao último filho.
    fn cover(open: &mut [Open], child: &Range<usize>) {
        for parent in open {
            let content = parent.content.get_or_insert_with(|| child.clone());
            content.start = content.start.min(child.start);
            content.end = content.end.max(child.end);
        }
    }

    let mut spans = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    for (event, range) in Parser::new_ext(source, parser_options()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                cover(&mut open, &range);
                let kind = match tag {
                    Tag::Strong => Some(SpanKind::Bold),
                    Tag::Emphasis => Some(SpanKind::Italic),
                    Tag::Strikethrough => Some(SpanKind::Strikethrough),
                    Tag::Link {
                        link_type: LinkType::WikiLink { .. },
                        ..
                    } => Some(SpanKind::WikiLink),
                    Tag::Link { .. } => Some(SpanKind::Link),
                    _ => None,
                };
                open.push(Open {
                    kind,
                    range,
                    content: None,
                });
            }
            Event::End(_) => {
                if let Some(done) = open.pop()
                    && let Some(kind) = done.kind
                {
                    spans.push(InlineSpan {
                        kind,
                        content: span_content(source, kind, &done.range, done.content),
                        range: done.range,
                    });
                }
            }
            Event::Code(_) => {
                cover(&mut open, &range);
                spans.push(InlineSpan {
                    kind: SpanKind::Code,
                    content: code_body(source, range.clone()),
                    range,
                });
            }
            _ => cover(&mut open, &range),
        }
    }
    spans
}

/// Percorre os eventos do parser montando os blocos.
struct Walker<'a> {
    source: &'a str,
    blocks: Vec<Block>,
    containers: Vec<Container>,
    open: Option<OpenBlock>,
    /// Profundidade de um bloco tratado como texto cru (tabela, HTML…).
    raw_depth: usize,
    /// Com `true`, cada célula de tabela vira um bloco.
    cells: bool,
    /// Com `true`, `[texto][ref]` num trecho procura a definição no documento todo.
    references: bool,
    /// Início da imagem aberta, para recolher o texto alternativo.
    image: Option<usize>,
    aligns: Vec<Alignment>,
    rows: Vec<Vec<Block>>,
}

impl<'a> Walker<'a> {
    fn new(source: &'a str, cells: bool) -> Self {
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
    fn run(&mut self, range: Range<usize>) {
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
    let mut walker = Walker::new(source, false);
    walker.run(0..source.len());
    walker.blocks
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnAlign {
    None,
    Left,
    Center,
    Right,
}

/// Células de uma tabela; cada uma é um bloco com seus segmentos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableModel {
    pub aligns: Vec<ColumnAlign>,
    /// A primeira linha é o cabeçalho.
    pub rows: Vec<Vec<Block>>,
}

/// As células de uma unidade [`UnitKind::Table`].
pub fn table(source: &str, unit: &Unit) -> Option<TableModel> {
    table_in(source, unit.range.clone(), true)
}

fn table_in(source: &str, range: Range<usize>, references: bool) -> Option<TableModel> {
    let mut walker = Walker::new(source, true);
    walker.references = references;
    walker.run(range);
    let aligns = walker
        .aligns
        .iter()
        .map(|align| match align {
            Alignment::None => ColumnAlign::None,
            Alignment::Left => ColumnAlign::Left,
            Alignment::Center => ColumnAlign::Center,
            Alignment::Right => ColumnAlign::Right,
        })
        .collect();
    (!walker.rows.is_empty()).then_some(TableModel {
        aligns,
        rows: walker.rows,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitKind {
    /// Linha sem conteúdo (em branco ou só com marcadores).
    Blank,
    Paragraph,
    Heading(u8),
    Code {
        language: Option<String>,
    },
    Rule,
    Table,
    Frontmatter,
    /// Texto mostrado como está (HTML, definição de link, nota de rodapé).
    Raw,
}

/// Marcador que abre um item de lista.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListMarker {
    Bullet,
    /// O número como foi escrito, com o delimitador (`3.`).
    Ordered(String),
    Task {
        done: bool,
        /// Posição do caractere entre os colchetes.
        state: Range<usize>,
    },
}

/// Pedaço do documento que o editor desenha como uma linha ou bloco próprio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// Linhas inteiras, com a quebra final. As unidades cobrem o documento.
    pub range: Range<usize>,
    pub kind: UnitKind,
    pub quote_depth: u8,
    pub list_depth: u8,
    /// Presente quando a unidade abre um item de lista.
    pub marker: Option<ListMarker>,
    /// Cobrem `range` sem buracos nem sobreposição.
    pub segments: Vec<Segment>,
    pub links: Vec<Link>,
    pub images: Vec<Image>,
}

impl Unit {
    fn empty(range: Range<usize>) -> Self {
        Self {
            range,
            kind: UnitKind::Blank,
            quote_depth: 0,
            list_depth: 0,
            marker: None,
            segments: Vec::new(),
            links: Vec::new(),
            images: Vec::new(),
        }
    }

    /// O intervalo sem a quebra de linha final: onde o cursor pode ficar.
    pub fn body(&self, source: &str) -> Range<usize> {
        let text = &source[self.range.clone()];
        let end = text
            .strip_suffix('\n')
            .map_or(text, |text| text.strip_suffix('\r').unwrap_or(text));
        self.range.start..self.range.start + end.len()
    }

    /// Quantos bytes do começo da unidade são recuo e marcadores de citação,
    /// lista, tarefa e título, com os espaços que os separam do texto.
    pub fn prefix_len(&self, source: &str) -> usize {
        let line = &source[self.body(source)];
        let len = parse_prefix(line, self.range.start).len;
        if !matches!(self.kind, UnitKind::Heading(_)) {
            return len;
        }
        let rest = &line[len..];
        let title = rest.trim_start_matches('#');
        // Um título sublinhado (`===`) pode começar por `#` sem ser marcador.
        let spaced = title.is_empty() || title.starts_with([' ', '\t', '\r', '\n']);
        if title.len() == rest.len() || !spaced {
            return len;
        }
        line.len() - title.trim_start_matches([' ', '\t']).len()
    }

    /// Só imagens ou embeds, sem texto em volta.
    pub fn is_media_only(&self, source: &str) -> bool {
        !self.images.is_empty()
            && self
                .segments
                .iter()
                .filter(|segment| segment.role == Role::Content)
                .all(|segment| {
                    source[segment.range.clone()].char_indices().all(|(at, c)| {
                        let at = segment.range.start + at;
                        c.is_whitespace()
                            || self.images.iter().any(|image| image.range.contains(&at))
                    })
                })
    }
}

/// Marcadores no começo de uma linha: citações, lista e tarefa.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinePrefix {
    pub quote_depth: u8,
    /// Bytes até o fim dos marcadores de citação.
    pub quote_len: usize,
    /// Espaços e tabulações entre a citação e o marcador de lista.
    pub indent: usize,
    pub marker: Option<ListMarker>,
    /// Bytes até o começo do texto.
    pub len: usize,
}

/// Os marcadores no começo de `line`, que não traz a quebra. As posições são
/// relativas à linha.
pub fn line_prefix(line: &str) -> LinePrefix {
    parse_prefix(line, 0)
}

/// `at` é a posição de `line` no documento.
fn parse_prefix(line: &str, at: usize) -> LinePrefix {
    let mut prefix = LinePrefix::default();
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches([' ', '\t']);
        prefix.indent = rest.len() - trimmed.len();
        rest = trimmed;
        let Some(after) = rest.strip_prefix('>') else {
            break;
        };
        prefix.quote_depth = prefix.quote_depth.saturating_add(1);
        rest = after.strip_prefix(' ').unwrap_or(after);
        prefix.quote_len = line.len() - rest.len();
    }

    let separated = |text: &str| text.is_empty() || text.starts_with([' ', '\t', '\r', '\n']);
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let marker = if let Some(after) = rest.strip_prefix(['-', '*', '+']) {
        separated(after).then_some((ListMarker::Bullet, after))
    } else if (1..=9).contains(&digits) {
        rest[digits..]
            .strip_prefix(['.', ')'])
            .filter(|after| separated(after))
            .map(|after| (ListMarker::Ordered(rest[..=digits].to_owned()), after))
    } else {
        None
    };
    if let Some((mut marker, after)) = marker {
        rest = after.trim_start_matches([' ', '\t']);
        let mut chars = rest.chars();
        if let (Some('['), Some(state @ (' ' | 'x' | 'X')), Some(']')) =
            (chars.next(), chars.next(), chars.next())
            && separated(chars.as_str())
        {
            let state_at = at + (line.len() - rest.len()) + 1;
            marker = ListMarker::Task {
                done: state != ' ',
                state: state_at..state_at + 1,
            };
            rest = chars.as_str().trim_start_matches([' ', '\t']);
        }
        prefix.marker = Some(marker);
    }
    prefix.len = line.len() - rest.len();
    prefix
}

fn line_start(source: &str, offset: usize) -> usize {
    source[..offset].rfind('\n').map_or(0, |at| at + 1)
}

/// Fim da linha que contém `offset`, com a quebra.
fn line_end(source: &str, offset: usize) -> usize {
    source[offset..]
        .find('\n')
        .map_or(source.len(), |at| offset + at + 1)
}

/// Unidades para um trecho que nenhum bloco cobre, uma por linha.
fn gap_units(source: &str, gap: Range<usize>, units: &mut Vec<Unit>) {
    let mut start = gap.start;
    while start < gap.end {
        let end = line_end(source, start).min(gap.end);
        let mut unit = Unit::empty(start..end);
        let body = unit.body(source);
        let prefix = parse_prefix(&source[body.clone()], start);
        let blank = source[start + prefix.len..body.end].trim().is_empty();
        unit.quote_depth = prefix.quote_depth;
        if prefix.marker.is_some() {
            unit.list_depth = u8::try_from(prefix.indent / 2 + 1).unwrap_or(u8::MAX);
        }
        unit.marker = prefix.marker;
        let style = InlineStyle::default();
        if blank {
            push_segment(&mut unit.segments, start..end, Role::Marker, style);
        } else {
            unit.kind = UnitKind::Raw;
            push_segment(&mut unit.segments, body.clone(), Role::Content, style);
            push_segment(&mut unit.segments, body.end..end, Role::Marker, style);
        }
        units.push(unit);
        start = end;
    }
}

/// Tira do conteúdo de um bloco de código a quebra antes da cerca de
/// fechamento, que senão vira uma linha vazia no preview.
fn hide_last_newline(source: &str, segments: &mut Vec<Segment>) {
    let Some(ix) = segments
        .iter()
        .rposition(|segment| segment.role == Role::Content)
    else {
        return;
    };
    let range = segments[ix].range.clone();
    let trimmed = trim_line_end(source, range.clone());
    if trimmed.end < range.end {
        segments[ix].range.end = trimmed.end;
        segments.insert(
            ix + 1,
            Segment {
                range: trimmed.end..range.end,
                role: Role::Marker,
                style: InlineStyle::default(),
            },
        );
        segments.retain(|segment| segment.range.start < segment.range.end);
    }
}

/// Divide o documento inteiro em unidades contíguas.
///
/// Há sempre pelo menos uma, e um texto terminado em quebra de linha ganha uma
/// unidade vazia no fim, onde o cursor fica.
pub fn units(source: &str) -> Vec<Unit> {
    let blocks = analyze(source);
    let mut units = Vec::with_capacity(blocks.len() * 2 + 1);
    let mut cursor = 0;
    let mut blocks = blocks.into_iter().peekable();
    while let Some(block) = blocks.next() {
        if block.range.end <= cursor {
            continue;
        }
        let start = line_start(source, block.range.start).max(cursor);
        gap_units(source, cursor..start, &mut units);
        let mut end = line_end(source, block.range.end);
        if let Some(next) = blocks.peek()
            && next.range.start < end
        {
            end = next.range.start.max(start);
        }
        if end <= start {
            continue;
        }

        let first_line = &source[start..line_end(source, start).min(end)];
        let prefix = parse_prefix(first_line.trim_end_matches(['\n', '\r']), start);
        let quote_depth = block
            .containers
            .iter()
            .filter(|container| **container == Container::Quote)
            .count();
        let list_depth = block.containers.len() - quote_depth;

        let style = InlineStyle::default();
        let mut segments = Vec::with_capacity(block.segments.len() + 2);
        push_segment(
            &mut segments,
            start..block.range.start.max(start),
            Role::Marker,
            style,
        );
        for segment in block.segments {
            push_segment(&mut segments, segment.range, segment.role, segment.style);
        }
        push_segment(&mut segments, block.range.end..end, Role::Marker, style);
        clip_segments(&mut segments, &(start..end));

        let kind = match block.kind {
            BlockKind::Paragraph => UnitKind::Paragraph,
            BlockKind::Heading(level) => UnitKind::Heading(level),
            BlockKind::CodeBlock { language } => {
                hide_last_newline(source, &mut segments);
                UnitKind::Code { language }
            }
            BlockKind::Rule => UnitKind::Rule,
            BlockKind::Raw if table_in(source, start..end, false).is_some() => UnitKind::Table,
            BlockKind::Raw if start == 0 && source.starts_with("---") => UnitKind::Frontmatter,
            BlockKind::Raw => UnitKind::Raw,
        };
        units.push(Unit {
            range: start..end,
            kind,
            quote_depth: u8::try_from(quote_depth).unwrap_or(u8::MAX),
            list_depth: u8::try_from(list_depth).unwrap_or(u8::MAX),
            marker: prefix.marker.filter(|_| list_depth > 0),
            segments,
            links: block.links,
            images: block.images,
        });
        cursor = end;
    }
    gap_units(source, cursor..source.len(), &mut units);
    if source.is_empty() || source.ends_with('\n') {
        units.push(Unit::empty(source.len()..source.len()));
    }
    units
}

/// Índice da unidade onde fica o cursor na posição `offset`.
pub fn unit_at(units: &[Unit], offset: usize) -> usize {
    units
        .partition_point(|unit| unit.range.end <= offset)
        .min(units.len().saturating_sub(1))
}

/// Trecho do texto exibido com um único estilo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayRun {
    pub range: Range<usize>,
    pub role: Role,
    pub style: InlineStyle,
    /// O trecho é um [`OBJECT`] no lugar de uma imagem; o valor é o índice
    /// dela em `images`.
    pub image: Option<usize>,
}

/// Correspondência de um trecho da origem com o texto exibido. Trechos
/// escondidos entram com intervalo de exibição vazio.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mapping {
    source: Range<usize>,
    display: Range<usize>,
    kind: MappingKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MappingKind {
    Text,
    Object,
    /// O `\r` de um `\r\n`: nunca aparece e o cursor não passa depois dele.
    CarriageReturn,
    /// Um campo trocado por uma etiqueta: o cursor só para nas pontas.
    Chip,
}

/// Campo inline do formato Dataview numa tarefa, como `[due:: 2026-12-15]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineField {
    /// Com os colchetes ou parênteses.
    pub range: Range<usize>,
    pub key: FieldKey,
    /// A chave como escrita.
    pub name: String,
    pub value: String,
}

/// O campo que começa em `at`, com as regras de [`crate::tasks`].
fn inline_field(text: &str, at: usize) -> Option<InlineField> {
    // `[[…]]` é wikilink e a barra invertida deixa o colchete literal.
    if text[..at].ends_with(['[', '\\']) {
        return None;
    }
    let open = *text.as_bytes().get(at)?;
    let close = match open {
        b'[' => b']',
        b'(' => b')',
        _ => return None,
    };
    let (name, after) = text[at + 1..].split_once("::")?;
    let name = name.trim();
    let key = FieldKey::ALL
        .into_iter()
        .find(|key| key.name().eq_ignore_ascii_case(name))?;
    let value_at = text.len() - after.len();
    let mut depth = 0usize;
    for (ix, byte) in after.bytes().enumerate() {
        if byte == open {
            depth += 1;
        } else if byte == close {
            if depth == 0 {
                return Some(InlineField {
                    range: at..value_at + ix + 1,
                    key,
                    name: name.to_owned(),
                    value: after[..ix].trim().to_owned(),
                });
            }
            depth -= 1;
        }
    }
    None
}

/// Os campos de uma tarefa, em ordem. Fora de tarefas e dentro de código não
/// há campos.
pub fn inline_fields(source: &str, unit: &Unit) -> Vec<InlineField> {
    if !matches!(unit.marker, Some(ListMarker::Task { .. })) {
        return Vec::new();
    }
    let body = unit.body(source);
    let text = &source[..body.end];
    let mut fields = Vec::new();
    let mut at = body.start + unit.prefix_len(source);
    while at < body.end {
        let visible = unit.segments.iter().any(|segment| {
            segment.range.contains(&at) && segment.role == Role::Content && !segment.style.code
        });
        match visible.then(|| inline_field(text, at)).flatten() {
            Some(field) => {
                at = field.range.end;
                fields.push(field);
            }
            None => at += text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    fields
}

/// Se `date`, no formato `AAAA-MM-DD`, é anterior a `today`.
pub fn is_past(date: &str, today: &str) -> bool {
    let iso = |text: &str| {
        text.len() == 10
            && text.bytes().enumerate().all(|(ix, byte)| match ix {
                4 | 7 => byte == b'-',
                _ => byte.is_ascii_digit(),
            })
    };
    iso(date) && iso(today) && date < today
}

/// Texto exibido de um bloco e a correspondência com o texto de origem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayText {
    pub text: String,
    pub runs: Vec<DisplayRun>,
    map: Vec<Mapping>,
    source_range: Range<usize>,
    body_end: usize,
}

struct DisplayBuilder<'a> {
    source: &'a str,
    display: DisplayText,
    revealed: bool,
    /// Onde terminou a última etiqueta no texto exibido.
    chip_end: Option<usize>,
}

impl DisplayBuilder<'_> {
    fn hide(&mut self, source: Range<usize>, kind: MappingKind) {
        if source.start < source.end {
            let at = self.display.text.len();
            self.display.map.push(Mapping {
                source,
                display: at..at,
                kind,
            });
        }
    }

    fn show(&mut self, source: Range<usize>, segment: &Segment) {
        if source.start >= source.end {
            return;
        }
        let start = self.display.text.len();
        self.display.text.push_str(&self.source[source.clone()]);
        let end = self.display.text.len();
        self.display.map.push(Mapping {
            source,
            display: start..end,
            kind: MappingKind::Text,
        });
        match self.display.runs.last_mut() {
            Some(run)
                if run.range.end == start
                    && self.chip_end != Some(start)
                    && run.role == segment.role
                    && run.style == segment.style
                    && run.image.is_none() =>
            {
                run.range.end = end;
            }
            _ => self.display.runs.push(DisplayRun {
                range: start..end,
                role: segment.role,
                style: segment.style,
                image: None,
            }),
        }
    }

    fn object(&mut self, source: Range<usize>, segment: &Segment, image: usize) {
        let start = self.display.text.len();
        self.display.text.push(OBJECT);
        let end = self.display.text.len();
        self.display.map.push(Mapping {
            source,
            display: start..end,
            kind: MappingKind::Object,
        });
        self.display.runs.push(DisplayRun {
            range: start..end,
            role: Role::Content,
            style: segment.style,
            image: Some(image),
        });
    }

    fn chip(&mut self, source: Range<usize>, label: &str, segment: &Segment) {
        let start = self.display.text.len();
        self.display.text.push_str(label);
        let end = self.display.text.len();
        self.chip_end = Some(end);
        self.display.map.push(Mapping {
            source,
            display: start..end,
            kind: MappingKind::Chip,
        });
        self.display.runs.push(DisplayRun {
            range: start..end,
            role: Role::Content,
            style: segment.style,
            image: None,
        });
    }

    fn emit(&mut self, range: Range<usize>, segment: &Segment) {
        if range.start >= range.end {
            return;
        }
        if !self.revealed && segment.role == Role::Marker {
            self.hide(range, MappingKind::Text);
            return;
        }
        let visible_end = range.end.min(self.display.body_end).max(range.start);
        let mut start = range.start;
        let bytes = self.source.as_bytes();
        for at in range.start..visible_end {
            if bytes[at] == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
                self.show(start..at, segment);
                self.hide(at..at + 1, MappingKind::CarriageReturn);
                start = at + 1;
            }
        }
        self.show(start..visible_end, segment);
        self.hide(visible_end..range.end, MappingKind::Text);
    }
}

impl DisplayText {
    /// Monta o texto exibido. Com `revealed`, os marcadores aparecem (bloco sob
    /// o cursor); sem, só o conteúdo.
    pub fn build(source: &str, block: &Block, revealed: bool) -> Self {
        Self::assemble(
            source,
            block.range.clone(),
            block.range.end,
            &block.segments,
            &block.images,
            &[],
            revealed,
        )
    }

    /// Como [`DisplayText::build`], para uma unidade. A quebra de linha final
    /// nunca aparece.
    pub fn for_unit(source: &str, unit: &Unit, revealed: bool) -> Self {
        Self::assemble(
            source,
            unit.range.clone(),
            unit.body(source).end,
            &unit.segments,
            &unit.images,
            &[],
            revealed,
        )
    }

    /// O texto de uma unidade não revelada com cada trecho de `chips` trocado
    /// pelo rótulo dado. Os trechos vêm em ordem e sem sobreposição.
    pub fn for_unit_with_chips(
        source: &str,
        unit: &Unit,
        chips: &[(Range<usize>, String)],
    ) -> Self {
        Self::assemble(
            source,
            unit.range.clone(),
            unit.body(source).end,
            &unit.segments,
            &unit.images,
            chips,
            false,
        )
    }

    fn assemble(
        source: &str,
        source_range: Range<usize>,
        body_end: usize,
        segments: &[Segment],
        images: &[Image],
        chips: &[(Range<usize>, String)],
        revealed: bool,
    ) -> Self {
        let mut builder = DisplayBuilder {
            source,
            revealed,
            chip_end: None,
            display: DisplayText {
                text: String::new(),
                runs: Vec::new(),
                map: Vec::new(),
                source_range,
                body_end,
            },
        };
        // Fim da última imagem ou etiqueta já substituída.
        let mut done = 0;
        for segment in segments {
            let mut start = segment.range.start.max(done);
            if !revealed {
                for (ix, image) in images.iter().enumerate() {
                    if image.range.start >= start && image.range.start < segment.range.end {
                        builder.emit(start..image.range.start, segment);
                        builder.object(image.range.clone(), segment, ix);
                        start = image.range.end;
                        done = image.range.end;
                    }
                }
            }
            for (chip, label) in chips {
                if chip.start >= start && chip.start < segment.range.end {
                    builder.emit(start..chip.start, segment);
                    builder.chip(chip.clone(), label, segment);
                    start = chip.end;
                    done = chip.end;
                }
            }
            builder.emit(start..segment.range.end, segment);
        }
        builder.display
    }

    /// O trecho da origem que este texto representa.
    pub fn source_range(&self) -> Range<usize> {
        self.source_range.clone()
    }

    /// Posição no texto exibido de uma posição da origem. Posições dentro de um
    /// marcador escondido caem na borda onde o marcador estaria.
    pub fn to_display(&self, source_offset: usize) -> usize {
        let offset = source_offset.clamp(self.source_range.start, self.source_range.end);
        for mapping in &self.map {
            if offset < mapping.source.end {
                if matches!(mapping.kind, MappingKind::Object | MappingKind::Chip) {
                    return if offset <= mapping.source.start {
                        mapping.display.start
                    } else {
                        mapping.display.end
                    };
                }
                let within = offset.saturating_sub(mapping.source.start);
                return mapping.display.start + within.min(mapping.display.len());
            }
        }
        self.text.len()
    }

    /// Posição na origem de uma posição do texto exibido. Numa borda com um
    /// marcador escondido, fica do lado do conteúdo.
    pub fn to_source(&self, display_offset: usize) -> usize {
        // Sem nada visível, o cursor vai para depois dos marcadores.
        if self.text.is_empty() {
            return self.body_end;
        }
        let offset = display_offset.min(self.text.len());
        let mut fallback = self.source_range.start;
        let mut carriage_return: Option<&Mapping> = None;
        for mapping in &self.map {
            if mapping.display.is_empty() {
                if mapping.kind == MappingKind::CarriageReturn {
                    carriage_return = Some(mapping);
                }
                continue;
            }
            if offset < mapping.display.end {
                if let Some(cr) = carriage_return
                    && offset == mapping.display.start
                    && cr.source.end == mapping.source.start
                {
                    return cr.source.start;
                }
                return match mapping.kind {
                    MappingKind::Object => mapping.source.start,
                    MappingKind::Chip => {
                        if (offset - mapping.display.start) * 2 < mapping.display.len() {
                            mapping.source.start
                        } else {
                            mapping.source.end
                        }
                    }
                    _ => mapping.source.start + (offset - mapping.display.start),
                };
            }
            fallback = mapping.source.end;
        }
        fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(source: &str, revealed: bool) -> Vec<String> {
        analyze(source)
            .iter()
            .map(|block| DisplayText::build(source, block, revealed).text)
            .collect()
    }

    fn styles(source: &str) -> Vec<(String, InlineStyle)> {
        analyze(source)
            .iter()
            .flat_map(|block| block.segments.clone())
            .filter(|segment| segment.role == Role::Content)
            .map(|segment| (source[segment.range].to_owned(), segment.style))
            .collect()
    }

    #[test]
    fn reference_links_are_links() {
        let source =
            "[usa][ref] e [Ref][] e [ref]\n\n| [t][ref] |\n|---|\n\n[ref]: http://x \"t\"\n";
        let units = units(source);
        let targets: Vec<_> = units[0].links.iter().map(|l| l.target.as_str()).collect();
        assert_eq!(targets, ["http://x", "http://x", "http://x"]);
        assert_eq!(
            DisplayText::for_unit(source, &units[0], false).text,
            "usa e Ref e ref"
        );
        let table = units
            .iter()
            .find(|unit| unit.kind == UnitKind::Table)
            .expect("tabela");
        let cell = &super::table(source, table).expect("células").rows[0][0];
        assert_eq!(cell.links.len(), 1, "na célula");
    }

    /// Documentos variados para as invariantes de cobertura.
    const DOCUMENTS: &[&str] = &[
        "",
        "\n",
        "\n\n\n",
        "a",
        "a\n",
        "# Título\n\ntexto **forte**\n",
        "linha um\nlinha dois\n",
        "- [ ] a fazer\n- [x] feita\n- \n- [ ] \n",
        "- **negrito** e [[Link]]\n  continua\n    - filho\n\n      parágrafo do filho\n",
        "1. um\n2) dois\n10. dez\n",
        "> citação\n> segue\n>\n> - item\n\n> > dentro\n",
        "```rust\nfn main() {}\n\n```\n",
        "```\n",
        "    indentado\n    mais\n\ntexto",
        "| a | **b** |\n|:--|--:|\n| 1 | `2` |\n\nfim",
        "---\ntitle: x\n---\n\n# h\n",
        "Título\n===\n\n---\n***\n- - -\n",
        "![[nota]]\n\n![img](a/b.png) texto\n",
        "[ref]: http://x \"t\"\n\n[usa][ref]\n\n<div>\nhtml\n</div>\n",
        "nota[^1]\n\n[^1]: rodapé\n",
        "## com cerquilha ##\n#\n##### \n",
        "a  \nb\\\nc &amp; \\* d\n",
        "- a\n\n  ```sh\n  ls\n  ```\n",
        "> ```\n> x\n> ```\n",
        "á é í ó ú ç ã 中文 👍🏽 e\u{301}\n",
        "   \n\t\n  texto   \n",
    ];

    fn crlf(source: &str) -> String {
        source.replace('\n', "\r\n")
    }

    /// Posições em que o cursor pode ficar: todo limite de caractere, menos o
    /// meio de um `\r\n`.
    fn caret_offsets(source: &str) -> impl Iterator<Item = usize> + '_ {
        (0..=source.len()).filter(|&offset| {
            source.is_char_boundary(offset)
                && !(offset > 0
                    && source.as_bytes()[offset - 1] == b'\r'
                    && source.as_bytes().get(offset) == Some(&b'\n'))
        })
    }

    fn check_tiling(source: &str) {
        let units = units(source);
        assert!(!units.is_empty(), "sem unidades: {source:?}");
        let mut cursor = 0;
        for (ix, unit) in units.iter().enumerate() {
            assert_eq!(
                unit.range.start, cursor,
                "buraco antes de {ix} em {source:?}"
            );
            assert!(
                unit.range.end > unit.range.start || ix + 1 == units.len(),
                "unidade vazia no meio de {source:?}"
            );
            cursor = unit.range.end;
            let mut inside = unit.range.start;
            for segment in &unit.segments {
                assert_eq!(segment.range.start, inside, "{unit:?} em {source:?}");
                inside = segment.range.end;
            }
            assert_eq!(inside, unit.range.end, "{unit:?} em {source:?}");
        }
        assert_eq!(cursor, source.len(), "sobrou texto em {source:?}");

        for offset in caret_offsets(source) {
            let ix = unit_at(&units, offset);
            let unit = &units[ix];
            let body = unit.body(source);
            assert!(
                body.start <= offset && offset <= body.end,
                "{offset} fora de {body:?} em {source:?}"
            );
            let shown = DisplayText::for_unit(source, unit, true);
            assert_eq!(
                shown.text,
                source[body.clone()].replace('\r', ""),
                "{source:?}"
            );
            let display = shown.to_display(offset);
            assert!(shown.text.is_char_boundary(display));
            assert_eq!(shown.to_source(display), offset, "{unit:?} em {source:?}");

            let hidden = DisplayText::for_unit(source, unit, false);
            let display = hidden.to_display(offset);
            assert!(hidden.text.is_char_boundary(display), "{source:?}");
            assert!(!hidden.text.contains('\r'));
        }
        for unit in &units {
            let hidden = DisplayText::for_unit(source, unit, false);
            for (display, _) in hidden.text.char_indices() {
                let back = hidden.to_source(display);
                assert!(unit.range.contains(&back) && source.is_char_boundary(back));
            }
        }
    }

    fn fields(source: &str) -> Vec<(String, String, String)> {
        let unit = &units(source)[0];
        inline_fields(source, unit)
            .into_iter()
            .map(|field| (field.name, field.value, source[field.range].to_owned()))
            .collect()
    }

    #[test]
    fn finds_dataview_fields_in_task_lines() {
        let source = "- [ ] ligar [due:: 2026-12-15] (Priority:: high) [dependsOn:: a, b] fim\n";
        assert_eq!(
            fields(source),
            [
                ("due", "2026-12-15", "[due:: 2026-12-15]"),
                ("Priority", "high", "(Priority:: high)"),
                ("dependsOn", "a, b", "[dependsOn:: a, b]"),
            ]
            .map(|(a, b, c)| (a.to_owned(), b.to_owned(), c.to_owned()))
        );
        for other in [
            "texto [due:: 2026-12-15]\n",
            "- item [due:: 2026-12-15]\n",
            "- [ ] `[due:: 2026-12-15]`\n",
            "- [ ] \\[due:: 2026-12-15]\n",
            "- [ ] [[due:: x]]\n",
            "- [ ] [outro:: x] [due: x] [due:: x\n",
        ] {
            assert!(fields(other).is_empty(), "{other:?}");
        }
    }

    #[test]
    fn chips_replace_fields_and_map_to_their_edges() {
        let source = "- [ ] ação [due:: 2026-12-15] fim";
        let unit = &units(source)[0];
        let field = inline_fields(source, unit)[0].range.clone();
        let shown =
            DisplayText::for_unit_with_chips(source, unit, &[(field.clone(), "d 15".to_owned())]);
        assert_eq!(shown.text, "ação d 15 fim");
        let start = "ação ".len();
        // A etiqueta é um trecho só dela, sem engolir o texto em volta.
        assert!(shown.runs.iter().any(|run| run.range == (start..start + 4)));
        assert_eq!(shown.to_display(field.start), start);
        assert_eq!(shown.to_display(field.start + 5), start + 4);
        assert_eq!(shown.to_display(field.end), start + 4);
        assert_eq!(shown.to_source(start), field.start);
        assert_eq!(shown.to_source(start + 1), field.start);
        assert_eq!(shown.to_source(start + 3), field.end);
        assert_eq!(shown.to_source(start + 4), field.end);
        assert_eq!(shown.to_source(shown.text.len()), source.len());
        // Um campo no começo ou no fim da linha também.
        let source = "- [ ] [id:: x]";
        let unit = &units(source)[0];
        let field = inline_fields(source, unit)[0].range.clone();
        let shown =
            DisplayText::for_unit_with_chips(source, unit, &[(field.clone(), "x".to_owned())]);
        assert_eq!(shown.text, "x");
        assert_eq!(shown.to_source(0), field.start);
        assert_eq!(shown.to_source(1), field.end);
    }

    #[test]
    fn compares_iso_dates() {
        assert!(is_past("2026-12-09", "2026-12-10"));
        assert!(!is_past("2026-12-10", "2026-12-10"));
        assert!(!is_past("2027-01-01", "2026-12-10"));
        assert!(!is_past("amanhã", "2026-12-10"));
        assert!(!is_past("2026-12-09", ""));
    }

    #[test]
    fn prefix_covers_indent_and_markers() {
        let source = "- [ ] **x**\n  1. um\n\n> - na citação\n\ntexto\n\n## dois\n\n> ###  três\n\n#tag\n===\n";
        let prefixes: Vec<&str> = units(source)
            .iter()
            .filter(|unit| !unit.body(source).is_empty())
            .map(|unit| &source[unit.range.start..][..unit.prefix_len(source)])
            .collect();
        assert_eq!(
            prefixes,
            ["- [ ] ", "  1. ", "> - ", "", "## ", "> ###  ", ""]
        );
    }

    #[test]
    fn units_tile_every_document() {
        for source in DOCUMENTS {
            check_tiling(source);
            check_tiling(&crlf(source));
        }
    }

    #[test]
    fn units_tile_random_documents() {
        const PIECES: &[&str] = &[
            "a", " ", "  ", "\n", "\n", "\r\n", "#", "-", "- ", "* ", "1. ", "> ", "[", "]", "(",
            ")", "**", "*", "_", "`", "```", "~~", "|", "---", "[ ] ", "[x]", "!", "[[", "]]", "<",
            ">", "\\", "ç", "👍", "\t", "=", ":", "^",
        ];
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % bound as u64) as usize
        };
        for _ in 0..4000 {
            let source: String = (0..next(40)).map(|_| PIECES[next(PIECES.len())]).collect();
            check_tiling(&source);
        }
    }

    fn unit_texts(source: &str) -> Vec<String> {
        units(source)
            .iter()
            .map(|unit| DisplayText::for_unit(source, unit, false).text)
            .collect()
    }

    #[test]
    fn keeps_blank_lines_and_the_final_empty_line() {
        assert_eq!(unit_texts("a\n\nb\n"), ["a", "", "b", ""]);
        assert_eq!(units("a\n\nb\n")[1].kind, UnitKind::Blank);
        assert_eq!(units("")[0].kind, UnitKind::Blank);
    }

    #[test]
    fn tight_list_items_keep_inline_styles() {
        let source = "- **negrito** e [[Nota]]\n";
        let unit = &units(source)[0];
        let shown = DisplayText::for_unit(source, unit, false);
        assert_eq!(shown.text, "negrito e Nota");
        assert!(shown.runs[0].style.bold);
        assert!(shown.runs.iter().any(|run| run.style.wikilink));
    }

    #[test]
    fn list_and_quote_prefixes_become_unit_metadata() {
        let source = "- um\n  - [x] dois\n3. três\n> citado\n- \n";
        let units = units(source);
        assert_eq!(units[0].marker, Some(ListMarker::Bullet));
        assert_eq!((units[0].list_depth, units[0].quote_depth), (1, 0));
        assert_eq!(units[1].list_depth, 2);
        let state = source.find('x').expect("marcador");
        assert_eq!(
            units[1].marker,
            Some(ListMarker::Task {
                done: true,
                state: state..state + 1
            })
        );
        assert_eq!(units[2].marker, Some(ListMarker::Ordered("3.".to_owned())));
        let quoted = units
            .iter()
            .find(|unit| unit.quote_depth == 1)
            .expect("citação");
        assert_eq!(DisplayText::for_unit(source, quoted, false).text, "citado");
        let empty = &units[units.len() - 2];
        assert_eq!(empty.marker, Some(ListMarker::Bullet), "item recém-aberto");
    }

    #[test]
    fn code_unit_hides_fences_and_the_last_newline() {
        let source = "```rust\nlet a = 1;\n```\n";
        let unit = &units(source)[0];
        assert!(matches!(unit.kind, UnitKind::Code { .. }));
        assert_eq!(
            DisplayText::for_unit(source, unit, false).text,
            "let a = 1;"
        );
        assert_eq!(
            DisplayText::for_unit(source, unit, true).text,
            "```rust\nlet a = 1;\n```"
        );
    }

    #[test]
    fn classifies_tables_frontmatter_and_rules() {
        let source = "---\na: 1\n---\n\n| a |\n|---|\n| 1 |\n\n---\n";
        let kinds: Vec<_> = units(source).into_iter().map(|unit| unit.kind).collect();
        assert_eq!(kinds[0], UnitKind::Frontmatter);
        assert!(kinds.contains(&UnitKind::Table));
        assert!(kinds.contains(&UnitKind::Rule));
    }

    #[test]
    fn reads_table_cells_with_source_offsets() {
        let source = "> | a | **b** |\n> |:--|--:|\n> | 1 | 2 |\n";
        let unit = &units(source)[0];
        assert_eq!(unit.kind, UnitKind::Table);
        let table = table(source, unit).expect("tabela");
        assert_eq!(table.aligns, [ColumnAlign::Left, ColumnAlign::Right]);
        let texts: Vec<Vec<String>> = table
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| DisplayText::build(source, cell, false).text)
                    .collect()
            })
            .collect();
        assert_eq!(texts, [["a", "b"], ["1", "2"]]);
        let bold = &table.rows[0][1];
        let shown = DisplayText::build(source, bold, false);
        assert_eq!(shown.to_source(0), source.find('b').expect("b"));
    }

    #[test]
    fn reports_links_with_their_targets() {
        let source = "[site](http://x) [[Nota|apelido]] [[Outra]]\n";
        let links = &units(source)[0].links;
        assert_eq!(links.len(), 3);
        assert_eq!(
            (links[0].target.as_str(), links[0].wiki),
            ("http://x", false)
        );
        assert_eq!((links[1].target.as_str(), links[1].wiki), ("Nota", true));
        assert_eq!(&source[links[2].range.clone()], "[[Outra]]");
    }

    #[test]
    fn images_and_embeds_become_one_object_when_hidden() {
        let source = "antes ![alt](a.png) depois\n\n![[nota]]\n";
        let units = units(source);
        let mixed = DisplayText::for_unit(source, &units[0], false);
        assert_eq!(mixed.text, "antes \u{FFFC} depois");
        assert_eq!(units[0].images[0].target, "a.png");
        assert_eq!(units[0].images[0].alt, "alt");
        assert!(!units[0].images[0].embed);
        assert!(!units[0].is_media_only(source));
        let after = source.find(" depois").expect("depois");
        assert_eq!(mixed.to_source(6 + 3), after);
        assert_eq!(mixed.to_display(after), 6 + 3);

        let embed = &units[2];
        assert!(embed.is_media_only(source));
        assert!(embed.images[0].embed);
        assert_eq!(embed.images[0].target, "nota");
    }

    #[test]
    fn segments_cover_each_block_without_gaps() {
        let source = "# Título\n\nUm **negrito** e *itálico* com `código`.\n\n- [ ] tarefa [[Nota|apelido]]\n- item ~~riscado~~\n\n> citação com [link](http://x)\n\n```rust\nfn main() {}\n```\n\n---\n";
        for block in analyze(source) {
            let mut cursor = block.range.start;
            for segment in &block.segments {
                assert_eq!(segment.range.start, cursor, "buraco em {block:?}");
                assert!(segment.range.end > segment.range.start);
                cursor = segment.range.end;
            }
            assert_eq!(cursor, block.range.end, "bloco incompleto: {block:?}");
        }
    }

    #[test]
    fn hides_inline_markers_when_not_revealed() {
        let source = "Um **negrito**, *itálico*, ~~riscado~~ e `código`.";
        assert_eq!(
            shown(source, false),
            ["Um negrito, itálico, riscado e código."]
        );
        assert_eq!(shown(source, true), [source]);
    }

    #[test]
    fn carries_nested_styles() {
        let found = styles("a ***b*** `c`");
        let bold_italic = InlineStyle {
            bold: true,
            italic: true,
            ..Default::default()
        };
        let code = InlineStyle {
            code: true,
            ..Default::default()
        };
        assert_eq!(
            found,
            [
                ("a ".to_owned(), InlineStyle::default()),
                ("b".to_owned(), bold_italic),
                (" ".to_owned(), InlineStyle::default()),
                ("c".to_owned(), code),
            ]
        );
    }

    #[test]
    fn heading_hides_hashes_and_keeps_level() {
        let source = "## Seção dois\n\ntexto\n";
        let blocks = analyze(source);
        assert_eq!(blocks[0].kind, BlockKind::Heading(2));
        assert_eq!(shown(source, false), ["Seção dois", "texto"]);
        assert_eq!(shown(source, true), ["## Seção dois", "texto"]);
    }

    #[test]
    fn links_show_only_their_text() {
        let source = "Veja [o site](https://exemplo.com) e [[Nota]] e [[Outra nota|apelido]].";
        assert_eq!(shown(source, false), ["Veja o site e Nota e apelido."]);
        let found = styles(source);
        assert!(
            found
                .iter()
                .any(|(text, style)| text == "o site" && style.link && !style.wikilink)
        );
        assert!(
            found
                .iter()
                .any(|(text, style)| text == "Nota" && style.wikilink)
        );
        assert!(
            found
                .iter()
                .any(|(text, style)| text == "apelido" && style.wikilink)
        );
    }

    #[test]
    fn list_items_report_containers_and_tasks() {
        let source = "- [ ] a fazer\n- [x] feita\n1. numerada\n\n> - dentro de citação\n";
        let blocks = analyze(source);
        let containers: Vec<_> = blocks
            .iter()
            .map(|block| block.containers.clone())
            .collect();
        assert_eq!(
            containers,
            [
                vec![Container::ListItem {
                    ordered: false,
                    task: Some(false)
                }],
                vec![Container::ListItem {
                    ordered: false,
                    task: Some(true)
                }],
                vec![Container::ListItem {
                    ordered: true,
                    task: None
                }],
                vec![
                    Container::Quote,
                    Container::ListItem {
                        ordered: false,
                        task: None
                    }
                ],
            ]
        );
        assert_eq!(
            shown(source, false),
            ["a fazer", "feita", "numerada", "dentro de citação"]
        );
    }

    #[test]
    fn code_block_hides_fences_and_keeps_language() {
        let source = "```rust\nfn main() {}\n```\n";
        let blocks = analyze(source);
        assert_eq!(
            blocks[0].kind,
            BlockKind::CodeBlock {
                language: Some("rust".to_owned())
            }
        );
        assert_eq!(shown(source, false), ["fn main() {}\n"]);
        assert_eq!(shown(source, true), ["```rust\nfn main() {}\n```"]);
    }

    #[test]
    fn tables_stay_as_raw_source() {
        let source = "| a | b |\n|---|---|\n| 1 | 2 |\n\ndepois\n";
        let blocks = analyze(source);
        assert_eq!(blocks[0].kind, BlockKind::Raw);
        assert_eq!(
            shown(source, false),
            ["| a | b |\n|---|---|\n| 1 | 2 |", "depois"]
        );
    }

    #[test]
    fn maps_offsets_between_source_and_display() {
        let source = "a **bc** d";
        let block = &analyze(source)[0];
        let hidden = DisplayText::build(source, block, false);
        assert_eq!(hidden.text, "a bc d");
        // origem: a=0 ' '=1 *=2 *=3 b=4 c=5 *=6 *=7 ' '=8 d=9
        assert_eq!(hidden.to_display(0), 0);
        assert_eq!(hidden.to_display(2), 2, "dentro do marcador de abertura");
        assert_eq!(hidden.to_display(4), 2);
        assert_eq!(hidden.to_display(5), 3);
        assert_eq!(hidden.to_display(7), 4, "dentro do marcador de fechamento");
        assert_eq!(hidden.to_display(10), 6);
        assert_eq!(hidden.to_source(2), 4, "borda fica do lado do conteúdo");
        assert_eq!(hidden.to_source(3), 5);
        assert_eq!(hidden.to_source(6), 10);

        let revealed = DisplayText::build(source, block, true);
        for offset in 0..=source.len() {
            assert_eq!(revealed.to_display(offset), offset);
            assert_eq!(revealed.to_source(offset), offset);
        }
    }

    #[test]
    fn display_offsets_round_trip_through_source() {
        let source = "Título com **negrito** e [link](http://x) e `código` — ação";
        let block = &analyze(source)[0];
        let hidden = DisplayText::build(source, block, false);
        for (offset, _) in hidden.text.char_indices() {
            assert_eq!(hidden.to_display(hidden.to_source(offset)), offset);
        }
    }

    #[test]
    fn spans_report_the_markers_around_nested_formatting() {
        let source = "a **b `c` d** *_e_* ~~f~~ [g](h) [[i|j]] `` k `` []()";
        let found: Vec<_> = inline_spans(source)
            .into_iter()
            .map(|span| (span.kind, &source[span.range], &source[span.content]))
            .collect();
        assert_eq!(
            found,
            [
                (SpanKind::Code, "`c`", "c"),
                (SpanKind::Bold, "**b `c` d**", "b `c` d"),
                (SpanKind::Italic, "_e_", "e"),
                (SpanKind::Italic, "*_e_*", "_e_"),
                (SpanKind::Strikethrough, "~~f~~", "f"),
                (SpanKind::Link, "[g](h)", "g"),
                (SpanKind::WikiLink, "[[i|j]]", "j"),
                (SpanKind::Code, "`` k ``", "k"),
                (SpanKind::Link, "[]()", ""),
            ]
        );
    }
}

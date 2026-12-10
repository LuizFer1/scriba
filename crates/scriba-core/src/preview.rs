//! Modelo do live preview, independente de interface.
//!
//! [`analyze`] divide o Markdown em blocos de texto e, dentro de cada bloco, em
//! segmentos que apontam para o texto de origem. Um segmento é conteúdo (o que
//! o leitor vê) ou marcador (`**`, `## `, `](url)`…), que o editor esconde
//! enquanto o cursor está fora do bloco.
//!
//! [`DisplayText`] monta o texto exibido de um bloco e converte posições entre
//! origem e exibição, que é o que o editor precisa para posicionar o cursor.

use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Intervalo do bloco no texto de origem, sem a quebra de linha final.
    pub range: Range<usize>,
    pub kind: BlockKind,
    pub containers: Vec<Container>,
    /// Segmentos em ordem, cobrindo `range` sem buracos nem sobreposição.
    pub segments: Vec<Segment>,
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
}

impl OpenBlock {
    fn new(range: Range<usize>, kind: BlockKind) -> Self {
        Self {
            cursor: range.start,
            range,
            kind,
            segments: Vec::new(),
            styles: vec![InlineStyle::default()],
        }
    }

    fn style(&self) -> InlineStyle {
        *self
            .styles
            .last()
            .expect("a pilha de estilos nunca fica vazia")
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
        if let Some(last) = self.segments.last_mut()
            && last.role == role && last.style == style && last.range.end == range.start {
                last.range.end = range.end;
                return;
            }
        self.segments.push(Segment { range, role, style });
    }

    fn content(&mut self, range: Range<usize>) {
        let style = self.style();
        self.push(range, Role::Content, style);
    }

    /// Código inline: as crases (e o espaço de preenchimento) são marcadores.
    fn inline_code(&mut self, source: &str, range: Range<usize>) {
        let text = &source[range.clone()];
        let ticks = text.len() - text.trim_start_matches('`').len();
        let mut inner = range.start + ticks..range.end.saturating_sub(ticks);
        if inner.start >= inner.end {
            self.push(range, Role::Marker, InlineStyle::default());
            return;
        }
        let body = &source[inner.clone()];
        if body.len() > 2 && body.starts_with(' ') && body.ends_with(' ') && body.trim() != "" {
            inner = inner.start + 1..inner.end - 1;
        }
        let style = InlineStyle {
            code: true,
            ..self.style()
        };
        self.push(inner.clone(), Role::Content, style);
        self.push(inner.end..range.end, Role::Marker, InlineStyle::default());
    }

    fn finish(mut self, containers: Vec<Container>) -> Block {
        if self.cursor < self.range.end {
            self.push_raw(
                self.cursor..self.range.end,
                Role::Marker,
                InlineStyle::default(),
            );
        }
        Block {
            range: self.range,
            kind: self.kind,
            containers,
            segments: self.segments,
        }
    }
}

/// Divide o Markdown em blocos e segmentos.
pub fn analyze(source: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut containers: Vec<Container> = Vec::new();
    let mut open: Option<OpenBlock> = None;
    // Profundidade de um bloco tratado como texto cru (tabela, HTML…).
    let mut raw_depth = 0usize;

    for (event, range) in Parser::new_ext(source, parser_options()).into_offset_iter() {
        if raw_depth > 0 {
            match event {
                Event::Start(_) => raw_depth += 1,
                Event::End(_) => raw_depth -= 1,
                _ => {}
            }
            continue;
        }

        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => {
                    open = Some(OpenBlock::new(
                        trim_line_end(source, range),
                        BlockKind::Paragraph,
                    ));
                }
                Tag::Heading { level, .. } => {
                    let kind = BlockKind::Heading(heading_level(level));
                    open = Some(OpenBlock::new(trim_line_end(source, range), kind));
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
                    let range = trim_line_end(source, range);
                    let mut block = OpenBlock::new(range, BlockKind::CodeBlock { language });
                    block.styles[0].code = true;
                    open = Some(block);
                }
                Tag::BlockQuote(_) => containers.push(Container::Quote),
                Tag::List(_) => {}
                Tag::Item => {
                    let marker = source[range.clone()].trim_start();
                    let ordered = marker.starts_with(|c: char| c.is_ascii_digit());
                    containers.push(Container::ListItem {
                        ordered,
                        task: None,
                    });
                }
                Tag::Emphasis => push_style(&mut open, |style| style.italic = true),
                Tag::Strong => push_style(&mut open, |style| style.bold = true),
                Tag::Strikethrough => push_style(&mut open, |style| style.strikethrough = true),
                Tag::Link { link_type, .. } => {
                    let wikilink = matches!(link_type, LinkType::WikiLink { .. });
                    push_style(&mut open, |style| {
                        style.link = true;
                        style.wikilink = wikilink;
                    });
                }
                Tag::Image { .. } => push_style(&mut open, |_| {}),
                Tag::Table(_)
                | Tag::HtmlBlock
                | Tag::MetadataBlock(_)
                | Tag::FootnoteDefinition(_) => {
                    if let Some(block) = open.take() {
                        blocks.push(block.finish(containers.clone()));
                    }
                    let range = trim_line_end(source, range);
                    let mut block = OpenBlock::new(range.clone(), BlockKind::Raw);
                    block.content(range);
                    blocks.push(block.finish(containers.clone()));
                    raw_depth = 1;
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock => {
                    if let Some(block) = open.take() {
                        blocks.push(block.finish(containers.clone()));
                    }
                }
                TagEnd::BlockQuote(_) => {
                    containers.pop();
                }
                TagEnd::Item => {
                    // Item "apertado": o texto vem direto no item, sem parágrafo.
                    if let Some(block) = open.take() {
                        blocks.push(block.finish(containers.clone()));
                    }
                    containers.pop();
                }
                TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image => {
                    if let Some(block) = open.as_mut()
                        && block.styles.len() > 1 {
                            block.styles.pop();
                        }
                }
                _ => {}
            },
            Event::TaskListMarker(done) => {
                if let Some(Container::ListItem { task, .. }) = containers.last_mut() {
                    *task = Some(done);
                }
            }
            Event::Rule => {
                let range = trim_line_end(source, range);
                let mut block = OpenBlock::new(range.clone(), BlockKind::Rule);
                block.push(range, Role::Marker, InlineStyle::default());
                blocks.push(block.finish(containers.clone()));
            }
            Event::Code(_) => {
                let block = inline_block(&mut open, source, &range);
                block.inline_code(source, range);
            }
            Event::Text(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_) => {
                let block = inline_block(&mut open, source, &range);
                block.content(range);
            }
        }
    }

    if let Some(block) = open.take() {
        blocks.push(block.finish(containers));
    }
    blocks
}

fn push_style(open: &mut Option<OpenBlock>, change: impl FnOnce(&mut InlineStyle)) {
    if let Some(block) = open.as_mut() {
        let mut style = block.style();
        change(&mut style);
        block.styles.push(style);
    }
}

/// Devolve o bloco aberto ou abre um parágrafo implícito, que é o caso do
/// texto de um item de lista "apertado".
fn inline_block<'a>(
    open: &'a mut Option<OpenBlock>,
    source: &str,
    range: &Range<usize>,
) -> &'a mut OpenBlock {
    open.get_or_insert_with(|| {
        let line_end = source[range.start..]
            .find('\n')
            .map_or(source.len(), |offset| range.start + offset);
        let mut end = line_end;
        // Um item apertado pode continuar em várias linhas: o bloco vai até a
        // primeira linha em branco ou até o próximo item.
        let mut rest = &source[line_end..];
        while let Some(stripped) = rest.strip_prefix('\n') {
            let line = stripped.split('\n').next().unwrap_or("");
            let text = line.trim_start();
            let starts_item =
                text.starts_with(['-', '*', '+']) || text.starts_with(|c: char| c.is_ascii_digit());
            if text.is_empty() || starts_item {
                break;
            }
            end += 1 + line.len();
            rest = &source[end..];
        }
        OpenBlock::new(
            trim_line_end(source, range.start..end),
            BlockKind::Paragraph,
        )
    })
}

/// Trecho do texto exibido com um único estilo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayRun {
    pub range: Range<usize>,
    pub role: Role,
    pub style: InlineStyle,
}

/// Texto exibido de um bloco e a correspondência com o texto de origem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayText {
    pub text: String,
    pub runs: Vec<DisplayRun>,
    /// Para cada run: onde ele começa na origem. Marcadores escondidos entram
    /// com intervalo de exibição vazio.
    map: Vec<(Range<usize>, Range<usize>)>,
    source_range: Range<usize>,
}

impl DisplayText {
    /// Monta o texto exibido. Com `revealed`, os marcadores aparecem (bloco sob
    /// o cursor); sem, só o conteúdo.
    pub fn build(source: &str, block: &Block, revealed: bool) -> Self {
        let mut text = String::new();
        let mut runs = Vec::new();
        let mut map = Vec::new();
        for segment in &block.segments {
            let start = text.len();
            if revealed || segment.role == Role::Content {
                text.push_str(&source[segment.range.clone()]);
                runs.push(DisplayRun {
                    range: start..text.len(),
                    role: segment.role,
                    style: segment.style,
                });
            }
            map.push((segment.range.clone(), start..text.len()));
        }
        Self {
            text,
            runs,
            map,
            source_range: block.range.clone(),
        }
    }

    /// Posição no texto exibido de uma posição da origem. Posições dentro de um
    /// marcador escondido caem na borda onde o marcador estaria.
    pub fn to_display(&self, source_offset: usize) -> usize {
        let offset = source_offset.clamp(self.source_range.start, self.source_range.end);
        for (source, display) in &self.map {
            if offset < source.end || (offset == source.end && offset == self.source_range.end) {
                let within = offset.saturating_sub(source.start);
                return display.start + within.min(display.len());
            }
        }
        self.text.len()
    }

    /// Posição na origem de uma posição do texto exibido. Numa borda com um
    /// marcador escondido, fica do lado do conteúdo.
    pub fn to_source(&self, display_offset: usize) -> usize {
        let offset = display_offset.min(self.text.len());
        let mut fallback = self.source_range.start;
        for (source, display) in &self.map {
            if display.is_empty() {
                continue;
            }
            if offset < display.end {
                return source.start + (offset - display.start);
            }
            fallback = source.end;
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
}

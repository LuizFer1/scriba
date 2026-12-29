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

use std::ops::Range;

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
    pub highlight: bool,
    pub comment: bool,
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

pub(crate) mod blocks;
mod callout_units;
mod callouts;
mod display;
mod embed_lines;
mod folds;
mod free_line;
mod spans;
mod table;
mod units;

pub use blocks::{analyze, parser_options};
pub use callouts::{CalloutFold, CalloutHeader, CalloutKind, parse_header};
pub use display::{DisplayRun, DisplayText, InlineField, inline_fields, is_past};
pub use folds::{fold_range, is_foldable};
pub use free_line::free_line;
pub use spans::{InlineSpan, SpanKind, inline_spans};
pub use table::{ColumnAlign, TableModel, table};
pub use units::{LinePrefix, ListMarker, Unit, UnitKind, line_prefix, unit_at, units};

#[cfg(test)]
mod block_id_tests;
#[cfg(test)]
mod callout_tests;
#[cfg(test)]
mod fold_tests;
#[cfg(test)]
mod marks_tests;
#[cfg(test)]
mod tests;

//! Modelo de uma base: filtros em árvore, propriedades e visões.

/// Árvore de filtros: listas combinadas por E, OU e NÃO, com expressões nas folhas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Not(Vec<Filter>),
    /// Expressão não interpretada, como `file.inFolder("Projetos")`.
    Expr(String),
}

/// Referência a uma propriedade: `note.x`, `x`, `note["x"]`, `file.x` ou `formula.x`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyRef {
    Note(String),
    File(String),
    Formula(String),
}

impl PropertyRef {
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        if let Some(name) = text.strip_prefix("file.") {
            return Self::File(name.to_string());
        }
        if let Some(name) = text.strip_prefix("formula.") {
            return Self::Formula(name.to_string());
        }
        let note = text.strip_prefix("note").unwrap_or(text);
        let name = note
            .strip_prefix('.')
            .or_else(|| note.strip_prefix("[\"").and_then(|n| n.strip_suffix("\"]")))
            .or_else(|| note.strip_prefix("['").and_then(|n| n.strip_suffix("']")))
            .unwrap_or(text);
        Self::Note(name.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Asc,
    Desc,
}

/// Item de `sort`. A ajuda do Obsidian não documenta a chave; a forma
/// `sort: [{property, direction: ASC|DESC}]` é a que o Obsidian grava (a conferir).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortKey {
    pub property: PropertyRef,
    pub direction: Direction,
}

/// `groupBy` fica guardado, sem uso por enquanto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupBy {
    pub property: PropertyRef,
    pub direction: Direction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewKind {
    Table,
    Cards,
    List,
    /// Tipo que o Scriba não desenha (`map`, ...), com o nome original.
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub kind: ViewKind,
    pub name: String,
    pub filters: Option<Filter>,
    pub order: Vec<PropertyRef>,
    pub sort: Vec<SortKey>,
    pub limit: Option<usize>,
    /// Propriedade → nome do resumo (`Average`, `Sum`, ...).
    pub summaries: Vec<(PropertyRef, String)>,
    pub group_by: Option<GroupBy>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Base {
    pub filters: Option<Filter>,
    /// Propriedade → `displayName`, quando houver.
    pub properties: Vec<(PropertyRef, Option<String>)>,
    /// Nomes das fórmulas de topo (não suportadas).
    pub formulas: Vec<String>,
    /// Nomes dos resumos de topo (não suportados).
    pub summaries: Vec<String>,
    pub views: Vec<View>,
}

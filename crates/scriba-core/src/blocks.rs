//! O que um bloco de consulta responde, sem dizer quem o calculou.

/// Uma tarefa de um bloco `tasks`.
#[derive(Debug, Clone)]
pub struct TaskLine {
    pub done: bool,
    pub text: String,
}

/// Como um parágrafo aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Normal,
    Heading,
    Muted,
    Error,
}

/// O que o app respondeu a um bloco de código de consulta.
pub enum BlockResult {
    /// Títulos das notas de um bloco `query`.
    Notes(Vec<String>),
    /// Tarefas de um bloco `tasks`, por grupo (`None` quando não há grupo).
    Tasks(Vec<(Option<String>, Vec<TaskLine>)>),
    /// Tabela de um bloco `base`.
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    /// Um desenho em SVG, com o nome dele para o leitor de tela. Quem o monta
    /// garante um SVG sem script nem endereço externo: ele sai sem escapar.
    Drawing { svg: String, label: String },
    /// Um embaixo do outro, como o conteúdo de um plugin da comunidade.
    Several(Vec<BlockResult>),
    /// Um parágrafo, com as quebras de linha do texto.
    Text { text: String, style: TextStyle },
    /// Markdown de fora do vault: sem links, embeds, imagens nem resultado de
    /// blocos.
    Markdown(String),
    /// Uma lista, cada linha com um detalhe apagado ou sem ele.
    Items(Vec<(String, Option<String>)>),
    /// Um endereço da web; sem ele, só o nome.
    Link { label: String, url: Option<String> },
    /// Mensagem já traduzida: índice não pronto ou erro na base.
    Unavailable(String),
    /// Um resultado demorado, que quem exporta calcula fora da thread da
    /// interface.
    Later(Later),
}

pub type Later = Box<dyn FnOnce() -> BlockResult + Send>;

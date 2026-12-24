//! O que um bloco de consulta responde, sem dizer quem o calculou.

/// Uma tarefa de um bloco `tasks`.
#[derive(Debug, Clone)]
pub struct TaskLine {
    pub done: bool,
    pub text: String,
}

/// O que o app respondeu a um bloco de código de consulta.
#[derive(Debug, Clone)]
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
    /// Mensagem já traduzida: índice não pronto ou erro na base.
    Unavailable(String),
}

//! O que um bloco de consulta responde, sem dizer quem o calculou.

/// Uma tarefa de um bloco `tasks`.
#[derive(Debug, Clone)]
pub struct TaskLine {
    pub done: bool,
    pub text: String,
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
    /// Mensagem já traduzida: índice não pronto ou erro na base.
    Unavailable(String),
    /// Um resultado demorado, que quem exporta calcula fora da thread da
    /// interface.
    Later(Later),
}

pub type Later = Box<dyn FnOnce() -> BlockResult + Send>;

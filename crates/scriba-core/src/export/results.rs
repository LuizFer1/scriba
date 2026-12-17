//! Blocos `query`, `tasks` e `base` como o resultado que o app calculou.

use super::html::escape;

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

/// O HTML do resultado, com todo texto escapado.
pub(super) fn render(result: &BlockResult) -> String {
    match result {
        BlockResult::Notes(titles) => {
            let items = titles.iter().map(|t| item(t)).collect::<String>();
            format!("<ul class=\"query\">\n{items}</ul>\n")
        }
        BlockResult::Tasks(groups) => groups.iter().map(group).collect(),
        BlockResult::Table { columns, rows } => table(columns, rows),
        BlockResult::Unavailable(message) => {
            format!("<p class=\"unavailable\">{}</p>\n", escape(message))
        }
    }
}

fn item(text: &str) -> String {
    format!("<li>{}</li>\n", escape(text))
}

fn group((title, tasks): &(Option<String>, Vec<TaskLine>)) -> String {
    let heading = title
        .iter()
        .map(|t| format!("<h4 class=\"task-group\">{}</h4>\n", escape(t)))
        .collect::<String>();
    let items: String = tasks.iter().map(task).collect();
    format!("{heading}<ul class=\"tasks\">\n{items}</ul>\n")
}

fn task(task: &TaskLine) -> String {
    let checked = if task.done { " checked" } else { "" };
    let text = escape(&task.text);
    format!("<li><input type=\"checkbox\" disabled{checked}> {text}</li>\n")
}

fn table(columns: &[String], rows: &[Vec<String>]) -> String {
    let cells = |tag: &str, row: &[String]| {
        let cells: String = row
            .iter()
            .map(|c| format!("<{tag}>{}</{tag}>", escape(c)))
            .collect();
        format!("<tr>{cells}</tr>\n")
    };
    let head = cells("th", columns);
    let body: String = rows.iter().map(|r| cells("td", r)).collect();
    format!("<table class=\"base\">\n<thead>\n{head}</thead>\n<tbody>\n{body}</tbody>\n</table>\n")
}

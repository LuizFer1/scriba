//! Blocos de consulta e de desenho como o resultado que o app calculou.

use super::html::{attr, escape, outside};
use scriba_core::blocks::{BlockResult, TaskLine, TextStyle};

/// O HTML do resultado, com todo texto escapado.
pub(super) fn render(result: BlockResult) -> String {
    match result {
        BlockResult::Notes(titles) => {
            let items = titles.iter().map(|t| item(t)).collect::<String>();
            format!("<ul class=\"query\">\n{items}</ul>\n")
        }
        BlockResult::Tasks(groups) => groups.iter().map(group).collect(),
        BlockResult::Table { columns, rows } => table(&columns, &rows),
        BlockResult::Drawing { svg, label } => {
            let label = attr(&label);
            format!(
                "<figure class=\"drawing\" role=\"img\" aria-label=\"{label}\">\n{svg}\n</figure>\n"
            )
        }
        BlockResult::Several(results) => results.into_iter().map(render).collect(),
        BlockResult::Text { text, style } => {
            let text = escape(&text).replace('\n', "<br>\n");
            match style {
                TextStyle::Normal => format!("<p>{text}</p>\n"),
                TextStyle::Heading => format!("<h4>{text}</h4>\n"),
                TextStyle::Muted => format!("<p class=\"muted\">{text}</p>\n"),
                TextStyle::Error => format!("<p class=\"error\">{text}</p>\n"),
            }
        }
        BlockResult::Markdown(text) => outside(&text),
        BlockResult::Items(items) => {
            let items: String = items.iter().map(detailed).collect();
            format!("<ul>\n{items}</ul>\n")
        }
        BlockResult::Link { label, url } => match url {
            Some(url) => format!("<p><a href=\"{}\">{}</a></p>\n", attr(&url), escape(&label)),
            None => format!("<p>{}</p>\n", escape(&label)),
        },
        BlockResult::Unavailable(message) => {
            format!("<p class=\"unavailable\">{}</p>\n", escape(&message))
        }
        BlockResult::Later(run) => render(run()),
    }
}

fn item(text: &str) -> String {
    format!("<li>{}</li>\n", escape(text))
}

fn detailed((text, detail): &(String, Option<String>)) -> String {
    let detail = detail
        .iter()
        .map(|detail| format!(" <span class=\"muted\">{}</span>", escape(detail)))
        .collect::<String>();
    format!("<li>{}{detail}</li>\n", escape(text))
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
    let head = match columns {
        [] => String::new(),
        columns => format!("<thead>\n{}</thead>\n", cells("th", columns)),
    };
    let body: String = rows.iter().map(|r| cells("td", r)).collect();
    format!("<table class=\"base\">\n{head}<tbody>\n{body}</tbody>\n</table>\n")
}

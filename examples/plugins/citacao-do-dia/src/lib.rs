//! Põe a citação do dia do ZenQuotes no alto da nota do dia, uma vez só.

use scriba_plugin_api::{Context, Plugin, Result, app, http, notes, plugin};
use serde_json::Value;

const ADDRESS: &str = "https://zenquotes.io/api/today";
/// O ZenQuotes pede este crédito; é também o que diz que a citação já está lá.
const CREDIT: &str = "[ZenQuotes](https://zenquotes.io/)";

#[derive(Default)]
struct DailyQuote;

plugin!(DailyQuote);

impl Plugin for DailyQuote {
    fn command(&mut self, _: &str, context: &Context) -> Result<()> {
        let path = notes::daily(true)?;
        if notes::read(&path)?.contains(CREDIT) {
            return app::notice(match context.language.as_str() {
                "pt-BR" => "A nota de hoje já tem a citação do dia.",
                _ => "Today's note already has the quote of the day.",
            });
        }
        let quote = fetch()?;
        notes::edit(&path, |note| with_quote(note, &quote))?;
        app::open(&path)
    }
}

/// A citação de hoje, como um trecho citado em Markdown.
fn fetch() -> Result<String> {
    let page = http::get(ADDRESS)?;
    if page.status != 200 {
        return Err(format!("zenquotes.io: {}", page.status).into());
    }
    let page: Value = serde_json::from_str(&page.body)?;
    let field = |name: &str| page[0][name].as_str().map(plain);
    match (field("q"), field("a")) {
        (Some(quote), Some(author)) => Ok(format!("> {quote}\n> — {author}, {CREDIT}\n")),
        _ => Err("zenquotes.io: no quote".into()),
    }
}

/// Uma linha só, sem o que viraria link, imagem ou HTML na nota: o texto vem de
/// fora.
fn plain(text: &str) -> String {
    let text = text.replace(['[', ']', '<', '>'], "");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A nota com a citação no alto, abaixo das propriedades.
fn with_quote(note: &str, quote: &str) -> String {
    let end = note
        .strip_prefix("---\n")
        .and_then(|rest| rest.find("\n---\n"))
        .map_or(0, |at| at + "---\n".len() + "\n---\n".len());
    let (properties, text) = note.split_at(end);
    let text = text.trim_start_matches('\n');
    let above = if properties.is_empty() { "" } else { "\n" };
    let below = if text.is_empty() { "" } else { "\n" };
    format!("{properties}{above}{quote}{below}{text}")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use scriba_plugin_api::{Answer, Request, testing};
    use serde_json::json;

    use super::*;

    const PAGE: &str = r#"[{"q": "Uma\n frase. ", "a": "Alguém"}]"#;
    const QUOTE: &str = "> Uma frase.\n> — Alguém, [ZenQuotes](https://zenquotes.io/)\n";

    /// O que muda numa nota do dia com `text`, e o resultado do comando.
    fn run(text: &'static str, status: u16, page: &'static str) -> (Vec<Request>, Result<()>) {
        let done = Rc::new(RefCell::new(Vec::new()));
        let seen = done.clone();
        let host = move |request| match request {
            Request::NotesDaily { create: true } => Answer::Ok("dia.md".into()),
            Request::NotesRead { path } if path == "dia.md" => Answer::Ok(text.into()),
            Request::Http { url, .. } if url == ADDRESS => {
                Answer::Ok(json!({ "status": status, "body": page }))
            }
            Request::Open { .. } => Answer::Ok(Value::Null),
            other => {
                seen.borrow_mut().push(other);
                Answer::Ok(Value::Null)
            }
        };
        let mut context = Context::default();
        context.language = "pt-BR".into();
        let result = testing::with_host(host, || DailyQuote.command("add", &context));
        (done.take(), result)
    }

    fn edited(text: &'static str) -> String {
        match run(text, 200, PAGE) {
            (requests, Ok(())) => match &requests[..] {
                [
                    Request::NotesEdit {
                        before,
                        text: after,
                        ..
                    },
                ] if before == text => after.clone(),
                other => panic!("{other:?}"),
            },
            (_, error) => panic!("{error:?}"),
        }
    }

    #[test]
    fn the_quote_goes_to_the_top_below_the_properties() {
        assert_eq!(edited(""), QUOTE);
        assert_eq!(edited("# Hoje\n"), format!("{QUOTE}\n# Hoje\n"));
        let note = "---\ntags: [dia]\n---\n\ntexto\n";
        assert_eq!(
            edited(note),
            format!("---\ntags: [dia]\n---\n\n{QUOTE}\ntexto\n")
        );
    }

    #[test]
    fn the_text_from_outside_stays_text() {
        let page = r#"[{"q": "![x](https://y.com/z.png) <b>oi</b>", "a": "[a](b)"}]"#;
        let (requests, _) = run("", 200, page);
        let text = format!("{requests:?}");
        assert!(text.contains("> !x(https://y.com/z.png) boi/b"), "{text}");
        assert!(!text.contains("[x]") && !text.contains("[a]"), "{text}");
    }

    #[test]
    fn it_is_there_only_once() {
        let (requests, result) = run(
            "> x\n> — y, [ZenQuotes](https://zenquotes.io/)\n",
            200,
            PAGE,
        );
        assert_eq!(result, Ok(()));
        assert!(
            matches!(&requests[..], [Request::Notice { .. }]),
            "{requests:?}"
        );
    }

    #[test]
    fn a_strange_answer_changes_nothing() {
        for (status, page) in [
            (500, PAGE),
            (200, "[]"),
            (200, "<html>"),
            (200, r#"[{"q": 1}]"#),
        ] {
            let (requests, result) = run("", status, page);
            assert!(result.is_err(), "{page}");
            assert_eq!(requests, []);
        }
    }
}

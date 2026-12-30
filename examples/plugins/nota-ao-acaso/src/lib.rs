//! Abre uma nota qualquer do vault, que não seja a que já está aberta nem a
//! última que ele abriu.

use scriba_plugin_api::{Context, Plugin, Result, app, notes, plugin, store};

const LAST: &str = "last";

#[derive(Default)]
struct RandomNote;

plugin!(RandomNote);

impl Plugin for RandomNote {
    fn command(&mut self, _: &str, context: &Context) -> Result<()> {
        let last = store::get(LAST)?;
        let mut paths = notes::list()?;
        paths.retain(|path| Some(path) != context.note.as_ref() && last != path.as_str());
        let Some(path) = paths.get(app::pick(paths.len())?) else {
            return app::notice(match context.language.as_str() {
                "pt-BR" => "Não há outra nota neste vault.",
                _ => "There is no other note in this vault.",
            });
        };
        app::open(path)?;
        store::set(LAST, path.as_str())
    }

    /// Quantas notas há para sortear.
    fn status(&mut self, context: &Context) -> Result<Option<String>> {
        let count = notes::list()?.len();
        Ok(Some(match context.language.as_str() {
            "pt-BR" => format!("{count} notas"),
            _ => format!("{count} notes"),
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use scriba_plugin_api::{Answer, Request, testing};
    use serde_json::{Value, json};

    use super::*;

    /// O que ele abre, ou o aviso que dá, quando o vault tem `paths`.
    fn run(paths: &'static [&'static str]) -> Request {
        let done = Rc::new(RefCell::new(None));
        let seen = done.clone();
        let host = move |request| {
            Answer::Ok(match request {
                Request::NotesList => json!(paths),
                Request::StoreGet { .. } => json!("b.md"),
                Request::Random { .. } => json!([0, 0, 0, 0, 0, 0, 0, 5]),
                Request::StoreSet { .. } => Value::Null,
                other => {
                    *seen.borrow_mut() = Some(other);
                    Value::Null
                }
            })
        };
        let mut context = Context::default();
        context.note = Some("a.md".into());
        testing::with_host(host, || RandomNote.command("open", &context)).unwrap();
        done.take().unwrap()
    }

    #[test]
    fn it_opens_another_note() {
        let path = "d.md".to_owned();
        assert_eq!(
            run(&["a.md", "b.md", "c.md", "d.md"]),
            Request::Open { path }
        );
    }

    #[test]
    fn it_says_there_is_none() {
        assert!(matches!(run(&["a.md", "b.md"]), Request::Notice { .. }));
    }
}

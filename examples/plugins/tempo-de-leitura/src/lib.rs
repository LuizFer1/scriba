//! O tempo de leitura da nota em que o bloco `leitura` está. Com um texto
//! dentro do bloco, conta o texto.

use scriba_plugin_api::{Block, Content, Context, Plugin, Result, notes, plugin};

#[derive(Default)]
struct ReadingTime;

plugin!(ReadingTime);

impl Plugin for ReadingTime {
    fn block(&mut self, block: &Block, context: &Context) -> Result<Content> {
        let text = match &context.note {
            Some(note) if block.body.trim().is_empty() => notes::read(note)?,
            _ => block.body.clone(),
        };
        // As marcas do Markdown (`##`, `-`, `|`) não são palavras.
        let word = |word: &&str| word.contains(char::is_alphanumeric);
        let words = text.split_whitespace().filter(word).count();
        let speed = context.number("ppm").unwrap_or(220.).max(1.);
        let minutes = (words as f64 / speed).ceil();
        Ok(Content::markdown(match context.language.as_str() {
            "pt-BR" => format!("**{minutes} min** de leitura · {words} palavras"),
            _ => format!("**{minutes} min** read · {words} words"),
        }))
    }
}

#[cfg(test)]
mod tests {
    use scriba_plugin_api::{Answer, Request, testing};

    use super::*;

    #[test]
    fn it_counts_the_note_or_the_body() {
        let mut context = Context::default();
        context.language = "pt-BR".into();
        context.note = Some("a.md".into());
        context.options.insert("ppm".into(), 100.into());
        let host = |request| match request {
            Request::NotesRead { path } if path == "a.md" => Answer::Ok("x ".repeat(250).into()),
            other => panic!("{other:?}"),
        };
        let show = |body: &str| ReadingTime.block(&Block::new("leitura", body), &context);
        let note = testing::with_host(host, || show("\n"));
        let expected = Content::markdown("**3 min** de leitura · 250 palavras");
        assert_eq!(note, Ok(expected));
        let expected = Content::markdown("**1 min** de leitura · 2 palavras");
        assert_eq!(show("## duas\n- palavras — |"), Ok(expected));
    }
}

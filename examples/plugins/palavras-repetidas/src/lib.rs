//! Um painel com as palavras que mais se repetem na nota em foco.

use std::collections::BTreeMap;

use scriba_plugin_api::{
    Content, Context, Item, Panel, Part, Plugin, Result, TextStyle, notes, plugin,
};

#[derive(Default)]
struct RepeatedWords;

plugin!(RepeatedWords);

/// Quantas palavras o painel mostra.
const SHOWN: usize = 30;
/// Palavras menores que isto ligam as outras e não contam.
const SHORTEST: usize = 4;
/// As comuns demais para dizer algo, em português e em inglês.
const COMMON: [&str; 43] = [
    "about", "also", "aqui", "assim", "been", "cada", "como", "depois", "dela", "dele", "desde",
    "disso", "ainda", "entre", "essa", "esse", "esta", "este", "from", "have", "isso", "isto",
    "mais", "mesmo", "muito", "onde", "para", "pela", "pelo", "porque", "quando", "quem", "sobre",
    "também", "that", "their", "there", "they", "this", "were", "when", "with", "your",
];

impl Plugin for RepeatedWords {
    fn panel(&mut self, _: &Panel, context: &Context) -> Result<Content> {
        let portuguese = context.language == "pt-BR";
        let say = |pt_br: &str, en: &str| {
            let text = if portuguese { pt_br } else { en };
            Content::default().with(Part::styled(text, TextStyle::Muted))
        };
        let Some(note) = &context.note else {
            return Ok(say(
                "Abra uma nota para ver as palavras dela.",
                "Open a note to see its words.",
            ));
        };
        let words = repeated(&notes::read(note)?);
        if words.is_empty() {
            return Ok(say(
                "Nenhuma palavra se repete nesta nota.",
                "No word repeats in this note.",
            ));
        }
        let item = |(word, times): (String, usize)| Item::new(word).detail(format!("{times}×"));
        let items = words.into_iter().take(SHOWN).map(item).collect();
        Ok(Content::default().with(Part::List { items }))
    }
}

/// As palavras que aparecem mais de uma vez, da mais repetida para a menos.
fn repeated(text: &str) -> Vec<(String, usize)> {
    let mut count = BTreeMap::<String, usize>::new();
    for line in prose(text) {
        for word in line.split(|letter: char| !letter.is_alphabetic()) {
            let word = word.to_lowercase();
            if word.chars().count() >= SHORTEST && !COMMON.contains(&word.as_str()) {
                *count.entry(word).or_default() += 1;
            }
        }
    }
    let mut words: Vec<_> = count.into_iter().filter(|(_, times)| *times > 1).collect();
    // O mapa já vem em ordem alfabética, que fica nos empates.
    words.sort_by_key(|(_, times)| std::cmp::Reverse(*times));
    words
}

/// As linhas da nota sem as propriedades nem os blocos de código.
fn prose(text: &str) -> impl Iterator<Item = &str> {
    let mut properties = text.starts_with("---\n");
    let mut code = false;
    text.lines().enumerate().filter_map(move |(ix, line)| {
        if properties {
            properties = ix == 0 || line != "---";
            return None;
        }
        let fence = line.trim_start().starts_with("```");
        code ^= fence;
        (!code && !fence).then_some(line)
    })
}

#[cfg(test)]
mod tests {
    use scriba_plugin_api::{Answer, Request, testing};

    use super::*;

    #[test]
    fn the_most_repeated_comes_first_and_ties_go_by_name() {
        let text = "Bolo, cenoura e milho: bolo de cenoura. Milho? BOLO!";
        let expected = [("bolo", 3), ("cenoura", 2), ("milho", 2)];
        assert_eq!(repeated(text), expected.map(|(word, n)| (word.into(), n)));
    }

    #[test]
    fn short_common_and_code_words_do_not_count() {
        let text = "---\ntags: tags tags\n---\nde de para para that that\n\
            ```rust\nlet conta = conta + conta;\n```\n2024 2024 café, café";
        assert_eq!(repeated(text), [("café".to_owned(), 2)]);
    }

    #[test]
    fn the_panel_says_what_is_missing() {
        let show = |note: Option<&str>, text: &'static str| {
            let mut context = Context::default();
            context.language = "pt-BR".into();
            context.note = note.map(str::to_owned);
            let host = move |request| match request {
                Request::NotesRead { .. } => Answer::Ok(text.into()),
                other => panic!("{other:?}"),
            };
            testing::with_host(host, || RepeatedWords.panel(&Panel::new("words"), &context))
                .unwrap()
        };
        let muted = |text: &str| Content::default().with(Part::styled(text, TextStyle::Muted));
        assert_eq!(
            show(None, ""),
            muted("Abra uma nota para ver as palavras dela.")
        );
        assert_eq!(
            show(Some("a.md"), "bolo"),
            muted("Nenhuma palavra se repete nesta nota.")
        );
        let list = Part::List {
            items: vec![Item::new("bolo").detail("2×")],
        };
        assert_eq!(
            show(Some("a.md"), "bolo bolo"),
            Content::default().with(list)
        );
    }
}

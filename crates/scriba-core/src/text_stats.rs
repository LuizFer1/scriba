//! Contagens de um texto Markdown, sem os comentários `%%x%%`.

use crate::markup;

/// Texto sem os comentários.
fn visible(text: &str) -> String {
    // Sem `%%` não há comentário: poupa a leitura do Markdown a cada tecla.
    if !text.contains("%%") {
        return text.to_owned();
    }
    let code = markup::code_ranges(text);
    let mut visible = String::with_capacity(text.len());
    let mut from = 0;
    for comment in markup::comments(text, &code) {
        visible.push_str(text.get(from..comment.start).unwrap_or(""));
        // Um espaço impede que o texto dos dois lados vire uma só palavra.
        visible.push(' ');
        from = comment.end;
    }
    visible.push_str(text.get(from..).unwrap_or(""));
    visible
}

/// Palavras: trechos separados por espaço com alguma letra ou número.
pub fn words(text: &str) -> usize {
    visible(text)
        .split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count()
}

/// Caracteres, sem os dos comentários.
pub fn chars(text: &str) -> usize {
    visible(text).chars().count()
}

/// Minutos de leitura a 200 palavras por minuto, arredondando para cima.
pub fn reading_minutes(words: usize) -> usize {
    words.div_ceil(200)
}

#[cfg(test)]
mod tests {
    use super::{chars, reading_minutes, words};

    #[test]
    fn reading_time_rounds_up() {
        assert_eq!(reading_minutes(0), 0);
        assert_eq!(reading_minutes(1), 1);
        assert_eq!(reading_minutes(200), 1);
        assert_eq!(reading_minutes(201), 2);
    }

    #[test]
    fn words_are_counted_ignoring_markup_symbols() {
        assert_eq!(words(""), 0);
        assert_eq!(words("# Título\n\n- [ ] ação número 2"), 4);
        assert_eq!(words("**negrito** — e   ç"), 3);
    }

    #[test]
    fn comments_do_not_count() {
        assert_eq!(words("um %%dois três%% quatro"), 2);
        assert_eq!(words("a%%b%%c"), 2);
        assert_eq!(words("um\n%%\ndois\n%%\ntrês"), 2);
        assert_eq!(words("um %% sem fim"), 1);
        assert_eq!(chars("ab%%cd%%ef"), 5);
    }
}

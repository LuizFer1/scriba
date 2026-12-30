//! O microfone também ouve as caixas de som: a fala dos outros volta, igual ou
//! quase, como se fosse de quem gravou.

/// De quantas palavras em diante uma fala é comprida o bastante para se
/// reconhecer no meio de outra.
const TELLING: usize = 4;

/// Se `own` é o que os outros disseram ao mesmo tempo, em `others`: as mesmas
/// palavras na mesma ordem, com até duas trocadas em cada cinco.
pub fn repeats(own: &str, others: &str) -> bool {
    let (own, others) = (words(own), words(others));
    // Um "sim" aparece em qualquer fala: só vale contra outra do tamanho dele.
    if own.is_empty() || own.len() < TELLING && others.len() >= own.len() + TELLING {
        return false;
    }
    distance(&own, &others) * 5 <= own.len() * 2
}

fn words(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|word| !word.is_empty());
    words.map(str::to_lowercase).collect()
}

/// Quantas palavras de `part` faltam, sobram ou mudam no trecho de `whole` mais
/// parecido com ela.
fn distance(part: &[String], whole: &[String]) -> usize {
    // Começar em qualquer ponto de `whole` não custa nada.
    let mut row = vec![0; whole.len() + 1];
    for (at, word) in part.iter().enumerate() {
        let mut corner = row[0];
        row[0] = at + 1;
        for (n, other) in whole.iter().enumerate() {
            let changed = corner + usize::from(word != other);
            corner = row[n + 1];
            row[n + 1] = changed.min(corner + 1).min(row[n] + 1);
        }
    }
    // Acabar também não.
    row.into_iter().min().unwrap_or(part.len())
}

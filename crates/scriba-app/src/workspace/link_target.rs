//! Leitura pura dos alvos de link: destino, título e trecho de uma nota.

/// Para onde um link escrito aponta.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    /// Endereço fora do vault (`https:`, `mailto:`...).
    External(String),
    /// Arquivo (vazio é a própria nota) e trecho: título ou `^bloco`.
    Internal {
        file: String,
        fragment: Option<String>,
    },
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|&b| char::from(b).to_digit(16));
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                decoded.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, ..) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}

/// Se começa com um esquema de URL. Uma letra só é unidade do Windows.
fn has_scheme(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    })
}

pub(crate) fn destination(target: &str, wiki: bool) -> Destination {
    let target = if wiki {
        // `[[nota|apelido]]`; em tabelas a barra vem escapada.
        let name = target.split('|').next().unwrap_or("");
        name.trim_end_matches('\\').trim().to_owned()
    } else {
        let raw = target.trim().trim_start_matches('<').trim_end_matches('>');
        if has_scheme(raw) {
            return Destination::External(raw.to_owned());
        }
        percent_decode(raw)
    };
    let (file, fragment) = match target.split_once('#') {
        Some((file, fragment)) => (file, Some(fragment.trim().to_owned())),
        None => (target.as_str(), None),
    };
    Destination::Internal {
        file: file.trim().to_owned(),
        fragment: fragment.filter(|fragment| !fragment.is_empty()),
    }
}

/// Texto de um título sem os `#`.
pub(crate) fn heading(line: &str) -> Option<(usize, &str)> {
    let text = line.trim_start_matches(' ');
    let level = text.len() - text.trim_start_matches('#').len();
    let rest = &text[level..];
    ((1..=6).contains(&level) && rest.starts_with([' ', '\t']))
        .then(|| (level, rest.trim().trim_end_matches('#').trim_end()))
}

/// Onde fica o trecho `fragment` em `content`: do título até o próximo do mesmo
/// nível, ou a linha marcada com `^bloco`.
pub(crate) fn section(content: &str, fragment: &str) -> Option<std::ops::Range<usize>> {
    let block = fragment.starts_with('^');
    // `[[nota#A#B]]` aponta para o último.
    let wanted = fragment
        .rsplit('#')
        .next()
        .unwrap_or(fragment)
        .to_lowercase();
    let mut at = 0;
    let mut found: Option<(usize, usize)> = None;
    let mut fenced = false;
    for line in content.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let text = line.trim_end_matches(['\n', '\r']);
        if text.trim_start().starts_with("```") || text.trim_start().starts_with("~~~") {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        if block {
            if text.to_lowercase().split_whitespace().next_back() == Some(wanted.as_str()) {
                return Some(start..start + text.len());
            }
            continue;
        }
        let Some((level, title)) = heading(text) else {
            continue;
        };
        match found {
            None if title.to_lowercase() == wanted => found = Some((start, level)),
            Some((from, depth)) if level <= depth => return Some(from..start),
            _ => {}
        }
    }
    found.map(|(from, _)| from..content.len())
}

/// O corpo da nota, sem o frontmatter.
pub(crate) fn without_frontmatter(content: &str) -> &str {
    let mut lines = content.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return content;
    }
    let mut at = content.find('\n').map_or(content.len(), |end| end + 1);
    for line in lines {
        at += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return &content[at..];
        }
    }
    content
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{Destination, destination, section, without_frontmatter};

    fn internal(file: &str, fragment: Option<&str>) -> Destination {
        Destination::Internal {
            file: file.into(),
            fragment: fragment.map(str::to_owned),
        }
    }

    #[test]
    fn link_targets_are_split_into_file_and_fragment() {
        assert_eq!(destination("Nota", true), internal("Nota", None));
        assert_eq!(
            destination("a/Nota#Seção|x", true),
            internal("a/Nota", Some("Seção"))
        );
        assert_eq!(destination("Nota\\|apelido", true), internal("Nota", None));
        assert_eq!(destination("#^abc", true), internal("", Some("^abc")));
        assert_eq!(
            destination("a%20b.md#c", false),
            internal("a b.md", Some("c"))
        );
        assert_eq!(destination("<a b.md>", false), internal("a b.md", None));
        assert_eq!(
            destination("https://x.org/#y", false),
            Destination::External("https://x.org/#y".into())
        );
        assert_eq!(destination("C:\\x.md", false), internal("C:\\x.md", None));
    }

    #[test]
    fn a_fragment_finds_its_section_or_block() {
        let text = "# A\num\n## B\ndois ^id\n```\n# não\n```\n# C\n";
        assert_eq!(
            &text[section(text, "b").unwrap()],
            "## B\ndois ^id\n```\n# não\n```\n"
        );
        assert_eq!(
            &text[section(text, "A#B").unwrap()].lines().next(),
            &Some("## B")
        );
        assert_eq!(&text[section(text, "^id").unwrap()], "dois ^id");
        assert_eq!(section(text, "não"), None);
    }

    #[test]
    fn embeds_leave_the_frontmatter_out() {
        assert_eq!(without_frontmatter("---\r\na: 1\r\n---\r\ncorpo"), "corpo");
        assert_eq!(without_frontmatter("---\nsem fim"), "---\nsem fim");
        assert_eq!(without_frontmatter("texto"), "texto");
    }
}

//! Onde uma linha nova cabe sem partir o que já está escrito.

use pulldown_cmark::{Event, Parser, Tag};

use super::parser_options;

/// `at`, ou o primeiro lugar depois dele em que uma linha própria não parte uma
/// frase nem um bloco. Uma lista ou citação conta inteira: solta dela, uma
/// sublista recuada viraria código.
pub fn free_line(source: &str, at: usize) -> usize {
    let mut depth = 0_usize;
    let around = Parser::new_ext(source, parser_options())
        .into_offset_iter()
        .find_map(|(event, range)| match event {
            Event::Start(tag) => {
                depth += 1;
                (depth == 1 && range.contains(&at)).then_some((tag, range))
            }
            Event::End(_) => {
                depth -= 1;
                None
            }
            _ => None,
        });
    let end = match around {
        // Nada pode vir antes das propriedades.
        Some((Tag::MetadataBlock(_), block)) => block.end,
        Some((Tag::Paragraph, _)) | None => {
            if at == 0 || source[..at].ends_with('\n') {
                return at;
            }
            source[at..].find('\n').map_or(source.len(), |len| at + len)
        }
        Some((_, block)) if at <= block.start => return at,
        Some((_, block)) => block.end,
    };
    at.max(source[..end].trim_end_matches(['\r', '\n']).len())
}

#[cfg(test)]
mod tests {
    use super::free_line;

    /// O texto antes do lugar achado para quem está em `|`.
    fn before(marked: &str) -> String {
        let at = marked.find('|').unwrap();
        let source = marked.replacen('|', "", 1);
        source[..free_line(&source, at)].to_owned()
    }

    #[test]
    fn a_sentence_is_not_split() {
        assert_eq!(before("um e| meio\r\ndois"), "um e meio");
        assert_eq!(before("um e| meio"), "um e meio");
        assert_eq!(before("um\n|dois"), "um\n");
        assert_eq!(before("|um"), "");
        assert_eq!(before("um\n\n|\n\ndois"), "um\n\n");
        assert_eq!(before("# Tí|tulo\n\num"), "# Título");
        assert_eq!(before("Tí|tulo\n===\num"), "Título\n===");
    }

    #[test]
    fn a_list_and_a_quote_count_whole() {
        let list = "- a\n- b\n\t- c\n\n\t- d";
        for marked in [
            "- a|\n- b\n\t- c\n\n\t- d\n\nfim",
            "- a\n- b\n|\t- c\n\n\t- d\n\nfim",
        ] {
            assert_eq!(before(marked), list, "{marked}");
        }
        assert_eq!(before("|- a\n- b\n"), "");
        assert_eq!(before("- a\n- b\n|"), "- a\n- b\n");
        assert_eq!(before("> [!note] T|\n> um\n\nfim"), "> [!note] T\n> um");
    }

    #[test]
    fn the_properties_code_and_tables_count_whole() {
        let note = "---\na: b\n---";
        assert_eq!(before("|---\na: b\n---\n# T\n"), note);
        assert_eq!(before("---\na: |b\n---\n# T\n"), note);
        assert_eq!(before("```\nx|\ny\n```\nfim"), "```\nx\ny\n```");
        assert_eq!(before("|```\nx\n```\n"), "");
        let table = "a | b\n--|--\nc | d";
        assert_eq!(free_line(&format!("{table}\n\nfim"), 9), table.len());
        assert_eq!(before("<div>\na|\n</div>\n\nfim"), "<div>\na\n</div>");
    }
}

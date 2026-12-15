//! Leitor de realce (`==x==`) e comentário (`%%x%%`) do Markdown do Obsidian.

use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag};

/// Intervalos de código (em linha e em bloco), em ordem.
pub fn code_ranges(content: &str) -> Vec<Range<usize>> {
    Parser::new(content)
        .into_offset_iter()
        .filter(|(event, _)| matches!(event, Event::Code(_) | Event::Start(Tag::CodeBlock(_))))
        .map(|(_, range)| range)
        .collect()
}

/// Comentários `%%...%%`, na mesma linha ou entre linhas. Como no Obsidian,
/// um `%%` sem par faz do resto do documento um comentário. Um `%%` dentro de
/// código não abre comentário.
pub fn comments(content: &str, code: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = find_marker(content, "%%", from, code) {
        let end = find_marker(content, "%%", start + 2, code).map_or(content.len(), |i| i + 2);
        found.push(start..end);
        from = end;
    }
    found
}

/// Realces `==x==`: só com par fechado na mesma linha, fora de código, de
/// comentário e de linha de sublinhado Setext.
pub fn highlights(
    content: &str,
    code: &[Range<usize>],
    comments: &[Range<usize>],
) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut line_start = 0;
    for line in content.split_inclusive('\n') {
        let line_end = line_start + line.len();
        if !is_underline(line) {
            highlights_in_line(content, line_start..line_end, code, comments, &mut found);
        }
        line_start = line_end;
    }
    found
}

fn highlights_in_line(
    content: &str,
    line: Range<usize>,
    code: &[Range<usize>],
    comments: &[Range<usize>],
    found: &mut Vec<Range<usize>>,
) {
    let free = |at: usize| !covers(code, at) && !covers(comments, at);
    let Some(text) = content.get(line.clone()) else {
        return;
    };
    let mut from = 0;
    while let Some(i) = text.get(from..).and_then(|rest| rest.find("==")) {
        let start = line.start + from + i;
        from = from + i;
        if !free(start) {
            from += 2;
            continue;
        }
        let close = (start + 3..line.end)
            .find(|&at| content.get(at..).is_some_and(|rest| rest.starts_with("==")) && free(at));
        let Some(close) = close else {
            from += 2;
            continue;
        };
        found.push(start..close + 2);
        from = close + 2 - line.start;
    }
}

/// Linha só de `=`, que sublinha um título Setext.
fn is_underline(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty() && line.bytes().all(|b| b == b'=')
}

/// Primeiro `marker` a partir de `from` que não cai em `skip`.
fn find_marker(
    content: &str,
    marker: &str,
    mut from: usize,
    skip: &[Range<usize>],
) -> Option<usize> {
    loop {
        let at = from + content.get(from..)?.find(marker)?;
        if !covers(skip, at) {
            return Some(at);
        }
        from = at + marker.len();
    }
}

/// Se `offset` está em algum de `ranges`, que estão em ordem.
fn covers(ranges: &[Range<usize>], offset: usize) -> bool {
    let next = ranges.partition_point(|r| r.end <= offset);
    ranges.get(next).is_some_and(|r| r.start <= offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(content: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
        let code = code_ranges(content);
        let comments = comments(content, &code);
        let highlights = highlights(content, &code, &comments);
        (comments, highlights)
    }

    fn texts<'a>(content: &'a str, ranges: &[Range<usize>]) -> Vec<&'a str> {
        ranges
            .iter()
            .filter_map(|r| content.get(r.clone()))
            .collect()
    }

    #[test]
    fn inline_and_block_comments_are_found() {
        let content = "a %%nota%% b\n%%\nbloco\n%%\nfim";
        let (comments, _) = read(content);
        assert_eq!(texts(content, &comments), ["%%nota%%", "%%\nbloco\n%%"]);
    }

    #[test]
    fn an_unclosed_comment_follows_obsidian() {
        // Escolha: como no Obsidian, `%%` sem par comenta o resto do documento.
        let content = "antes %%aberto\ndepois ==x==";
        let (comments, highlights) = read(content);
        assert_eq!(texts(content, &comments), ["%%aberto\ndepois ==x=="]);
        assert!(highlights.is_empty());
    }

    #[test]
    fn a_comment_closes_outside_code() {
        let content = "%%\n```\n%%\n```\n%%";
        let (comments, _) = read(content);
        assert_eq!(texts(content, &comments), [content]);
    }

    #[test]
    fn nothing_inside_code_counts() {
        let content = "`%%a%%` e `==b==`\n```\n%%\n==c==\n```\n";
        let (comments, highlights) = read(content);
        assert!(comments.is_empty());
        assert!(highlights.is_empty());
    }

    #[test]
    fn highlight_needs_a_closed_pair_on_the_same_line() {
        let content = "==um== e ==dois\nainda e ====\n%%==c==%% ==ok==";
        let (_, highlights) = read(content);
        assert_eq!(texts(content, &highlights), ["==um==", "==ok=="]);
    }

    #[test]
    fn a_setext_underline_is_not_a_highlight() {
        let content = "Título\n===\n\nTítulo ==dois==\n======\n";
        let (_, highlights) = read(content);
        assert_eq!(texts(content, &highlights), ["==dois=="]);
    }
}

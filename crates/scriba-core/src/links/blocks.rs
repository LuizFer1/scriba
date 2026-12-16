//! Trechos de uma nota: títulos, seções, blocos e frontmatter.

/// O `^id` no fim da linha, pela regra do Obsidian: `^` seguido só de A-Z, a-z,
/// 0-9 e hífen, precedido de espaço, tab ou do começo.
pub fn block_id(body: &str) -> Option<std::ops::Range<usize>> {
    let trimmed = body.trim_end();
    let at = trimmed.rfind('^')?;
    let name = &trimmed[at + 1..];
    let spaced = trimmed[..at].is_empty() || trimmed[..at].ends_with([' ', '\t']);
    let valid = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    (spaced && valid).then_some(at..trimmed.len())
}

/// Texto de um título sem os `#`.
pub fn heading(line: &str) -> Option<(usize, &str)> {
    let text = line.trim_start_matches(' ');
    let level = text.len() - text.trim_start_matches('#').len();
    let rest = &text[level..];
    ((1..=6).contains(&level) && rest.starts_with([' ', '\t']))
        .then(|| (level, rest.trim().trim_end_matches('#').trim_end()))
}

/// Linha que abre ou fecha um bloco de código cercado.
pub(super) fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

/// Onde fica o trecho `fragment` em `content`: do título até o próximo do mesmo
/// nível, ou a linha marcada com `^bloco`.
pub fn section(content: &str, fragment: &str) -> Option<std::ops::Range<usize>> {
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
        if is_fence(text) {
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
pub fn without_frontmatter(content: &str) -> &str {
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

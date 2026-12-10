//! Extração de links, tags e propriedades de uma nota.

use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag};

use super::{Link, LinkKind, NoteData, TagUse, frontmatter, percent_decode};

/// Extensões que tornam o destino de um link Markdown um arquivo do vault.
const LOCAL_EXTENSIONS: [&str; 15] = [
    "md", "png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "pdf", "mp3", "mp4", "wav", "webm",
    "ogg", "m4a",
];

/// Número e texto da linha de uma posição, para mostrar o contexto.
struct Lines<'a> {
    content: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(content: &'a str) -> Self {
        let breaks = content.match_indices('\n').map(|(i, _)| i + 1);
        Self {
            content,
            starts: std::iter::once(0).chain(breaks).collect(),
        }
    }

    fn at(&self, offset: usize) -> (usize, String) {
        let line = self.starts.partition_point(|&start| start <= offset);
        let start = self.starts[line - 1];
        let text = self.content[start..].split('\n').next().unwrap_or("");
        (line, text.trim_end_matches('\r').to_owned())
    }
}

/// Intervalo do conteúdo entre as linhas `---` e o fim da linha que fecha.
fn find_frontmatter(content: &str, start: usize) -> Option<(Range<usize>, usize)> {
    let mut lines = content[start..].split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let body = start + first.len();
    let mut offset = body;
    for line in lines {
        if matches!(line.trim_end(), "---" | "...") {
            return Some((body..offset, offset + line.len()));
        }
        offset += line.len();
    }
    None
}

/// Link Markdown como o parser o viu, antes de olhar o destino.
struct MarkdownLink {
    range: Range<usize>,
    embed: bool,
    /// Fim do último elemento do texto do link: o `](` vem depois.
    text_end: usize,
}

#[derive(Default)]
struct Structure {
    code: Vec<Range<usize>>,
    html: Vec<Range<usize>>,
    links: Vec<MarkdownLink>,
}

/// Usa o parser de Markdown só para achar código, HTML e links.
fn structure(content: &str, from: usize) -> Structure {
    let options =
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut found = Structure::default();
    // Links e imagens abertos; imagens podem estar dentro de links.
    let mut open: Vec<MarkdownLink> = Vec::new();
    let mut nesting: Vec<bool> = Vec::new();
    for (event, range) in Parser::new_ext(&content[from..], options).into_offset_iter() {
        let range = range.start + from..range.end + from;
        match &event {
            Event::Start(Tag::Link { link_type, .. } | Tag::Image { link_type, .. }) => {
                let inline = *link_type == LinkType::Inline;
                nesting.push(inline);
                if inline {
                    let embed = matches!(event, Event::Start(Tag::Image { .. }));
                    open.push(MarkdownLink {
                        text_end: range.start + if embed { 2 } else { 1 },
                        range,
                        embed,
                    });
                }
                continue;
            }
            Event::End(pulldown_cmark::TagEnd::Link | pulldown_cmark::TagEnd::Image) => {
                if nesting.pop() == Some(true)
                    && let Some(link) = open.pop()
                {
                    if let Some(parent) = open.last_mut() {
                        parent.text_end = parent.text_end.max(link.range.end);
                    }
                    found.links.push(link);
                }
                continue;
            }
            Event::Code(_) | Event::Start(Tag::CodeBlock(_)) => found.code.push(range.clone()),
            Event::Html(_) | Event::InlineHtml(_) | Event::Start(Tag::HtmlBlock) => {
                found.html.push(range.clone());
            }
            _ => {}
        }
        if !matches!(event, Event::End(_))
            && let Some(link) = open.last_mut()
        {
            link.text_end = link.text_end.max(range.end);
        }
    }
    found.links.sort_by_key(|l| l.range.start);
    found
}

/// Se `range` toca algum de `ranges`, que estão em ordem e não se sobrepõem.
fn overlaps(ranges: &[Range<usize>], range: &Range<usize>) -> bool {
    let next = ranges.partition_point(|r| r.end <= range.start);
    ranges.get(next).is_some_and(|r| r.start < range.end)
}

fn contains(ranges: &[Range<usize>], offset: usize) -> bool {
    overlaps(ranges, &(offset..offset + 1))
}

/// Ordena e funde intervalos, como [`overlaps`] exige.
fn merged(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| r.start);
    ranges.dedup_by(|next, kept| {
        let overlap = next.start <= kept.end;
        if overlap {
            kept.end = kept.end.max(next.end);
        }
        overlap
    });
    ranges
}

fn is_escaped(content: &str, offset: usize) -> bool {
    let before = &content.as_bytes()[..offset];
    before.iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1
}

/// Intervalo de `part` (uma fatia de `content`) sem os espaços das pontas.
fn trimmed(part: &str, start: usize) -> Range<usize> {
    let from = start + part.len() - part.trim_start().len();
    from..from + part.trim().len()
}

fn wikilinks(content: &str, code: &[Range<usize>], lines: &Lines) -> Vec<Link> {
    let mut links = Vec::new();
    let mut cursor = 0;
    while let Some(found) = content[cursor..].find("[[") {
        let open = cursor + found;
        cursor = open + 1;
        if is_escaped(content, open) {
            continue;
        }
        let Some(length) = content[open + 2..].find("]]") else {
            break;
        };
        let inner = &content[open + 2..open + 2 + length];
        if inner.contains(['[', ']', '\n']) {
            continue;
        }
        let embed = content[..open].ends_with('!') && !is_escaped(content, open - 1);
        let range = open - usize::from(embed)..open + length + 4;
        if overlaps(code, &range) {
            continue;
        }
        let (mut head, alias) = match inner.split_once('|') {
            Some((head, alias)) => (head, Some(alias.to_owned())),
            None => (inner, None),
        };
        // Em tabelas o `|` do apelido é escrito `\|`.
        if alias.is_some() {
            head = head.strip_suffix('\\').unwrap_or(head);
        }
        let (file, fragment) = match head.split_once('#') {
            Some((file, fragment)) => (file, Some(fragment.trim().to_owned())),
            None => (head, None),
        };
        let target_range = trimmed(file, open + 2);
        if target_range.is_empty() && fragment.as_deref().is_none_or(str::is_empty) {
            continue;
        }
        let (line, context) = lines.at(open);
        cursor = range.end;
        links.push(Link {
            kind: LinkKind::Wiki,
            embed,
            target: content[target_range.clone()].to_owned(),
            written: content[target_range.clone()].to_owned(),
            range,
            target_range,
            fragment,
            alias,
            angle_brackets: false,
            line,
            context,
        });
    }
    links
}

/// Destino entre parênteses a partir de `from`: intervalo e se usa `<>`.
fn destination(content: &str, from: usize, end: usize) -> Option<(Range<usize>, bool)> {
    let open = from + content.get(from..end)?.find("](")? + 2;
    let rest = &content[open..end];
    let start = open + rest.len() - rest.trim_start().len();
    let rest = &content[start..end];
    if let Some(inside) = rest.strip_prefix('<') {
        let length = inside.find('>')?;
        return Some((start + 1..start + 1 + length, true));
    }
    let mut depth = 0;
    let mut escaped = false;
    for (i, c) in rest.char_indices() {
        let stop = match c {
            _ if escaped => false,
            '(' => {
                depth += 1;
                false
            }
            ')' if depth == 0 => true,
            ')' => {
                depth -= 1;
                false
            }
            c => c.is_whitespace(),
        };
        if stop {
            return Some((start..start + i, false));
        }
        escaped = c == '\\' && !escaped;
    }
    None
}

fn markdown_link(content: &str, link: &MarkdownLink, lines: &Lines) -> Option<Link> {
    let (dest, angle_brackets) = destination(content, link.text_end, link.range.end)?;
    let raw = &content[dest.clone()];
    let (path, fragment) = match raw.split_once('#') {
        Some((path, fragment)) => (path, Some(percent_decode(fragment))),
        None => (raw, None),
    };
    // `http:`, `mailto:`, `obsidian:`…
    if path.split('/').next().is_some_and(|s| s.contains(':')) {
        return None;
    }
    let target = percent_decode(path);
    let (_, extension) = target.rsplit_once('.')?;
    if !LOCAL_EXTENSIONS
        .iter()
        .any(|e| extension.eq_ignore_ascii_case(e))
    {
        return None;
    }
    let (line, context) = lines.at(link.range.start);
    Some(Link {
        kind: LinkKind::Markdown,
        embed: link.embed,
        range: link.range.clone(),
        target_range: dest.start..dest.start + path.len(),
        written: path.to_owned(),
        target,
        fragment,
        alias: None,
        angle_brackets,
        line,
        context,
    })
}

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '_' | '-' | '/')
        // Acentos combinantes (texto em NFD) e emojis.
        || matches!(c, '\u{300}'..='\u{36f}' | '\u{1f000}'..='\u{1faff}')
}

fn tags(content: &str, from: usize, excluded: &[Range<usize>]) -> Vec<TagUse> {
    let mut tags = Vec::new();
    for (found, _) in content[from..].match_indices('#') {
        let hash = from + found;
        let starts_word = content[..hash]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || c == '\u{feff}');
        if !starts_word || contains(excluded, hash) {
            continue;
        }
        let rest = &content[hash + 1..];
        let end = rest.find(|c| !is_tag_char(c)).unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches('/');
        // `#1984` não é tag.
        if name.chars().all(|c| c.is_numeric() || c == '/') {
            continue;
        }
        tags.push(TagUse {
            name: name.to_owned(),
            range: hash..hash + 1 + name.len(),
        });
    }
    tags
}

/// Lê os links, tags e propriedades de uma nota. Nunca falha: o que não for
/// reconhecido é texto.
pub fn extract(content: &str) -> NoteData {
    let start = if content.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let frontmatter = find_frontmatter(content, start);
    let body = frontmatter.as_ref().map_or(start, |(_, end)| *end);
    let properties = frontmatter
        .map(|(inner, _)| frontmatter::parse(&content[inner]))
        .unwrap_or_default();

    let lines = Lines::new(content);
    let structure = structure(content, body);
    let mut links = wikilinks(content, &structure.code, &lines);

    let wiki_ranges: Vec<_> = links.iter().map(|l| l.range.clone()).collect();
    let mut excluded = wiki_ranges.clone();
    for markdown in &structure.links {
        if contains(&wiki_ranges, markdown.range.start) {
            continue;
        }
        if let Some((dest, _)) = destination(content, markdown.text_end, markdown.range.end) {
            excluded.push(dest);
        }
        links.extend(markdown_link(content, markdown, &lines));
    }
    links.sort_by_key(|l| l.range.start);

    excluded.extend(structure.code);
    excluded.extend(structure.html);

    NoteData {
        links,
        tags: tags(content, body, &merged(excluded)),
        frontmatter_tags: properties.tags,
        aliases: properties.aliases,
        properties: properties.values,
    }
}

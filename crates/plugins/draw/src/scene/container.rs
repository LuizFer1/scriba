//! A nota `.excalidraw.md` do plugin do Obsidian: a cena numa cerca da seção
//! `Drawing` e, antes dela, listas que o plugin põe acima do que está no JSON.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use super::{MAX_BYTES, Problem, packed};

/// O tamanho de cada bloco do texto compactado, como o plugin grava.
const CHUNK: usize = 256;
/// O tamanho dos ids que o plugin dá aos textos.
const ID_LENGTH: usize = 8;
/// As linhas de um texto que podem parecer o fim de outro item.
const MAX_LOOSE: usize = 100;

/// Os ids dos elementos da cena, cada um com o texto dele.
pub(super) type Ids<'a> = HashMap<&'a str, &'a str>;

/// O `lz-str` 0.2.1 põe um `=` a mais no fim; assim sai como no `lz-string`.
fn pad(packed: &str) -> String {
    let mut packed = packed.trim_end_matches('=').to_owned();
    while !packed.len().is_multiple_of(4) {
        packed.push('=');
    }
    packed
}

/// As linhas com o ponto onde começam.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive('\n').scan(0, |at, line| {
        let start = *at;
        *at += line.len();
        Some((start, line))
    })
}

/// O plugin já usou `#` e hoje usa `##`.
fn is_heading(line: &str, title: &str) -> bool {
    let line = line.trim_end();
    ["## ", "# "]
        .iter()
        .any(|mark| line.strip_prefix(mark) == Some(title))
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// A cerca com a cena.
pub(super) struct Block {
    /// O que está entre as duas linhas da cerca.
    pub body: Range<usize>,
    pub compressed: bool,
    /// Onde começa o título `Drawing`.
    heading: usize,
}

impl Block {
    pub fn find(text: &str) -> Option<Self> {
        let (heading, _) = lines(text)
            .filter(|(_, line)| is_heading(line, "Drawing"))
            .last()?;
        let mut rest = lines(text)
            .skip_while(|(at, _)| *at <= heading)
            .skip_while(|(_, line)| !line.starts_with("```"));
        let (at, fence) = rest.next()?;
        let compressed = match fence.trim_start_matches('`').trim() {
            "json" => false,
            "compressed-json" => true,
            _ => return None,
        };
        let (end, _) = rest.find(|(_, line)| line.starts_with("```"))?;
        Some(Self {
            body: at + fence.len()..end,
            compressed,
            heading,
        })
    }

    /// O JSON da cena. O compactado é medido antes, para não passar do limite.
    pub fn json<'a>(&self, text: &'a str) -> Result<Cow<'a, str>, Problem> {
        let body = text.get(self.body.clone()).unwrap_or_default();
        if !self.compressed {
            return Ok(Cow::Borrowed(body));
        }
        let packed: String = body.split_whitespace().collect();
        if packed::exceeds(&packed, MAX_BYTES) {
            return Err(Problem::TooLarge);
        }
        lz_str::decompress_from_base64(&packed)
            .and_then(|units| String::from_utf16(&units).ok())
            .map(Cow::Owned)
            .ok_or(Problem::BadCompression)
    }

    /// O novo miolo da cerca, na forma em que foi lido.
    pub fn encode(&self, text: &str, json: &str) -> String {
        if !self.compressed {
            return json.to_owned();
        }
        let packed = pad(&lz_str::compress_to_base64(json));
        let packed: Vec<char> = packed.chars().collect();
        let chunks: Vec<String> = packed
            .chunks(CHUNK)
            .map(|chunk| chunk.iter().collect())
            .collect();
        let newline = newline(text);
        let body = text.get(self.body.clone()).unwrap_or_default();
        // As linhas vazias entre o último bloco e o fim da cerca ficam.
        let tail = body.get(body.trim_end().len()..).unwrap_or(newline);
        format!("{}{tail}", chunks.join(&newline.repeat(2)))
    }

    /// Quantas linhas há antes do JSON, para a linha de um erro.
    pub fn lines_before(&self, text: &str) -> usize {
        text.get(..self.body.start)
            .map_or(0, |head| head.matches('\n').count())
    }

    /// Onde começa a linha da cerca: a de um JSON que não se lê.
    pub fn fence_line(&self, text: &str) -> usize {
        self.lines_before(text).max(1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    /// `texto ^id`
    Texts,
    /// `id: [[Nota]]`
    Links,
    /// `id: [[imagem.png]]`
    Files,
}

impl Section {
    const ALL: [Self; 3] = [Self::Texts, Self::Links, Self::Files];

    fn title(self) -> &'static str {
        match self {
            Self::Texts => "Text Elements",
            Self::Links => "Element Links",
            Self::Files => "Embedded Files",
        }
    }

    fn is_title(self, line: &str) -> bool {
        // Desenhos antigos escrevem o das imagens com `f` minúsculo.
        is_heading(line, self.title()) || self == Self::Files && is_heading(line, "Embedded files")
    }

    fn line(self, id: &str, value: &str) -> String {
        match self {
            Self::Texts => format!("{value} ^{id}"),
            // Só uma equação ocupa mais de uma linha.
            Self::Files if value.starts_with("$$") => format!("{id}: {value}"),
            Self::Links | Self::Files => format!("{id}: {}", value.replace(['\r', '\n'], " ")),
        }
    }

    /// Onde a seção começa (o título) e onde está o miolo dela.
    fn find(self, text: &str) -> Option<(usize, Range<usize>)> {
        let limit = drawing_start(text)?;
        let before = || lines(text).take_while(move |(at, _)| *at < limit);
        let (heading, title) = before().filter(|(_, line)| self.is_title(line)).last()?;
        let start = heading + title.len();
        let end = before()
            .skip_while(|(at, _)| *at < start)
            .find(|(_, line)| Self::ALL.iter().any(|one| one.is_title(line)))
            .map_or(limit, |(at, _)| at);
        Some((heading, start..end))
    }
}

/// Um item de uma seção, com o trecho que ocupa no miolo.
struct Entry<'a> {
    id: &'a str,
    value: &'a str,
    span: Range<usize>,
    /// Onde o item é reescrito: depois do prefixo antigo do plugin, se houver.
    from: usize,
}

/// Se `id` cabe numa lista da nota.
pub(crate) fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Como o plugin antigo escrevia o link de um texto, antes dele.
fn skip_old_link(value: &str) -> &str {
    value
        .strip_prefix("%%***>>>text element-link:")
        .and_then(|rest| rest.split_once("<<<***%%"))
        .map_or(value, |(_, text)| text)
}

/// O trecho da lista é o texto inteiro do elemento.
fn says(listed: &str, text: &str) -> bool {
    let (listed, text) = (skip_old_link(listed).trim(), text.trim());
    let letters = |text: &'_ str| text.chars().filter(|c| *c != '\r').collect::<String>();
    listed.len() >= text.len() && letters(listed) == letters(text)
}

/// Os itens de um miolo.
fn parse<'a>(body: &'a str, section: Section, ids: &Ids) -> Vec<Entry<'a>> {
    let mut found: Vec<Entry> = Vec::new();
    // Um texto pode ter várias linhas: começa na primeira e acaba na do `^id`.
    let mut start = None;
    for (at, line) in lines(body) {
        let line = line.trim_end();
        if section != Section::Texts {
            // As linhas de uma equação já estão no item dela.
            if found.last().is_some_and(|last| at < last.span.end) {
                continue;
            }
            if let Some((id, value)) = line.split_once(": ").filter(|(id, _)| is_id(id)) {
                let start = at + id.len() + 2;
                // Uma equação (`$$…$$`) vai até a linha que a fecha.
                let end = value
                    .strip_prefix("$$")
                    .and_then(|_| body.get(start + 2..)?.find("$$"))
                    .map_or(at + line.len(), |close| start + close + 4);
                found.push(Entry {
                    id,
                    value: body.get(start..end).unwrap_or_default(),
                    span: at..end,
                    from: at,
                });
            }
            continue;
        }
        if start.is_none() && line.is_empty() {
            continue;
        }
        let mut begin = *start.get_or_insert(at);
        let Some((head, id)) = line.rsplit_once('^') else {
            continue;
        };
        // O plugin fecha um item em 8 letras quaisquer, como o `^_dummy!_` dele; o
        // id de um elemento pode ser maior. Um `^2` no meio de um texto não é
        // nenhum dos dois.
        let known = ids.get(id);
        let closes = known.is_some() || id.len() == ID_LENGTH && !id.contains(char::is_whitespace);
        if !closes || !(head.is_empty() || head.ends_with(char::is_whitespace)) {
            continue;
        }
        let value_end = at + head.strip_suffix(char::is_whitespace).unwrap_or(head).len();
        // Um ` ^nota-123` no meio do texto parecia o fim de outro item.
        if let Some(text) = known {
            let loose = found.iter().enumerate().rev().take(MAX_LOOSE);
            let mut loose = loose.take_while(|(_, one)| !ids.contains_key(one.id));
            let whole = |from: usize| says(body.get(from..value_end).unwrap_or_default(), text);
            if let Some((ix, first)) = loose.find(|(_, one)| whole(one.span.start)) {
                begin = first.span.start;
                found.truncate(ix);
            }
        }
        let listed = body.get(begin..value_end).unwrap_or_default();
        let value = skip_old_link(listed);
        found.push(Entry {
            id,
            value,
            span: begin..at + line.len(),
            from: begin + listed.len() - value.len(),
        });
        start = None;
    }
    found
}

/// Os pares `id` e valor de uma seção, na ordem da nota.
pub(super) fn entries(text: &str, section: Section, ids: &Ids) -> Vec<(String, String)> {
    let Some(body) = section.find(text).and_then(|(_, body)| text.get(body)) else {
        return Vec::new();
    };
    parse(body, section, ids)
        .into_iter()
        .map(|entry| (entry.id.to_owned(), entry.value.replace("\r\n", "\n")))
        .collect()
}

/// Onde acaba o que vem antes do desenho: no `%%` que o esconde, se houver, ou
/// no título dele. Um `%%` no meio das seções é texto.
fn drawing_start(text: &str) -> Option<usize> {
    let heading = Block::find(text)?.heading;
    let last = lines(text.get(..heading)?)
        .filter(|(_, line)| !line.trim().is_empty())
        .last();
    Some(match last {
        Some((at, line)) if line.trim_end() == "%%" => at,
        _ => heading,
    })
}

/// Onde uma seção que falta é criada: antes da seguinte, ou do desenho.
fn anchor(text: &str, section: Section) -> Option<usize> {
    let later = Section::ALL.iter().skip_while(|one| **one != section);
    match later.skip(1).find_map(|one| one.find(text)) {
        Some((heading, _)) => Some(heading),
        None => drawing_start(text),
    }
}

/// Aplica a uma seção as mudanças: um valor novo, ou `None` para tirar o item.
pub(super) fn update(
    mut text: String,
    section: Section,
    changes: &[(String, Option<String>)],
    ids: &Ids,
) -> String {
    if changes.is_empty() {
        return text;
    }
    let newline = newline(&text);
    let written = |id: &str, value: &str| section.line(id, value).replace('\n', newline);
    let found = section.find(&text);
    let body = found
        .as_ref()
        .and_then(|(_, range)| text.get(range.clone()))
        .unwrap_or_default();
    let mut new = body.to_owned();
    // O que não se leria de volta fica só no JSON.
    let listed = changes
        .iter()
        .filter(|(id, _)| section == Section::Texts || is_id(id));
    let mut pending: Vec<_> = listed.collect();
    // Do fim para o começo; num id repetido vale o último, como no plugin.
    for entry in parse(body, section, ids).into_iter().rev() {
        let Some((id, value)) = changes.iter().find(|(id, _)| id == entry.id) else {
            continue;
        };
        match value {
            Some(value) if pending.iter().any(|(other, _)| other == id) => {
                new.replace_range(entry.from..entry.span.end, &written(id, value));
            }
            Some(_) => {}
            None => {
                let after = body.get(entry.span.end..).unwrap_or_default();
                let blank = after.len() - after.trim_start_matches(['\r', '\n']).len();
                new.replace_range(entry.span.start..entry.span.end + blank, "");
                continue;
            }
        }
        pending.retain(|(other, _)| other != id);
    }
    let added: String = pending
        .iter()
        .filter_map(|(id, value)| Some(written(id, value.as_deref()?)))
        .map(|line| line + &newline.repeat(2))
        .collect();
    // Uma lista que ficou sem itens sai com o título, se ele está como é escrito
    // aqui: o desfazer devolve os mesmos bytes. A dos textos o plugin sempre tem.
    let title = format!("## {}{newline}", section.title());
    let emptied = section != Section::Texts
        && added.is_empty()
        && new.is_empty()
        && !body.is_empty()
        && found.as_ref().is_some_and(|(heading, range)| {
            text.get(*heading..range.start) == Some(title.as_str())
        });
    if let Some((heading, range)) = found {
        if emptied {
            text.replace_range(heading..range.end, "");
            return text;
        }
        if !added.is_empty() && !new.is_empty() && !new.ends_with('\n') {
            new.push_str(newline);
        }
        new.push_str(&added);
        text.replace_range(range, &new);
    } else if let Some(at) = anchor(&text, section).filter(|_| !added.is_empty()) {
        text.insert_str(at, &format!("{title}{added}"));
    }
    text
}

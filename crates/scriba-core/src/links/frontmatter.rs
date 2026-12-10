//! Leitura de `tags` e `aliases` do frontmatter. Não é um parser de YAML: cobre
//! as formas que o Obsidian grava (lista em linha, lista em bloco e escalar).

#[derive(Default)]
pub(super) struct Properties {
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
}

/// Separa por vírgulas fora de aspas. Devolve também se achou o `]` que fecha.
fn split_list(text: &str, items: &mut Vec<String>, current: &mut String) -> bool {
    let mut quote = None;
    let mut previous = ' ';
    for c in text.chars() {
        match quote {
            Some(q) => {
                if c == q && !(q == '"' && previous == '\\') {
                    quote = None;
                }
                current.push(c);
            }
            None => match c {
                '"' | '\'' if current.trim().is_empty() => {
                    quote = Some(c);
                    current.push(c);
                }
                ',' => items.push(std::mem::take(current)),
                ']' => {
                    items.push(std::mem::take(current));
                    return true;
                }
                '#' if previous.is_whitespace() => break,
                _ => current.push(c),
            },
        }
        previous = c;
    }
    false
}

/// Valor de um escalar, sem aspas nem comentário. `None` para nulo ou vazio.
fn scalar(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let value = if let Some(rest) = raw.strip_prefix('"') {
        let mut value = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => value.extend(chars.next()),
                _ => value.push(c),
            }
        }
        value
    } else if let Some(rest) = raw.strip_prefix('\'') {
        match rest.rfind('\'') {
            Some(end) => rest[..end].replace("''", "'"),
            None => rest.to_owned(),
        }
    } else {
        let value = match raw.find(" #") {
            Some(comment) => &raw[..comment],
            None => raw,
        };
        let value = value.trim_end();
        if value.starts_with('#') || matches!(value, "~" | "null") {
            return None;
        }
        value.to_owned()
    };
    (!value.is_empty()).then_some(value)
}

/// `body` é o texto entre as duas linhas `---`.
pub(super) fn parse(body: &str) -> Properties {
    let mut properties = Properties::default();
    let mut lines = body.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let is_tags = match key.to_lowercase().as_str() {
            "tags" | "tag" => true,
            "aliases" | "alias" => false,
            _ => continue,
        };
        let value = value.trim();
        let mut raw = Vec::new();
        if let Some(list) = value.strip_prefix('[') {
            let mut current = String::new();
            let mut closed = split_list(list, &mut raw, &mut current);
            while !closed {
                let Some(next) = lines.next() else {
                    raw.push(std::mem::take(&mut current));
                    break;
                };
                closed = split_list(next.trim(), &mut raw, &mut current);
            }
        } else if value.is_empty() || value.starts_with('#') {
            while let Some(next) = lines.peek() {
                let item = next.trim_start();
                if item == "-" || item.starts_with("- ") {
                    raw.push(item[1..].to_owned());
                } else if !(item.is_empty() || item.starts_with('#')) {
                    break;
                }
                lines.next();
            }
        } else if value.starts_with(['"', '\'']) {
            raw.push(value.to_owned());
        } else if !value.starts_with(['|', '>']) {
            let value = value.split(" #").next().unwrap_or(value);
            raw.extend(value.split(',').map(str::to_owned));
        }

        for value in raw.iter().filter_map(|v| scalar(v)) {
            if is_tags {
                let tags = value.split([',', ' ']);
                properties.tags.extend(
                    tags.map(|t| t.trim_start_matches('#').trim_end_matches('/'))
                        .filter(|t| !t.is_empty())
                        .map(str::to_owned),
                );
            } else {
                properties.aliases.push(value);
            }
        }
    }
    properties
}

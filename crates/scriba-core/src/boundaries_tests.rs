//! As fronteiras que o compilador não garante sozinho. Lê os fontes e os
//! manifestos.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// De quem é cada caminho de `scriba-app/src`; vale o prefixo mais longo.
const OWNERS: &[(&str, &str)] = &[
    ("cli.rs", "app"),
    ("lib.rs", "app"),
    ("main.rs", "app"),
    ("mcp_host.rs", "agents"),
    ("views/", "app"),
    ("views/agents.rs", "agents"),
];

/// De quem é cada caminho de `plugins/notes/src`: sete plugins num crate só,
/// então o compilador não impede um de importar o outro.
const NOTES_OWNERS: &[(&str, &str)] = &[
    ("lib.rs", "app"),
    ("backlinks.rs", "backlinks"),
    ("backlinks/", "backlinks"),
    ("daily/", "daily"),
    ("export/", "export"),
    ("outgoing.rs", "outgoing"),
    ("outline.rs", "outline"),
    ("query_blocks.rs", "search"),
    ("search/", "search"),
    ("tags.rs", "tags"),
];

/// Pastas cujos módulos se citam como `crate::pasta::modulo`.
const AREAS: [&str; 3] = ["views", "workspace", "settings_page"];

type Owners = &'static [(&'static str, &'static str)];

fn owner(owners: Owners, path: &str) -> &'static str {
    owners
        .iter()
        .filter(|(prefix, _)| path.starts_with(prefix))
        .max_by_key(|(prefix, _)| prefix.len())
        .map_or("base", |(_, owner)| owner)
}

fn allowed(from: &str, to: &str) -> bool {
    // Uma feature não usa outra; `app` junta tudo.
    from == to || from == "app" || to == "base"
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// O texto sem comentários nem espaços, para `use a::{b, c}` ficar numa peça só.
/// Os testes do próprio arquivo ficam de fora.
fn squeezed(text: &str) -> String {
    let text: String = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default().trim())
        .collect();
    let end = text.find("#[cfg(test)]mod tests {").unwrap_or(text.len());
    text[..end].to_owned()
}

/// Os nomes logo depois de `at`: um só, ou cada um de `{a, b::c}`.
fn names(text: &str, at: usize) -> Vec<String> {
    let ident = |text: &str| -> String {
        let text = text.trim_start();
        text.chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    };
    let rest = &text[at..];
    let Some(inner) = rest.strip_prefix('{') else {
        return vec![ident(rest)];
    };
    let (mut depth, mut start, mut found) = (0, 0, Vec::new());
    for (ix, c) in inner.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => {
                found.push(ident(&inner[start..ix]));
                break;
            }
            '}' => depth -= 1,
            ',' if depth == 0 => {
                found.push(ident(&inner[start..ix]));
                start = ix + 1;
            }
            _ => {}
        }
    }
    found.retain(|name| !name.is_empty());
    found
}

/// Os caminhos de módulo (`views/edit`) que o arquivo cita.
fn cited(file: &str, text: &str, modules: &BTreeSet<String>) -> BTreeSet<String> {
    let mut module: Vec<&str> = file.trim_end_matches(".rs").split('/').collect();
    if module.last() == Some(&"mod") {
        module.pop();
    }
    let text = squeezed(text);
    let mut found = BTreeSet::new();
    let mut add = |base: &[&str], at: usize| {
        for name in names(&text, at) {
            let mut path = base.to_vec();
            path.push(&name);
            found.insert(path.join("/"));
        }
    };
    for area in AREAS {
        let key = format!("crate::{area}::");
        for (at, _) in text.match_indices(&key) {
            add(&[area], at + key.len());
        }
    }
    let mut at = 0;
    while let Some(next) = text[at..].find("super::") {
        let first = at + next;
        let mut end = first;
        let mut base = module.clone();
        while text[end..].starts_with("super::") {
            base.pop();
            end += "super::".len();
        }
        add(&base, end);
        at = end;
    }
    // `filho::item`, e `irmao::item` depois de um `use super::irmao`.
    let known = |path: &str| {
        modules.contains(&format!("{path}.rs")) || modules.contains(&format!("{path}/mod.rs"))
    };
    let parent = &module[..module.len().saturating_sub(1)];
    for (at, _) in text.match_indices("::") {
        let head = &text[..at];
        let name = &head[head
            .rfind(|c: char| !c.is_alphanumeric() && c != '_')
            .map_or(0, |ix| ix + 1)..];
        if name.is_empty() || head[..head.len() - name.len()].ends_with("::") {
            continue;
        }
        for base in [&module[..], parent] {
            let mut base = base.to_vec();
            base.push(name);
            if base.len() > 1 && known(&base.join("/")) {
                add(&base, at + 2);
            }
        }
    }
    // Módulo na raiz: `crate::mcp_host`, `crate::search`.
    for (at, key) in text.match_indices("crate::") {
        let at = at + key.len();
        let is_module = |name: &String| !AREAS.contains(&name.as_str()) && known(name);
        found.extend(names(&text, at).into_iter().filter(is_module));
    }
    found
}

fn violations(root: &Path, owners: Owners) -> BTreeSet<String> {
    let mut files = Vec::new();
    sources(root, &mut files);
    let modules: BTreeSet<String> = files
        .iter()
        .filter_map(|file| file.strip_prefix(root).ok())
        .map(|file| file.to_string_lossy().replace('\\', "/"))
        .collect();
    let mut found = BTreeSet::new();
    for file in &modules {
        if file.ends_with("tests.rs") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(file)) else {
            continue;
        };
        let from = owner(owners, file);
        for path in cited(file, &text, &modules) {
            let (leaf, folder) = (format!("{path}.rs"), format!("{path}/mod.rs"));
            // Um nome que não é módulo é um item do módulo de cima.
            let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
            let above = [format!("{parent}.rs"), format!("{parent}/mod.rs")];
            let target = [leaf, folder]
                .into_iter()
                .chain(above)
                .find(|path| modules.contains(path));
            let Some(target) = target else {
                continue;
            };
            let to = owner(owners, &target);
            if !allowed(from, to) {
                found.insert(format!("{file} [{from}] -> {path} [{to}]"));
            }
        }
    }
    found
}

#[test]
fn base_does_not_know_the_features() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scriba-app/src");
    assert!(root.join("views/mod.rs").is_file(), "{root:?}");
    let found = violations(&root, OWNERS);
    assert!(found.is_empty(), "dependência proibida:\n{found:#?}");
}

#[test]
fn the_note_plugins_do_not_know_each_other() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/notes/src");
    assert!(root.join("lib.rs").is_file(), "{root:?}");
    let found = violations(&root, NOTES_OWNERS);
    assert!(found.is_empty(), "dependência proibida:\n{found:#?}");
}

/// GP1: o shell não depende de nenhuma feature nem do aplicativo.
#[test]
fn the_shell_depends_on_no_feature() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scriba-shell/Cargo.toml");
    let manifest = std::fs::read_to_string(manifest).unwrap();
    for name in [
        "scriba-features",
        "scriba-mcp",
        "scriba-app",
        "scriba-plugin-",
    ] {
        assert!(!manifest.contains(name), "o scriba-shell depende de {name}");
    }
}

/// Os fontes de `dir`, menos os de teste, já sem comentários.
fn texts(dir: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    sources(dir, &mut files);
    files
        .into_iter()
        .map(|file| file.to_string_lossy().replace('\\', "/"))
        .filter(|file| !file.ends_with("tests.rs"))
        .filter_map(|file| {
            let text = squeezed(&std::fs::read_to_string(&file).ok()?);
            Some((file, text))
        })
        .collect()
}

/// Os ids de comando que um fonte registra: o primeiro argumento de
/// `Command::new` e dos atalhos `command(…)`, o campo `id` e as tabelas
/// `(id, |…| …)`.
fn command_ids(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices('"').filter_map(|(at, _)| {
        let (head, rest) = (&text[..at], &text[at + 1..]);
        let (id, after) = rest.split_once('"')?;
        // `command(` sozinho: `run_command(` só usa um comando que existe.
        let shorthand = head
            .strip_suffix("command(")
            .is_some_and(|before| !before.ends_with('_'));
        let registers = head.ends_with("Command::new(")
            || shorthand
            || head.ends_with("id: ")
            || head.ends_with('(') && after.starts_with(", |");
        let (area, name) = id.split_once('.')?;
        let word = |part: &str| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        (registers && word(area) && word(name)).then_some(id)
    })
}

/// A base não cita pelo nome o que só existe com um plugin: o que o comando
/// pede da interface vai no registro dele.
#[test]
fn the_shell_names_no_plugin_command() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut plugins = texts(&crates.join("scriba-app/src"));
    let folders = std::fs::read_dir(crates.join("plugins")).unwrap();
    for folder in folders.flatten() {
        plugins.extend(texts(&folder.path().join("src")));
    }
    let ids: BTreeSet<&str> = plugins
        .iter()
        .flat_map(|(_, text)| command_ids(text))
        .collect();
    // Um de cada jeito de registrar, para a leitura não passar por estar vazia.
    for known in ["note.daily", "base.focus_table", "alarm.dismiss"] {
        assert!(ids.contains(known), "{known} não foi lido: {ids:?}");
    }
    let found: Vec<String> = texts(&crates.join("scriba-shell/src"))
        .iter()
        .flat_map(|(file, text)| {
            ids.iter()
                .filter(|id| text.contains(&format!("\"{id}\"")))
                .map(move |id| format!("{file}: {id}"))
        })
        .collect();
    assert!(found.is_empty(), "comando de plugin no shell:\n{found:#?}");
}

/// O ELK do `merman` traz código EPL-2.0: nenhum recurso pode ligá-lo.
#[test]
fn no_epl_layout_is_compiled_in() {
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let lock = std::fs::read_to_string(lock).unwrap();
    assert!(
        lock.contains("name = \"merman\""),
        "o Cargo.lock não foi lido"
    );
    assert!(!lock.contains("merman-elk-layered"));
}

/// R4: a cena, a edição, a pintura, a exportação e a câmera do quadro são
/// lógica, testada sem janela.
#[test]
fn the_drawing_logic_has_no_window() {
    let draw = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/draw/src");
    let mut logic = texts(&draw.join("scene"));
    logic.extend(texts(&draw.join("edit")));
    logic.extend(texts(&draw.join("paint")));
    let files = texts(&draw).into_iter();
    logic.extend(files.filter(|(file, _)| file.ends_with("src/export.rs")));
    let camera = texts(&draw.join("board"))
        .into_iter()
        .filter(|(file, _)| file.ends_with("camera.rs"));
    logic.extend(camera);
    assert!(logic.len() > 10, "{draw:?} não foi lido");
    for (file, text) in logic {
        assert!(!text.contains("gpui"), "{file} usa o GPUI");
    }
}

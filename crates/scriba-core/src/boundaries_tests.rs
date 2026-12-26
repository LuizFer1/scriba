//! A base não conhece as features, e as features não se importam em círculo.
//! Lê os fontes; na 0.2.3 e na 0.2.4 os crates passam a garantir o mesmo.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// De quem é cada caminho de `scriba-app/src`; vale o prefixo mais longo.
const OWNERS: &[(&str, &str)] = &[
    ("", "base"),
    ("cli.rs", "app"),
    ("lib.rs", "app"),
    ("main.rs", "app"),
    ("mcp_host.rs", "agents"),
    ("views/", "app"),
    ("views/agents.rs", "agents"),
    ("views/alarm_notice.rs", "timers"),
    ("views/alarms.rs", "timers"),
    ("views/base/", "bases"),
    ("views/calendar/", "calendar"),
    ("views/calendar_model.rs", "calendar"),
    ("views/daily/", "daily"),
    ("views/edit.rs", "tasks"),
    ("views/event_dialog/", "calendar"),
    ("views/event_facts.rs", "calendar"),
    ("views/export/", "export"),
    ("views/graph/", "graph"),
    ("views/graph_model/", "graph"),
    ("views/graph_raster.rs", "graph"),
    ("views/report_sessions.rs", "tracking"),
    ("views/report_view.rs", "tracking"),
    ("views/report_view/", "tracking"),
    ("views/task_blocks.rs", "tasks"),
    ("views/task_facts.rs", "tasks"),
    ("views/task_panel/", "tasks"),
    ("views/task_request.rs", "tasks"),
    ("views/timers.rs", "timers"),
    ("views/timers_panel/", "timers"),
    ("views/tracking.rs", "tracking"),
    ("views/tracking_indicator.rs", "tracking"),
    ("views/tracking_task_action.rs", "tracking"),
    ("views/unfinished.rs", "tracking"),
];

/// De quem é cada caminho de `plugins/notes/src`: cinco plugins num crate só,
/// então o compilador não impede um de importar o outro.
const NOTES_OWNERS: &[(&str, &str)] = &[
    ("lib.rs", "app"),
    ("backlinks.rs", "backlinks"),
    ("backlinks/", "backlinks"),
    ("outgoing.rs", "outgoing"),
    ("outline.rs", "outline"),
    ("query_blocks.rs", "search"),
    ("search/", "search"),
    ("tags.rs", "tags"),
];

/// Quais outras features cada uma pode usar. `app` junta tudo.
const USES: &[(&str, &[&str])] = &[
    ("tasks", &["daily"]),
    ("tracking", &["tasks"]),
    ("graph", &["tasks"]),
    ("calendar", &["tasks", "tracking"]),
    ("timers", &["tasks", "tracking", "calendar"]),
];

/// Vistas do `scriba-shell` que `views` reexporta: são base.
const SHELL_VIEWS: &[&str] = &[
    "views/header",
    "views/host",
    "views/indicators",
    "views/runtime",
    "views/tray",
    "views/vault_scan",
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
    from == to
        || from == "app"
        || to == "base"
        || USES
            .iter()
            .any(|(feature, uses)| *feature == from && uses.contains(&to))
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
            if SHELL_VIEWS.contains(&path.as_str()) {
                continue;
            }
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
        let text = squeezed(&text);
        // Outro crate não pode acrescentar métodos ao `Workspace`.
        if !["base", "app"].contains(&from) && text.contains("impl Workspace {") {
            found.insert(format!("{file} [{from}] -> impl Workspace"));
        }
        // Com o trait em outro crate, `impl Trait for Entity<X>` não compila:
        // a feature embrulha a entidade num tipo dela.
        if !["base", "app"].contains(&from) && text.contains(" for Entity<") {
            found.insert(format!("{file} [{from}] -> impl for Entity"));
        }
        // A lógica das features é o crate `scriba-features`, que a base não usa.
        if from == "base" && text.contains("scriba_features::") {
            found.insert(format!("{file} [base] -> scriba_features"));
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

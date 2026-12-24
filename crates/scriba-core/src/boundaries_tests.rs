//! A base não conhece as features, e as features não se importam em círculo.
//! Lê os fontes; na 0.2.3 e na 0.2.4 os crates passam a garantir o mesmo.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// De quem é cada caminho de `scriba-app/src`; vale o prefixo mais longo.
const OWNERS: &[(&str, &str)] = &[
    ("", "base"),
    ("app.rs", "app"),
    ("cli.rs", "app"),
    ("lib.rs", "app"),
    ("main.rs", "app"),
    ("mcp_host.rs", "agents"),
    ("settings_page/agents.rs", "agents"),
    ("settings_page/vault.rs", "daily"),
    ("workspace/base_blocks.rs", "bases"),
    ("workspace/daily.rs", "daily"),
    ("workspace/export.rs", "export"),
    ("workspace/export_dialog.rs", "export"),
    ("workspace/query_blocks.rs", "search"),
    ("workspace/query_blocks/", "search"),
    ("workspace/query_blocks/tasks.rs", "tasks"),
    ("workspace/views/backlinks.rs", "backlinks"),
    ("workspace/views/outgoing.rs", "outgoing"),
    ("workspace/views/outline.rs", "outline"),
    ("workspace/views/search/", "search"),
    ("workspace/views/tags.rs", "tags"),
    ("views/", "app"),
    ("views/alarm_notice.rs", "timers"),
    ("views/alarms.rs", "timers"),
    ("views/base/", "bases"),
    ("views/calendar/", "calendar"),
    ("views/calendar_model.rs", "calendar"),
    ("views/edit.rs", "tasks"),
    ("views/event_dialog/", "calendar"),
    ("views/graph/", "graph"),
    ("views/graph_model/", "graph"),
    ("views/graph_raster.rs", "graph"),
    ("views/header.rs", "base"),
    ("views/host.rs", "base"),
    ("views/indicators.rs", "base"),
    ("views/report_sessions.rs", "tracking"),
    ("views/report_view.rs", "tracking"),
    ("views/report_view/", "tracking"),
    ("views/system.rs", "base"),
    ("views/task_panel/", "tasks"),
    ("views/timers.rs", "timers"),
    ("views/timers_panel/", "timers"),
    ("views/tracking.rs", "tracking"),
    ("views/tray.rs", "base"),
    ("views/unfinished.rs", "tracking"),
    ("views/vault_scan.rs", "base"),
];

/// Quais outras features cada uma pode usar. `app` junta tudo.
const USES: &[(&str, &[&str])] = &[
    ("tasks", &["daily"]),
    ("tracking", &["tasks"]),
    ("graph", &["tasks"]),
    ("calendar", &["tasks", "tracking"]),
    ("timers", &["tasks", "tracking", "calendar"]),
];

/// Módulos com a lógica das features, que a base não pode importar.
const LOGIC: &[&str] = &["tasks", "time", "graph", "bases", "export"];

fn owner(path: &str) -> &'static str {
    OWNERS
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
    for area in ["views", "workspace", "settings_page"] {
        let key = format!("crate::{area}::");
        for (at, _) in text.match_indices(&key) {
            add(&[area], at + key.len());
        }
        let key = format!("crate::{area}::views::");
        for (at, _) in text.match_indices(&key) {
            add(&[area, "views"], at + key.len());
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
    found
}

fn violations(root: &Path) -> BTreeSet<String> {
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
        let from = owner(file);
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
            if !allowed(from, owner(&target)) {
                found.insert(format!("{file} [{from}] -> {path} [{}]", owner(&target)));
            }
        }
        let text = squeezed(&text);
        // Outro crate não pode acrescentar métodos ao `Workspace`.
        if !["base", "app"].contains(&from) && text.contains("impl Workspace {") {
            found.insert(format!("{file} [{from}] -> impl Workspace"));
        }
        if from == "base" {
            for (at, key) in text.match_indices("scriba_core::") {
                for name in names(&text, at + key.len()) {
                    if LOGIC.contains(&name.as_str()) {
                        found.insert(format!("{file} [base] -> scriba_core::{name}"));
                    }
                }
            }
            if text.contains("scriba_features::") {
                found.insert(format!("{file} [base] -> scriba_features"));
            }
        }
    }
    found
}

/// O que ainda falta cortar. A lista só diminui: cada corte apaga as suas linhas.
#[test]
fn base_does_not_know_the_features() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scriba-app/src");
    assert!(root.join("workspace/mod.rs").is_file(), "{root:?}");
    let found = violations(&root);
    let pending: BTreeSet<String> = include_str!("boundaries_pending.txt")
        .lines()
        .map(str::to_owned)
        .collect();
    let new: Vec<_> = found.difference(&pending).collect();
    let solved: Vec<_> = pending.difference(&found).collect();
    assert!(new.is_empty(), "dependência nova:\n{new:#?}");
    assert!(
        solved.is_empty(),
        "apague da lista, já cortadas:\n{solved:#?}"
    );
}

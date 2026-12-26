//! Quais itens a ribbon e a barra de estado mostram, e em que ordem (C2).

use gpui_kit::App;

use crate::app;
use crate::workspace::{rail_items, status_items};

/// Sem lista, todos na ordem do registro (uma vista nova entra no fim); com
/// lista, só os ids dela que existem, na ordem dela. Id desconhecido é ignorado.
pub fn arrange(configured: Option<&[String]>, available: &[&'static str]) -> Vec<&'static str> {
    let Some(configured) = configured else {
        return available.to_vec();
    };
    let mut shown: Vec<&'static str> = Vec::new();
    for id in configured {
        if let Some(found) = available.iter().find(|known| **known == id.as_str())
            && !shown.contains(found)
        {
            shown.push(found);
        }
    }
    shown
}

/// Mostra ou oculta `id`: sai da lista, ou entra no fim dela.
pub fn toggle(shown: &[&str], id: &str) -> Vec<String> {
    let mut list: Vec<String> = shown.iter().map(|id| (*id).to_owned()).collect();
    match list.iter().position(|known| known == id) {
        Some(index) => {
            list.remove(index);
        }
        None => list.push(id.to_owned()),
    }
    list
}

fn shift(shown: &[&str], id: &str, up: bool) -> Vec<String> {
    let mut list: Vec<String> = shown.iter().map(|id| (*id).to_owned()).collect();
    if let Some(index) = list.iter().position(|known| known == id) {
        let target = if up {
            index.checked_sub(1)
        } else {
            index.checked_add(1)
        };
        if let Some(target) = target.filter(|target| *target < list.len()) {
            list.swap(index, target);
        }
    }
    list
}

/// Sobe `id` uma posição; no topo (ou oculto) a lista não muda.
pub fn move_up(shown: &[&str], id: &str) -> Vec<String> {
    shift(shown, id, true)
}

/// Desce `id` uma posição; no fim (ou oculto) a lista não muda.
pub fn move_down(shown: &[&str], id: &str) -> Vec<String> {
    shift(shown, id, false)
}

/// Qual das duas listas: a ribbon ou a barra de estado.
#[derive(Clone, Copy)]
pub enum Bar {
    Ribbon,
    Status,
}

/// Um item que pode aparecer na barra.
#[derive(Clone, Copy)]
pub struct BarItem {
    pub id: &'static str,
    pub title_key: &'static str,
    /// O plugin dele está ligado.
    pub on: bool,
}

/// Itens da barra de estado que só aparecem quando a lista os pede.
const STATUS_OFF_BY_DEFAULT: [&str; 1] = ["reading_time"];

impl Bar {
    /// Como [`arrange`]; sem lista, a barra de estado deixa de fora os itens
    /// desligados por padrão.
    pub fn arrange(
        self,
        configured: Option<&[String]>,
        available: &[&'static str],
    ) -> Vec<&'static str> {
        let mut shown = arrange(configured, available);
        if configured.is_none() && matches!(self, Self::Status) {
            shown.retain(|id| !STATUS_OFF_BY_DEFAULT.contains(id));
        }
        shown
    }

    /// Todos os registrados, também os de plugins desligados.
    fn registered(self, cx: &App) -> Vec<BarItem> {
        match self {
            Self::Ribbon => rail_items(cx),
            Self::Status => status_items(cx),
        }
    }

    /// Os de plugins ligados: os que os menus e a página listam.
    pub fn items(self, cx: &App) -> Vec<BarItem> {
        let mut items = self.registered(cx);
        items.retain(|item| item.on);
        items
    }

    fn configured(self, cx: &App) -> Option<&[String]> {
        let settings = app::settings(cx);
        match self {
            Self::Ribbon => settings.ribbon.as_deref(),
            Self::Status => settings.status_bar.as_deref(),
        }
    }

    /// Os itens mostrados agora, na ordem.
    pub fn shown(self, cx: &App) -> Vec<&'static str> {
        let ids: Vec<&'static str> = self.items(cx).iter().map(|item| item.id).collect();
        self.arrange(self.configured(cx), &ids)
    }

    /// Aplica `edit` à lista mostrada e grava a lista inteira, sem perder o
    /// lugar dos itens de plugins desligados.
    pub fn change(self, cx: &mut App, id: &str, edit: fn(&[&str], &str) -> Vec<String>) {
        let saved = self.configured(cx).map_or_else(
            || {
                let all: Vec<&'static str> =
                    self.registered(cx).iter().map(|item| item.id).collect();
                let all = self.arrange(None, &all);
                all.into_iter().map(str::to_owned).collect()
            },
            <[String]>::to_vec,
        );
        let shown = self.shown(cx);
        let list = Some(keep_absent(&saved, &shown, edit(&shown, id)));
        app::update_settings(cx, |settings| match self {
            Self::Ribbon => settings.ribbon = list,
            Self::Status => settings.status_bar = list,
        });
    }
}

/// `edited` no lugar do que estava à vista em `saved`; o resto (o item de um
/// plugin desligado) fica onde estava.
fn keep_absent(saved: &[String], shown: &[&str], edited: Vec<String>) -> Vec<String> {
    let gone = |id: &String| shown.contains(&id.as_str()) && !edited.contains(id);
    let kept: Vec<&String> = saved.iter().filter(|id| !gone(id)).collect();
    let mut next = edited.iter().cloned();
    let mut list = Vec::new();
    for id in kept {
        if shown.contains(&id.as_str()) {
            list.extend(next.next());
        } else {
            list.push(id.clone());
        }
    }
    list.extend(next);
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    const ALL: [&str; 3] = ["files", "tasks", "calendar"];

    fn list(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn none_keeps_the_registry_order() {
        assert_eq!(arrange(None, &ALL), ALL);
    }

    #[test]
    fn the_list_reorders() {
        let order = list(&["calendar", "files"]);
        assert_eq!(arrange(Some(&order), &ALL), ["calendar", "files"]);
    }

    #[test]
    fn unknown_ids_are_ignored() {
        let order = list(&["nope", "tasks"]);
        assert_eq!(arrange(Some(&order), &ALL), ["tasks"]);
    }

    #[test]
    fn an_empty_list_hides_everything() {
        assert!(arrange(Some(&[]), &ALL).is_empty());
    }

    #[test]
    fn toggle_hides_and_appends() {
        assert_eq!(toggle(&ALL, "tasks"), ["files", "calendar"]);
        assert_eq!(toggle(&["files"], "tasks"), ["files", "tasks"]);
    }

    #[test]
    fn moving_stops_at_the_edges() {
        assert_eq!(move_up(&ALL, "tasks"), ["tasks", "files", "calendar"]);
        assert_eq!(move_up(&ALL, "files"), ALL);
        assert_eq!(move_down(&ALL, "tasks"), ["files", "calendar", "tasks"]);
        assert_eq!(move_down(&ALL, "calendar"), ALL);
        assert_eq!(move_down(&ALL, "nope"), ALL);
    }

    #[test]
    fn an_edit_keeps_the_place_of_what_is_out_of_sight() {
        let saved = list(&["a", "X", "b", "c"]);
        let shown = ["a", "b", "c"];
        let after = |edited: &[&str]| keep_absent(&saved, &shown, list(edited));
        assert_eq!(after(&["b", "a", "c"]), ["b", "X", "a", "c"]);
        assert_eq!(after(&["b", "c"]), ["X", "b", "c"]);
        assert_eq!(after(&["a", "b"]), ["a", "X", "b"]);
        assert_eq!(after(&["a", "b", "c", "d"]), ["a", "X", "b", "c", "d"]);
    }

    #[test]
    fn round_trips_through_json() {
        let json = r#"{"ribbon":["files","tasks"],"status_bar":[]}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.ribbon, Some(list(&["files", "tasks"])));
        assert_eq!(settings.status_bar, Some(Vec::new()));
        let back: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(back.ribbon, settings.ribbon);
        assert_eq!(back.status_bar, settings.status_bar);
        assert_eq!(Settings::default().ribbon, None);
    }
}

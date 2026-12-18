//! Quais itens a ribbon e a barra de estado mostram, e em que ordem (C2).

use gpui_kit::App;

use crate::app;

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

    /// Os itens mostrados agora, na ordem.
    pub fn shown(self, cx: &App, available: &[&'static str]) -> Vec<&'static str> {
        let settings = app::settings(cx);
        let configured = match self {
            Self::Ribbon => &settings.ribbon,
            Self::Status => &settings.status_bar,
        };
        self.arrange(configured.as_deref(), available)
    }

    /// Aplica `edit` à lista mostrada e grava a lista inteira.
    pub fn change(
        self,
        cx: &mut App,
        available: &[&'static str],
        id: &str,
        edit: fn(&[&str], &str) -> Vec<String>,
    ) {
        let list = Some(edit(&self.shown(cx, available), id));
        app::update_settings(cx, |settings| match self {
            Self::Ribbon => settings.ribbon = list,
            Self::Status => settings.status_bar = list,
        });
    }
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

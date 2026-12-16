//! Quais itens a ribbon e a barra de estado mostram, e em que ordem (C2).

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

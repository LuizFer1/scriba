//! O `theme.json` do usuário: leitura, validação e mescla com as cores padrão.
//!
//! Formato: `{ "light": { … }, "dark": { … } }`, valores `#rrggbb`. O aplicativo
//! nunca regrava o arquivo. Valor inválido usa o padrão e gera um aviso; token
//! desconhecido é ignorado; arquivo ausente ou vazio usa o padrão; malformado usa
//! o padrão com um aviso.
//!
//! Tokens (snake_case): `background`, `foreground`, `muted` (blocos de código e
//! áreas discretas), `border`, `accent` (primary, anel de foco, link e texto
//! legível sobre ele; `link` o sobrepõe), `heading`, `highlight`, `selection`, `sidebar`,
//! `status_bar`, `selected` (item ativo de listas e abas),
//! `secondary_foreground` (texto de botões secundários) e os 13 `callout_*`
//! (`callout_note` … `callout_quote`).
//! `code_background` ficou de fora: blocos de código usam `muted`; o código
//! em linha usa a cor de hover do Kit, que não é um token.
//! Todo padrão é `#rrggbb` opaco, então o exemplo relido dá os padrões.

use std::collections::HashMap;
use std::path::Path;

use gpui_kit::Global;
use scriba_core::preview::CalloutKind;
use serde_json::{Map, Value, json};

use super::{Colors, parse_hex};
use crate::i18n::tf;

/// Nome do arquivo na pasta de configuração.
pub const FILE_NAME: &str = "theme.json";

/// Os valores `#rrggbb` válidos de um modo, por nome de token.
pub type Tokens = HashMap<String, String>;

/// O conteúdo lido do arquivo; sem arquivo, tudo vazio.
#[derive(Default)]
pub struct TokenFile {
    pub light: Tokens,
    pub dark: Tokens,
    pub warnings: Vec<String>,
    /// O arquivo não pôde ser lido; quem recarrega mantém os tokens anteriores.
    pub broken: bool,
}

impl Global for TokenFile {}

impl TokenFile {
    pub fn mode(&self, dark: bool) -> &Tokens {
        if dark { &self.dark } else { &self.light }
    }
}

/// Lê `<dir>/theme.json`; qualquer problema vira aviso e o padrão.
pub fn load(dir: &Path) -> TokenFile {
    match std::fs::read_to_string(dir.join(FILE_NAME)) {
        Ok(text) => parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => TokenFile::default(),
        Err(error) => warned(format!("{FILE_NAME}: {error}")),
    }
}

fn warned(warning: String) -> TokenFile {
    TokenFile {
        warnings: vec![warning],
        broken: true,
        ..TokenFile::default()
    }
}

/// Interpreta o texto do arquivo.
pub fn parse(text: &str) -> TokenFile {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return TokenFile::default();
    }
    let root = match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(root)) => root,
        Ok(_) => {
            return warned(
                tf("settings.theme_file.not_object", &[("file", FILE_NAME)]).to_string(),
            );
        }
        Err(error) => return warned(format!("{FILE_NAME}: {error}")),
    };
    let mut file = TokenFile::default();
    file.light = read_mode("light", root.get("light"), &mut file.warnings);
    file.dark = read_mode("dark", root.get("dark"), &mut file.warnings);
    file
}

fn read_mode(mode: &str, value: Option<&Value>, warnings: &mut Vec<String>) -> Tokens {
    let mut tokens = Tokens::new();
    let known = Colors::defaults(false).token_values();
    match value {
        None => {}
        Some(Value::Object(entries)) => {
            for (name, value) in entries {
                if !known.iter().any(|(known, _)| known == name) {
                    continue;
                }
                match value.as_str().filter(|hex| parse_hex(hex).is_some()) {
                    Some(hex) => {
                        tokens.insert(name.clone(), hex.to_ascii_lowercase());
                    }
                    None => warnings.push(
                        tf(
                            "settings.theme_file.not_hex",
                            &[("file", FILE_NAME), ("token", &format!("{mode}.{name}"))],
                        )
                        .to_string(),
                    ),
                }
            }
        }
        Some(_) => warnings.push(
            tf(
                "settings.theme_file.mode_not_object",
                &[("file", FILE_NAME), ("mode", mode)],
            )
            .to_string(),
        ),
    }
    tokens
}

/// Um arquivo de exemplo com todos os tokens nos valores padrão.
pub fn example_json() -> String {
    let mode = |dark| -> Map<String, Value> {
        Colors::defaults(dark)
            .token_values()
            .into_iter()
            .map(|(name, hex)| (name, json!(hex)))
            .collect()
    };
    let example = json!({ "light": mode(false), "dark": mode(true) });
    serde_json::to_string_pretty(&example).unwrap_or_default()
}

impl Colors {
    /// Cada token com o valor `#rrggbb` atual.
    pub(super) fn token_values(&self) -> Vec<(String, String)> {
        let fixed = [
            ("background", &self.background),
            ("foreground", &self.foreground),
            ("muted", &self.muted),
            ("border", &self.border),
            ("accent", &self.primary),
            ("link", &self.link),
            ("heading", &self.heading),
            ("highlight", &self.highlight),
            ("selection", &self.selection),
            ("sidebar", &self.sidebar),
            ("status_bar", &self.status_bar),
            ("selected", &self.selected),
            ("secondary_foreground", &self.secondary_foreground),
        ];
        let callouts = CalloutKind::ALL
            .into_iter()
            .zip(&self.callouts)
            .map(|(kind, hex)| (format!("callout_{}", kind.name()), hex.clone()));
        fixed
            .into_iter()
            .map(|(name, hex)| (name.to_owned(), hex.clone()))
            .chain(callouts)
            .collect()
    }

    /// Os padrões do modo, o destaque das configurações e depois o arquivo.
    pub(super) fn resolved(dark: bool, file: &Tokens, accent: Option<&str>) -> Self {
        let mut colors = Self::defaults(dark);
        let chosen = file
            .get("accent")
            .map(String::as_str)
            .or_else(|| accent.filter(|value| parse_hex(value).is_some()));
        if let Some(chosen) = chosen.filter(|value| *value != colors.primary) {
            for color in [&mut colors.primary, &mut colors.ring, &mut colors.link] {
                *color = chosen.to_owned();
            }
        }
        let pick = |name: &str, fallback: &str| {
            file.get(name)
                .map_or_else(|| fallback.to_owned(), Clone::clone)
        };
        colors.background = pick("background", &colors.background);
        colors.foreground = pick("foreground", &colors.foreground);
        colors.muted = pick("muted", &colors.muted);
        colors.border = pick("border", &colors.border);
        colors.highlight = pick("highlight", &colors.highlight);
        colors.sidebar = pick("sidebar", &colors.sidebar);
        colors.heading = pick("heading", &colors.foreground);
        colors.link = pick("link", &colors.link);
        colors.selected = pick("selected", &colors.selected);
        colors.secondary_foreground = pick("secondary_foreground", &colors.secondary_foreground);
        colors.selection = pick("selection", &colors.primary);
        colors.status_bar = pick("status_bar", &colors.sidebar);
        for (kind, color) in CalloutKind::ALL.into_iter().zip(&mut colors.callouts) {
            *color = pick(&format!("callout_{}", kind.name()), color);
        }
        colors
    }
}

/// Grava o exemplo em `<dir>/theme.json` só se o arquivo não existir; devolve
/// `false` quando já existia. Escreve num temporário e o liga ao destino, o que
/// falha se o destino existir, então nunca sobrescreve.
pub fn write_example(dir: &Path) -> std::io::Result<bool> {
    let path = dir.join(FILE_NAME);
    let temp = dir.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&temp, example_json())?;
    let linked = std::fs::hard_link(&temp, &path);
    let _ = std::fs::remove_file(&temp);
    match linked {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(_) => create_new(&path),
    }
}

/// Alternativa para sistemas de arquivos sem hard link: `create_new` também
/// não sobrescreve.
fn create_new(path: &Path) -> std::io::Result<bool> {
    use std::io::Write;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file.write_all(example_json().as_bytes()).map(|()| true),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_is_written_once_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        assert!(write_example(dir.path()).unwrap());
        assert!(
            parse(&std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap())
                .warnings
                .is_empty()
        );
        std::fs::write(dir.path().join(FILE_NAME), "{}").unwrap();
        assert!(!write_example(dir.path()).unwrap());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap(),
            "{}"
        );
        assert!(!dir.path().join("theme.json.tmp").exists());
    }

    #[test]
    fn a_complete_file_is_read_for_both_modes() {
        let file = parse(&example_json());
        assert!(file.warnings.is_empty(), "{:?}", file.warnings);
        assert_eq!(file.light.len(), 26);
        assert_eq!(file.dark.len(), 26);
    }

    #[test]
    fn a_partial_file_only_sets_what_it_names() {
        let file = parse(r##"{ "light": { "accent": "#1B4ED8" } }"##);
        assert_eq!(
            file.light.get("accent").map(String::as_str),
            Some("#1b4ed8")
        );
        assert_eq!(file.light.len(), 1);
        assert!(file.dark.is_empty() && file.warnings.is_empty());
    }

    #[test]
    fn missing_and_empty_files_use_the_defaults_silently() {
        let dir = missing_dir("missing");
        assert!(load(&dir).light.is_empty() && load(&dir).warnings.is_empty());
        let empty = parse("  \n");
        assert!(empty.light.is_empty() && empty.warnings.is_empty());
    }

    #[test]
    fn a_malformed_file_gives_one_warning_and_the_defaults() {
        for text in ["{ nope", "[1]", "42"] {
            let file = parse(text);
            assert_eq!(file.warnings.len(), 1, "{text}");
            assert!(file.light.is_empty() && file.dark.is_empty());
        }
    }

    #[test]
    fn an_invalid_value_warns_once_and_keeps_the_others() {
        let file = parse(r##"{ "dark": { "accent": "azul", "link": "#112233" } }"##);
        assert_eq!(file.warnings.len(), 1);
        assert!(file.warnings[0].contains("dark.accent"));
        assert!(!file.broken);
        assert_eq!(file.dark.len(), 1);
    }

    #[test]
    fn unknown_tokens_are_ignored() {
        let file = parse(
            r##"{ "light": { "cor_nova": "#112233", "code_background": "#000000" }, "x": 1 }"##,
        );
        assert!(file.light.is_empty() && file.warnings.is_empty());
    }

    #[test]
    fn a_file_value_is_used_as_written() {
        let file = parse(r##"{ "dark": { "border": "#ff0000" } }"##);
        assert_eq!(
            Colors::resolved(true, file.mode(true), None).border,
            "#ff0000"
        );
    }

    #[test]
    fn a_byte_order_mark_is_ignored() {
        let file = parse("\u{feff}{ \"light\": { \"accent\": \"#112233\" } }");
        assert!(file.warnings.is_empty() && file.light.len() == 1);
    }

    #[test]
    fn load_reads_the_example_from_a_directory() {
        let dir = missing_dir("load");
        std::fs::create_dir_all(&dir).unwrap();
        let text = r##"{ "light": { "accent": "#1b4ed8", "highlight": "#fff1a1" } }"##;
        std::fs::write(dir.join(FILE_NAME), text).unwrap();
        let file = load(&dir);
        std::fs::remove_dir_all(&dir).ok();
        assert!(file.warnings.is_empty() && file.dark.is_empty());
        assert_eq!(file.light.len(), 2);
    }

    #[test]
    fn the_accent_precedence_is_file_then_setting_then_default() {
        let file: Tokens = [("accent".to_owned(), "#112233".to_owned())].into();
        let none = Tokens::new();
        assert_eq!(
            Colors::resolved(false, &file, Some("#16a34a")).primary,
            "#112233"
        );
        assert_eq!(
            Colors::resolved(false, &none, Some("#16a34a")).primary,
            "#16a34a"
        );
        assert_eq!(Colors::resolved(false, &none, None).primary, "#c2410c");
        assert_eq!(
            Colors::resolved(false, &none, Some("lixo")).primary,
            "#c2410c"
        );
    }

    #[test]
    fn the_text_over_the_file_accent_stays_readable() {
        use crate::theme::readable_foreground;
        let light: Tokens = [("accent".to_owned(), "#fde047".to_owned())].into();
        let primary = Colors::resolved(false, &light, None).primary;
        assert_eq!(
            parse_hex(&primary).map(readable_foreground),
            Some("#000000")
        );
    }

    #[test]
    fn the_reread_example_gives_exactly_the_defaults() {
        let file = parse(&example_json());
        for dark in [false, true] {
            let reread = Colors::resolved(dark, file.mode(dark), None);
            let defaults = Colors::defaults(dark);
            assert_eq!(reread.token_values(), defaults.token_values());
            assert_eq!(reread.callouts, defaults.callouts);
            assert_eq!(reread.heading, defaults.foreground);
        }
    }

    fn missing_dir(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("scriba-tokens-{name}-{}", std::process::id()))
    }
}

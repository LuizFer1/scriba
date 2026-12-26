//! Registro central de comandos: dele saem os atalhos configuráveis (D22) e a
//! paleta de comandos.

pub mod shell;

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::{Keystroke, OperatingSystem};

/// Descrição de um comando; `run` é o que ele faz.
pub struct Command<H> {
    pub id: &'static str,
    /// Chave do título em `locales/`.
    pub title_key: &'static str,
    /// Atalhos padrão, no formato do GPUI (`ctrl-shift-p`).
    pub default_keys: &'static [&'static str],
    pub run: H,
}

pub struct CommandRegistry<H> {
    /// Cada comando com o seu dono, na ordem da paleta.
    commands: Vec<(&'static str, Command<H>)>,
    /// Donos desligados: os comandos deles não existem para quem lê.
    off: BTreeSet<&'static str>,
}

impl<H> Default for CommandRegistry<H> {
    fn default() -> Self {
        Self {
            commands: Vec::new(),
            off: BTreeSet::new(),
        }
    }
}

/// Um atalho efetivo de um comando.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub command: &'static str,
    pub keys: String,
}

/// Resultado de juntar os padrões com o que o usuário configurou.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Keymap {
    pub bindings: Vec<Binding>,
    /// Configurações ignoradas: comando desconhecido ou atalho inválido.
    pub rejected: Vec<(String, String)>,
}

impl Keymap {
    /// Primeiro atalho do comando, o que se mostra na interface.
    pub fn keys_for(&self, command: &str) -> Option<&str> {
        self.bindings
            .iter()
            .find(|binding| binding.command == command)
            .map(|binding| binding.keys.as_str())
    }
}

impl<H> CommandRegistry<H> {
    /// Registra um comando de `owner`; um id repetido é recusado.
    pub fn register(&mut self, owner: &'static str, command: Command<H>) -> bool {
        self.insert(self.commands.len(), owner, command)
    }

    /// Registra depois de `anchor`; sem ele, no fim.
    pub fn register_after(
        &mut self,
        owner: &'static str,
        anchor: &str,
        command: Command<H>,
    ) -> bool {
        let at = self
            .commands
            .iter()
            .position(|(_, known)| known.id == anchor)
            .map_or(self.commands.len(), |ix| ix + 1);
        self.insert(at, owner, command)
    }

    fn insert(&mut self, at: usize, owner: &'static str, command: Command<H>) -> bool {
        if self.find(command.id).is_some() {
            return false;
        }
        self.commands.insert(at, (owner, command));
        true
    }

    /// O comando `id` e o dono dele, esteja ligado ou não.
    fn find(&self, id: &str) -> Option<&(&'static str, Command<H>)> {
        self.commands.iter().find(|(_, command)| command.id == id)
    }

    /// Reavalia quem está ligado.
    pub fn refresh(&mut self, is_on: impl Fn(&str) -> bool) {
        let owners = self.commands.iter().map(|(owner, _)| *owner);
        self.off = owners.filter(|owner| !is_on(owner)).collect();
    }

    pub fn get(&self, id: &str) -> Option<&Command<H>> {
        self.iter().find(|command| command.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Command<H>> {
        self.commands
            .iter()
            .filter(|(owner, _)| !self.off.contains(owner))
            .map(|(_, command)| command)
    }

    /// Atalhos efetivos. Um atalho do usuário substitui os padrões do comando
    /// (texto vazio remove) e tira o mesmo atalho de quem o tinha por padrão.
    pub fn keymap(&self, overrides: &BTreeMap<String, String>) -> Keymap {
        let mut keymap = Keymap::default();
        let mut chosen: BTreeMap<&'static str, &str> = BTreeMap::new();
        for (id, keys) in overrides {
            let keys = keys.trim();
            match self.find(id) {
                // Fica guardado, sem valer, até o plugin voltar.
                Some((owner, _)) if self.off.contains(owner) => {}
                Some((_, command)) if keys.is_empty() || is_valid_keys(keys) => {
                    chosen.insert(command.id, keys);
                }
                _ => keymap.rejected.push((id.clone(), keys.to_owned())),
            }
        }
        for command in self.iter() {
            let keys: Vec<&str> = match chosen.get(command.id) {
                Some(keys) => vec![*keys],
                None => command
                    .default_keys
                    .iter()
                    .copied()
                    .filter(|default| !chosen.values().any(|taken| same_keys(taken, default)))
                    .collect(),
            };
            keymap.bindings.extend(
                keys.into_iter()
                    .filter(|keys| !keys.is_empty())
                    .map(|keys| Binding {
                        command: command.id,
                        keys: keys.to_owned(),
                    }),
            );
        }
        keymap
    }
}

/// Se os dois textos são a mesma combinação (`shift-ctrl-p` e `ctrl-shift-p`).
pub fn same_keys(a: &str, b: &str) -> bool {
    strokes(a).is_some_and(|a| !a.is_empty() && Some(a) == strokes(b))
}

/// As teclas de um atalho, uma a uma.
pub fn strokes(keys: &str) -> Option<Vec<Keystroke>> {
    keys.split_whitespace()
        .map(|stroke| Keystroke::parse_with_os(stroke, OperatingSystem::Linux).ok())
        .collect()
}

/// Se o texto é um atalho utilizável (uma ou mais teclas separadas por espaço).
pub fn is_valid_keys(keys: &str) -> bool {
    let mut strokes = keys.split_whitespace().peekable();
    strokes.peek().is_some()
        && strokes.all(|stroke| {
            Keystroke::parse_with_os(stroke, OperatingSystem::Linux)
                .is_ok_and(|stroke| !stroke.key.is_empty())
        })
}

/// Como mostrar um atalho: `ctrl-shift-p` -> `Ctrl+Shift+P`.
/// A área de um comando: o prefixo do id, como em `note` de `note.move`.
pub fn area_of(id: &str) -> &str {
    id.split('.').next().unwrap_or(id)
}

pub fn display_keys(keys: &str) -> String {
    const MODIFIERS: [(&str, &str); 7] = [
        ("ctrl-", "Ctrl"),
        ("secondary-", "Ctrl"),
        ("alt-", "Alt"),
        ("shift-", "Shift"),
        ("super-", "Super"),
        ("cmd-", "Super"),
        ("fn-", "Fn"),
    ];
    let strokes = keys.split_whitespace().map(|stroke| {
        let mut parts = Vec::new();
        let mut rest = stroke;
        while let Some((prefix, name)) = MODIFIERS
            .iter()
            .find(|(prefix, _)| rest.len() > prefix.len() && rest.starts_with(prefix))
        {
            parts.push((*name).to_owned());
            rest = &rest[prefix.len()..];
        }
        let mut chars = rest.chars();
        if let Some(first) = chars.next() {
            parts.push(first.to_uppercase().chain(chars).collect());
        }
        parts.join("+")
    });
    strokes.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> CommandRegistry<u32> {
        let mut registry = CommandRegistry::default();
        for (id, default_keys, run) in [
            ("note.new", &["ctrl-n"][..], 1),
            ("palette.open", &["ctrl-p", "ctrl-shift-p"][..], 2),
            ("tab.close", &["ctrl-w"][..], 3),
            ("vault.open", &[][..], 4),
        ] {
            let command = Command {
                id,
                title_key: "x",
                default_keys,
                run,
            };
            assert!(registry.register("base", command));
        }
        registry
    }

    fn overrides(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(id, keys)| (id.to_string(), keys.to_string()))
            .collect()
    }

    fn keys<'a>(keymap: &'a Keymap, command: &str) -> Vec<&'a str> {
        keymap
            .bindings
            .iter()
            .filter(|binding| binding.command == command)
            .map(|binding| binding.keys.as_str())
            .collect()
    }

    #[test]
    fn ids_are_unique() {
        let mut registry = registry();
        let repeated = Command {
            id: "note.new",
            title_key: "y",
            default_keys: &[],
            run: 9,
        };
        assert!(!registry.register("base", repeated));
        assert_eq!(registry.get("note.new").map(|command| command.run), Some(1));
        assert_eq!(registry.iter().count(), 4);
        assert!(registry.get("nope").is_none());
    }

    #[test]
    fn a_command_can_be_registered_after_another() {
        let mut registry = registry();
        let command = |id| Command {
            id,
            title_key: "x",
            default_keys: &[],
            run: 0,
        };
        assert!(registry.register_after("base", "note.new", command("note.move")));
        assert!(registry.register_after("base", "nope", command("app.quit")));
        assert!(!registry.register_after("base", "note.new", command("tab.close")));
        let ids: Vec<_> = registry.iter().map(|command| command.id).collect();
        assert_eq!(
            ids,
            [
                "note.new",
                "note.move",
                "palette.open",
                "tab.close",
                "vault.open",
                "app.quit"
            ]
        );
    }

    #[test]
    fn an_owner_that_is_off_takes_its_commands_until_it_is_back() {
        let mut registry = registry();
        let search = Command {
            id: "view.search",
            title_key: "x",
            default_keys: &["ctrl-shift-f"],
            run: 5,
        };
        assert!(registry.register_after("search", "note.new", search));
        let ids = |registry: &CommandRegistry<u32>| -> Vec<&str> {
            registry.iter().map(|command| command.id).collect()
        };
        let all = ids(&registry);

        registry.refresh(|owner| owner != "search");
        assert_eq!(
            ids(&registry),
            ["note.new", "palette.open", "tab.close", "vault.open"]
        );
        assert!(registry.get("view.search").is_none());
        let keymap = registry.keymap(&overrides(&[("view.search", "ctrl-w")]));
        assert_eq!(keys(&keymap, "tab.close"), ["ctrl-w"]);
        assert!(keys(&keymap, "view.search").is_empty());
        assert!(keymap.rejected.is_empty());

        registry.refresh(|_| true);
        assert_eq!(ids(&registry), all);
    }

    #[test]
    fn without_overrides_the_defaults_apply() {
        let keymap = registry().keymap(&BTreeMap::new());
        assert_eq!(keys(&keymap, "palette.open"), ["ctrl-p", "ctrl-shift-p"]);
        assert_eq!(keymap.keys_for("palette.open"), Some("ctrl-p"));
        assert_eq!(keymap.keys_for("vault.open"), None);
        assert!(keymap.rejected.is_empty());
    }

    #[test]
    fn an_override_replaces_every_default_of_the_command() {
        let keymap = registry().keymap(&overrides(&[
            ("palette.open", "ctrl-k ctrl-p"),
            ("vault.open", "ctrl-o"),
        ]));
        assert_eq!(keys(&keymap, "palette.open"), ["ctrl-k ctrl-p"]);
        assert_eq!(keys(&keymap, "vault.open"), ["ctrl-o"]);
    }

    #[test]
    fn an_empty_override_unbinds() {
        let keymap = registry().keymap(&overrides(&[("tab.close", "")]));
        assert!(keys(&keymap, "tab.close").is_empty());
    }

    #[test]
    fn a_user_binding_takes_the_keys_from_the_default_owner() {
        let keymap = registry().keymap(&overrides(&[("tab.close", "ctrl-n")]));
        assert_eq!(keys(&keymap, "tab.close"), ["ctrl-n"]);
        assert!(keys(&keymap, "note.new").is_empty());
    }

    #[test]
    fn invalid_or_unknown_overrides_are_reported_and_ignored() {
        let keymap = registry().keymap(&overrides(&[
            ("note.new", "ctrl-shift-"),
            ("ghost", "ctrl-g"),
        ]));
        assert_eq!(keys(&keymap, "note.new"), ["ctrl-n"]);
        assert_eq!(keymap.rejected.len(), 2);
    }

    #[test]
    fn keystrokes_are_validated() {
        assert!(is_valid_keys("ctrl-n"));
        assert!(is_valid_keys("f2"));
        assert!(is_valid_keys("ctrl-k ctrl-s"));
        assert!(is_valid_keys("ctrl-\\"));
        assert!(!is_valid_keys(""));
        assert!(!is_valid_keys("ctrl-"));
        assert!(!is_valid_keys("banana-split-x"));
    }

    #[test]
    fn shortcuts_are_displayed_in_the_usual_form() {
        assert_eq!(display_keys("ctrl-shift-p"), "Ctrl+Shift+P");
        assert_eq!(display_keys("ctrl-,"), "Ctrl+,");
        assert_eq!(display_keys("ctrl--"), "Ctrl+-");
        assert_eq!(display_keys("f2"), "F2");
        assert_eq!(display_keys("ctrl-tab"), "Ctrl+Tab");
        assert_eq!(display_keys("ctrl-k ctrl-s"), "Ctrl+K Ctrl+S");
    }
}

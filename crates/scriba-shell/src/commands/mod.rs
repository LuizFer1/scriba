//! Registro central de comandos: dele saem os atalhos configuráveis (D22) e a
//! paleta de comandos.

pub mod shell;

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::assets::IconName;
use gpui_kit::{Keystroke, OperatingSystem};

/// Descrição de um comando; `run` é o que ele faz.
pub struct Command<H> {
    pub id: &'static str,
    /// Chave do título em `locales/`.
    pub title_key: &'static str,
    /// Atalhos padrão, no formato do GPUI (`ctrl-shift-p`).
    pub default_keys: &'static [&'static str],
    pub run: H,
    /// Se existe no modo avulso.
    pub standalone: bool,
    /// Com um ícone, o comando ganha uma linha no painel sem nota.
    pub on_empty_pane: Option<IconName>,
    /// Se entra no menu da nota, depois das ações da base.
    pub in_note_menu: bool,
    /// O grupo da página Atalhos, quando não é o da área do id.
    pub group: Option<&'static str>,
    /// O contexto de teclado da vista de um plugin, a única onde os atalhos
    /// valem; sem ele, o contexto é o que a janela dá ao comando.
    pub context: Option<&'static str>,
}

impl<H> Command<H> {
    /// Um comando que também vale no avulso e não pede lugar na interface além
    /// da paleta e dos atalhos.
    pub fn new(
        id: &'static str,
        title_key: &'static str,
        default_keys: &'static [&'static str],
        run: H,
    ) -> Self {
        Self {
            id,
            title_key,
            default_keys,
            run,
            standalone: true,
            on_empty_pane: None,
            in_note_menu: false,
            group: None,
            context: None,
        }
    }

    /// O mesmo comando com `run` trocado pelo que `change` devolve.
    pub fn map<K>(self, change: impl FnOnce(H) -> K) -> Command<K> {
        Command {
            id: self.id,
            title_key: self.title_key,
            default_keys: self.default_keys,
            run: change(self.run),
            standalone: self.standalone,
            on_empty_pane: self.on_empty_pane,
            in_note_menu: self.in_note_menu,
            group: self.group,
            context: self.context,
        }
    }

    /// As teclas que o comando guarda, esteja ligado ou não: a escolha do
    /// usuário (vazia, nenhuma) ou os padrões.
    pub fn stored_keys<'a>(&self, overrides: &'a BTreeMap<String, String>) -> Vec<&'a str> {
        match overrides.get(self.id) {
            Some(keys) => Vec::from_iter(Some(keys.trim()).filter(|keys| !keys.is_empty())),
            None => self.default_keys.to_vec(),
        }
    }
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
    /// Atalhos que não valem porque outro comando os ganhou enquanto o dono
    /// estava desligado, cada um com quem ficou com ele.
    pub lost: Vec<(Binding, &'static str)>,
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

    /// Tira os comandos de `owner`.
    pub fn remove(&mut self, owner: &str) {
        self.commands.retain(|(known, _)| *known != owner);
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
        self.iter_all()
            .filter(|(_, _, on)| *on)
            .map(|(_, command, _)| command)
    }

    /// Todos os comandos, na ordem da paleta: o dono, o comando e se está ligado.
    pub fn iter_all(&self) -> impl Iterator<Item = (&'static str, &Command<H>, bool)> {
        self.commands
            .iter()
            .map(|(owner, command)| (*owner, command, !self.off.contains(owner)))
    }

    /// Se os dois disputam uma tecla: o da vista de um plugin vale só nela, por
    /// cima dos da janela, e não a tira deles nem a perde para eles.
    pub fn competes(&self, a: &str, b: &str) -> bool {
        self.view_context(a) == self.view_context(b)
    }

    /// [`Command::context`] de `id`, com o dono ligado ou não.
    pub fn view_context(&self, id: &str) -> Option<&'static str> {
        self.find(id).and_then(|(_, command)| command.context)
    }

    /// Anota em `yielded` (comando -> quem ficou com a tecla dele) o que muda
    /// agora que `winner` ganhou os atalhos que guarda. Só cede quem não os tem
    /// à vista para o usuário confirmar a troca: os desligados e os que já
    /// tinham cedido (`lost`).
    pub fn hand_over(
        &self,
        winner: &str,
        overrides: &BTreeMap<String, String>,
        lost: &[(Binding, &str)],
        yielded: &mut BTreeMap<String, String>,
    ) {
        yielded.retain(|from, to| from != winner && to != winner);
        let Some((_, command)) = self.find(winner) else {
            return;
        };
        let keys = command.stored_keys(overrides);
        for (_, other, on) in self.iter_all() {
            let unseen = !on || lost.iter().any(|(binding, _)| binding.command == other.id);
            let wanted = other.stored_keys(overrides);
            if unseen
                && other.id != winner
                && self.competes(winner, other.id)
                && wanted
                    .iter()
                    .any(|own| keys.iter().any(|k| same_keys(own, k)))
            {
                yielded.insert(other.id.to_owned(), winner.to_owned());
            }
        }
    }

    /// Atalhos efetivos. Um atalho do usuário substitui os padrões do comando
    /// (texto vazio remove) e tira o mesmo atalho de quem o tinha por padrão.
    /// Quem cedeu a tecla (`yielded`) fica sem ela enquanto o outro a tiver.
    pub fn keymap(
        &self,
        overrides: &BTreeMap<String, String>,
        yielded: &BTreeMap<String, String>,
    ) -> Keymap {
        let yields = |from: &str, to: &str| yielded.get(from).is_some_and(|winner| winner == to);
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
                    // Entre quem cedeu e quem ganhou, decide o corte abaixo.
                    .filter(|default| {
                        !chosen.iter().any(|(&by, taken)| {
                            same_keys(taken, default)
                                && self.competes(by, command.id)
                                && !yields(by, command.id)
                                && !yields(command.id, by)
                        })
                    })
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
        let wanted = std::mem::take(&mut keymap.bindings);
        for binding in &wanted {
            let winner = wanted.iter().find(|other| {
                yields(binding.command, other.command) && same_keys(&other.keys, &binding.keys)
            });
            match winner {
                Some(winner) => keymap.lost.push((binding.clone(), winner.command)),
                None => keymap.bindings.push(binding.clone()),
            }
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
            let command = Command::new(id, "x", default_keys, run);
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

    /// Os atalhos com essas escolhas e nada cedido.
    fn applied(chosen: &BTreeMap<String, String>) -> Keymap {
        registry().keymap(chosen, &BTreeMap::new())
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
        let repeated = Command::new("note.new", "y", &[], 9);
        assert!(!registry.register("base", repeated));
        assert_eq!(registry.get("note.new").map(|command| command.run), Some(1));
        assert_eq!(registry.iter().count(), 4);
        assert!(registry.get("nope").is_none());
    }

    #[test]
    fn a_command_can_be_registered_after_another() {
        let mut registry = registry();
        let command = |id| Command::new(id, "x", &[], 0);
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
        let search = Command::new("view.search", "x", &["ctrl-shift-f"], 5);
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
        let keymap = registry.keymap(&overrides(&[("view.search", "ctrl-w")]), &BTreeMap::new());
        assert_eq!(keys(&keymap, "tab.close"), ["ctrl-w"]);
        assert!(keys(&keymap, "view.search").is_empty());
        assert!(keymap.rejected.is_empty());

        registry.refresh(|_| true);
        assert_eq!(ids(&registry), all);
    }

    #[test]
    fn keys_given_away_while_the_owner_was_off_stay_with_the_new_command() {
        let mut registry = registry();
        let search = Command::new("view.search", "x", &["ctrl-shift-f"], 5);
        assert!(registry.register("search", search));
        // Com a tecla escolhida pelo usuário ou com a padrão.
        for (mine, keys_of_search) in [(Some("ctrl-k"), "ctrl-k"), (None, "ctrl-shift-f")] {
            let mut chosen = overrides(&[("tab.close", keys_of_search)]);
            chosen.extend(mine.map(|keys| ("view.search".to_owned(), keys.to_owned())));
            let mut yielded = BTreeMap::new();
            registry.refresh(|owner| owner != "search");
            registry.hand_over("tab.close", &chosen, &[], &mut yielded);

            registry.refresh(|_| true);
            let keymap = registry.keymap(&chosen, &yielded);
            assert!(keys(&keymap, "view.search").is_empty());
            assert_eq!(keys(&keymap, "tab.close"), [keys_of_search]);
            let lost = Binding {
                command: "view.search",
                keys: keys_of_search.to_owned(),
            };
            assert_eq!(keymap.lost, [(lost, "tab.close")]);

            // Solta por quem ganhou, a tecla volta.
            chosen.insert("tab.close".to_owned(), "ctrl-j".to_owned());
            let keymap = registry.keymap(&chosen, &yielded);
            assert_eq!(keys(&keymap, "view.search"), [keys_of_search]);
            assert!(keymap.lost.is_empty());
        }
    }

    #[test]
    fn without_overrides_the_defaults_apply() {
        let keymap = registry().keymap(&BTreeMap::new(), &BTreeMap::new());
        assert_eq!(keys(&keymap, "palette.open"), ["ctrl-p", "ctrl-shift-p"]);
        assert_eq!(keymap.keys_for("palette.open"), Some("ctrl-p"));
        assert_eq!(keymap.keys_for("vault.open"), None);
        assert!(keymap.rejected.is_empty());
    }

    #[test]
    fn an_override_replaces_every_default_of_the_command() {
        let keymap = applied(&overrides(&[
            ("palette.open", "ctrl-k ctrl-p"),
            ("vault.open", "ctrl-o"),
        ]));
        assert_eq!(keys(&keymap, "palette.open"), ["ctrl-k ctrl-p"]);
        assert_eq!(keys(&keymap, "vault.open"), ["ctrl-o"]);
    }

    #[test]
    fn an_empty_override_unbinds() {
        let keymap = applied(&overrides(&[("tab.close", "")]));
        assert!(keys(&keymap, "tab.close").is_empty());
    }

    #[test]
    fn a_user_binding_takes_the_keys_from_the_default_owner() {
        let keymap = applied(&overrides(&[("tab.close", "ctrl-n")]));
        assert_eq!(keys(&keymap, "tab.close"), ["ctrl-n"]);
        assert!(keys(&keymap, "note.new").is_empty());
    }

    #[test]
    fn a_command_of_a_plugin_view_shares_keys_with_the_window() {
        let mut registry = registry();
        let zoom = Command {
            context: Some("View"),
            ..Command::new("view_of_plugin.zoom", "x", &["ctrl-n"], 6)
        };
        assert!(registry.register("plugin", zoom));
        let chosen = overrides(&[("tab.close", "ctrl-n")]);
        let keymap = registry.keymap(&chosen, &BTreeMap::new());
        assert_eq!(keys(&keymap, "view_of_plugin.zoom"), ["ctrl-n"]);
        assert!(keys(&keymap, "note.new").is_empty());
        assert!(!registry.competes("note.new", "view_of_plugin.zoom"));
    }

    #[test]
    fn invalid_or_unknown_overrides_are_reported_and_ignored() {
        let keymap = applied(&overrides(&[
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

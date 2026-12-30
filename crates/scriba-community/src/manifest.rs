//! O `manifest.json` de um plugin: o que ele é, o que acrescenta e o que pede.

use std::collections::{BTreeMap, BTreeSet};

use scriba_plugin_api::API;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Permission;
use crate::link::site;
use crate::problem::{Problem, What};

/// O texto que todo plugin tem, e que vale para um idioma sem tradução.
const FALLBACK: &str = "en";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub version: Version,
    pub api: String,
    pub name: Texts,
    pub summary: Texts,
    pub author: String,
    pub license: String,
    pub repository: String,
    /// O nome de um ícone do Lucide; um desconhecido vira o de plugin.
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub permissions: BTreeSet<Permission>,
    #[serde(default)]
    pub contributes: Contributes,
}

/// Um texto por idioma (`pt-BR`, `en`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Texts(pub BTreeMap<String, String>);

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Contributes {
    /// As linguagens de bloco de código que ele desenha.
    pub blocks: Vec<String>,
    pub commands: Vec<CommandSpec>,
    pub panels: Vec<PanelSpec>,
    /// Se tem um texto na barra de status.
    pub status: bool,
    /// Se quer saber de cada nota gravada.
    pub saved: bool,
    pub options: Vec<OptionSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CommandSpec {
    pub id: String,
    pub title: Texts,
    /// O atalho sugerido.
    #[serde(default)]
    pub keys: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PanelSpec {
    pub id: String,
    pub title: Texts,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Left,
    Right,
    Tab,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct OptionSpec {
    pub id: String,
    pub title: Texts,
    #[serde(rename = "type")]
    pub kind: OptionKind,
    pub default: Value,
    /// Só de [`OptionKind::Choice`].
    #[serde(default)]
    pub choices: Vec<ChoiceSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OptionKind {
    Text,
    Number,
    Toggle,
    Choice,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChoiceSpec {
    pub value: String,
    pub title: Texts,
}

/// O que só o Scriba em volta sabe, para conferir um manifesto.
#[derive(Clone, Copy)]
pub struct Surroundings {
    /// Se uma linguagem de bloco já é do Scriba.
    pub block_taken: fn(&str) -> bool,
    /// Se um texto é um atalho.
    pub keys_valid: fn(&str) -> bool,
}

impl Texts {
    pub fn get(&self, language: &str) -> &str {
        let text = self.0.get(language).or_else(|| self.0.get(FALLBACK));
        text.map_or("", String::as_str)
    }
}

impl OptionSpec {
    /// Se `value` serve a esta opção.
    pub fn accepts(&self, value: &Value) -> bool {
        match self.kind {
            OptionKind::Text => value.as_str().is_some_and(|text| text.len() <= 10_000),
            OptionKind::Number => value.is_number(),
            OptionKind::Toggle => value.is_boolean(),
            OptionKind::Choice => self
                .choices
                .iter()
                .any(|choice| value.as_str() == Some(&choice.value)),
        }
    }
}

impl Manifest {
    /// Alterar notas inclui ler.
    pub fn reads_notes(&self) -> bool {
        [Permission::ReadNotes, Permission::WriteNotes]
            .iter()
            .any(|permission| self.permissions.contains(permission))
    }

    /// Os blocos cujo texto pode sair pela internet. De quem lê as notas, isso já
    /// está dito.
    pub fn sent_blocks(&self) -> &[String] {
        let network = |permission: &Permission| matches!(permission, Permission::Network(_));
        if self.reads_notes() || !self.permissions.iter().any(network) {
            return &[];
        }
        &self.contributes.blocks
    }

    /// Tudo o que está errado, de uma vez, para quem escreve corrigir.
    pub fn problems(&self, around: Surroundings) -> Vec<Problem> {
        let mut check = Check::default();
        check.id("id", &self.id, 3);
        check.texts("name", &self.name, 60);
        check.texts("summary", &self.summary, 200);
        check.text("author", &self.author, 60);
        check.text("license", &self.license, 60);
        check.text("repository", &self.repository, 200);
        check.rule(
            site(&self.repository).is_some(),
            "repository",
            What::Invalid,
        );
        let told = !self.contributes.saved || self.reads_notes();
        check.rule(told, "permissions.notes:read", What::Missing);
        self.contributes.check(&mut check, around);
        check.found
    }
}

impl Contributes {
    fn check(&self, check: &mut Check, around: Surroundings) {
        let mut seen = BTreeSet::new();
        for (index, language) in self.blocks.iter().enumerate() {
            let at = format!("contributes.blocks[{index}]");
            check.id(&at, language, 2);
            check.rule(!(around.block_taken)(language), &at, What::Taken);
            check.rule(seen.insert(language), &at, What::Repeated);
        }
        // Comandos e painéis viram comandos do Scriba: os ids são de todos.
        let mut seen = BTreeSet::new();
        for (index, command) in self.commands.iter().enumerate() {
            let at = format!("contributes.commands[{index}]");
            check.id(&format!("{at}.id"), &command.id, 1);
            check.rule(seen.insert(&command.id), &at, What::Repeated);
            check.texts(&format!("{at}.title"), &command.title, 80);
            let keys = command.keys.as_deref();
            let valid = keys.is_none_or(around.keys_valid);
            check.rule(valid, &format!("{at}.keys"), What::Invalid);
        }
        for (index, panel) in self.panels.iter().enumerate() {
            let at = format!("contributes.panels[{index}]");
            check.id(&format!("{at}.id"), &panel.id, 1);
            check.rule(seen.insert(&panel.id), &at, What::Repeated);
            check.texts(&format!("{at}.title"), &panel.title, 40);
        }
        let mut seen = BTreeSet::new();
        for (index, option) in self.options.iter().enumerate() {
            let at = format!("contributes.options[{index}]");
            check.id(&format!("{at}.id"), &option.id, 1);
            check.rule(seen.insert(&option.id), &at, What::Repeated);
            check.texts(&format!("{at}.title"), &option.title, 80);
            for (index, choice) in option.choices.iter().enumerate() {
                let at = format!("{at}.choices[{index}]");
                check.texts(&format!("{at}.title"), &choice.title, 80);
            }
            let fits = option.accepts(&option.default);
            check.rule(fits, &format!("{at}.default"), What::Invalid);
        }
    }
}

/// Se um plugin escrito para `api` roda neste Scriba.
pub(crate) fn runs_here(api: &str) -> bool {
    let parts = |text: &str| -> Option<(u32, u32)> {
        let (major, minor) = text.split_once('.')?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    };
    match (parts(api), parts(API)) {
        (Some(asked), Some(ours)) => asked.0 == ours.0 && asked.1 <= ours.1,
        _ => false,
    }
}

#[derive(Default)]
struct Check {
    found: Vec<Problem>,
}

impl Check {
    fn rule(&mut self, holds: bool, at: &str, what: What) {
        if !holds {
            let at = at.to_owned();
            self.found.push(Problem { at, what });
        }
    }

    /// `[a-z0-9-]`, sem começar nem acabar com `-`.
    fn id(&mut self, at: &str, id: &str, shortest: usize) {
        let letters = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let valid = (shortest..=40).contains(&id.len())
            && id.chars().all(letters)
            && !id.starts_with('-')
            && !id.ends_with('-');
        self.rule(valid, at, What::Invalid);
    }

    fn texts(&mut self, at: &str, texts: &Texts, longest: usize) {
        let has_fallback = texts.0.contains_key(FALLBACK);
        self.rule(has_fallback, &format!("{at}.{FALLBACK}"), What::Missing);
        for (language, text) in &texts.0 {
            self.text(&format!("{at}.{language}"), text, longest);
        }
    }

    fn text(&mut self, at: &str, text: &str, longest: usize) {
        self.rule(!text.trim().is_empty(), at, What::Missing);
        self.rule(text.chars().count() <= longest, at, What::TooLong);
        self.rule(!text.chars().any(is_hidden), at, What::Invalid);
    }
}

/// Um caractere que muda o texto em volta sem aparecer: com ele, um nome se
/// passaria por outro.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

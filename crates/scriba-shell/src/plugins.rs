//! O contrato de plugin. Cada contribuição é registrada uma vez, ao iniciar,
//! com o id de quem a trouxe; quem lê os registros pula os desligados.

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use gpui_kit::assets::IconName;
use gpui_kit::{App, Global, SharedString};

use crate::app::{self, AppState};
use crate::commands::shell;
use crate::guests;
use crate::i18n::{Locales, t};
use crate::settings::Settings;

/// O dono do que não é plugin: está sempre ligado.
pub const BASE: &str = "base";

#[derive(Clone, Copy)]
pub struct Plugin {
    pub id: &'static str,
    pub profile: Profile,
    /// Os textos do crate que traz o plugin.
    pub locales: Locales,
    pub register: fn(&mut Registrar),
    /// `None` fica fora da página Plugins, como o dono [`BASE`].
    pub about: Option<About>,
    /// Sem eles ligados, este não funciona.
    pub needs: &'static [&'static str],
    /// O que perguntar antes de desligar, se algo está em curso.
    pub ask: Option<fn(&App) -> Option<Question>>,
    /// Chegou numa atualização: desligado até a pessoa ligar.
    pub arrives_off: bool,
}

/// Com qual escolha da primeira abertura o plugin já vem ligado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Só notas.
    Notes,
    /// Notas, tarefas e tempo, que traz também os de [`Profile::Notes`].
    Full,
    /// Nenhuma das duas: só ligado à mão.
    Manual,
}

/// Uma pergunta antes de desligar um plugin ou de sair do app.
pub struct Question {
    pub title: SharedString,
    pub text: SharedString,
    pub ok: SharedString,
    /// O trecho de `text` que o diálogo destaca.
    pub strong: Option<SharedString>,
    pub other: Option<Other>,
}

/// Um segundo jeito de responder a uma [`Question`]: o botão, e o que fazer
/// antes de seguir.
#[derive(Clone)]
pub struct Other {
    pub label: SharedString,
    pub first: fn(&mut App),
    /// É a resposta que não perde nada: o botão principal, e o que Enter faz.
    pub main: bool,
}

/// Como a página Plugins apresenta um plugin. Os textos saem do id:
/// `plugin.<id>.title`, `.summary`, `.about` e `.off`.
#[derive(Clone, Copy)]
pub struct About {
    pub icon: IconName,
    /// O grupo da página e a posição nele; a ordem de registro é a das vistas.
    pub group: Group,
    pub order: u8,
    pub brings: &'static [Brings],
    /// As relações que o cartão explica.
    pub with: &'static [With],
}

/// Os grupos da página Plugins, de cima para baixo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Notes,
    Time,
    Outside,
}

/// Uma relação com outro plugin.
#[derive(Clone, Copy)]
pub struct With {
    pub id: &'static str,
    /// Chave da frase em `locales/`.
    pub key: &'static str,
}

/// Uma coisa que o plugin acrescenta.
#[derive(Clone, Copy)]
pub struct Brings {
    pub icon: IconName,
    /// Chave do texto em `locales/`.
    pub key: &'static str,
    /// O comando cujo atalho aparece ao lado, se houver um.
    pub command: Option<&'static str>,
}

/// Os plugins entregues ao iniciar, na ordem em que se registram.
struct Catalogue(Vec<Plugin>);

impl Global for Catalogue {}

pub(crate) fn set_catalogue(cx: &mut App, plugins: &[Plugin]) {
    cx.set_global(Catalogue(plugins.to_vec()));
}

fn catalogue(cx: &App) -> &[Plugin] {
    cx.try_global::<Catalogue>()
        .map_or(&[], |catalogue| &catalogue.0)
}

fn find<'a>(cx: &'a App, id: &str) -> Option<&'a Plugin> {
    catalogue(cx).iter().find(|plugin| plugin.id == id)
}

pub(crate) fn needs(cx: &App, id: &str) -> &'static [&'static str] {
    find(cx, id).map_or(&[], |plugin| plugin.needs)
}

/// Tudo de que `id` precisa, direto ou através de outro, o mais fundo antes.
fn required(cx: &App, id: &str) -> Vec<&'static str> {
    let mut all = Vec::new();
    for &need in needs(cx, id) {
        for each in required(cx, need).into_iter().chain([need]) {
            if !all.contains(&each) {
                all.push(each);
            }
        }
    }
    all
}

/// Os plugins que ligam e desligam, na ordem da página.
pub fn listed(cx: &App) -> Vec<(&'static str, About)> {
    let mut list: Vec<_> = catalogue(cx)
        .iter()
        .filter_map(|plugin| Some((plugin.id, plugin.about?)))
        .collect();
    list.sort_by_key(|(_, about)| (about.group, about.order));
    list
}

/// O nome do plugin no idioma em uso.
pub fn title(id: &str) -> SharedString {
    t(&format!("plugin.{id}.title"))
}

/// Por onde um plugin entrega o que acrescenta. No resto, é o próprio `App`.
pub struct Registrar<'a> {
    owner: &'static str,
    cx: &'a mut App,
}

impl<'a> Registrar<'a> {
    pub fn new(owner: &'static str, cx: &'a mut App) -> Self {
        Self { owner, cx }
    }

    pub fn owner(&self) -> &'static str {
        self.owner
    }
}

impl Deref for Registrar<'_> {
    type Target = App;

    fn deref(&self) -> &App {
        self.cx
    }
}

impl DerefMut for Registrar<'_> {
    fn deref_mut(&mut self) -> &mut App {
        self.cx
    }
}

/// Se o usuário quer o plugin ligado; sem escolha, sim, menos o que chega
/// desligado e os convidados.
pub fn chosen(cx: &App, id: &str) -> bool {
    if guests::is_guest(cx, id) {
        return app::settings(cx).plugins.get(id) == Some(&true);
    }
    !is_new(cx, id) && app::settings(cx).chosen(id)
}

/// Se o plugin chegou numa atualização e a pessoa ainda não o viu nem escolheu.
pub fn is_new(cx: &App, id: &str) -> bool {
    find(cx, id).is_some_and(|plugin| plugin.arrives_off)
        && !app::settings(cx).plugins.contains_key(id)
}

/// Grava os novos como desligados, para a etiqueta não voltar. Sem novos, nada
/// é gravado; e quem ainda não respondeu à primeira abertura continua sem
/// responder.
pub(crate) fn mark_seen(cx: &mut App) {
    // Também é chamada ao fechar tudo, quando o estado já pode ter saído.
    if !cx.has_global::<AppState>() {
        return;
    }
    let new: Vec<&str> = catalogue(cx)
        .iter()
        .map(|plugin| plugin.id)
        .filter(|id| is_new(cx, id))
        .collect();
    if new.is_empty() {
        return;
    }
    app::update_settings(cx, |settings| {
        let off = new.into_iter().map(|id| (id.to_owned(), false));
        settings.plugins.extend(off);
    });
}

/// Se o que `owner` registrou vale agora: ligado pelo usuário e com tudo de que
/// precisa também ligado.
pub fn is_on(cx: &App, owner: &str) -> bool {
    owner == BASE || chosen(cx, owner) && needs(cx, owner).iter().all(|need| is_on(cx, need))
}

/// Do que foi registrado com o dono, só o de quem está ligado, na mesma ordem.
pub fn enabled<'a, T: Copy>(
    cx: &'a App,
    registered: &'a [(&'static str, T)],
) -> impl Iterator<Item = T> + 'a {
    registered
        .iter()
        .filter(move |(owner, _)| is_on(cx, owner))
        .map(|(_, value)| *value)
}

/// Os que precisam de `id`, direto ou através de outro.
fn dependents<'a>(cx: &'a App, id: &'a str) -> impl Iterator<Item = &'static str> + 'a {
    catalogue(cx)
        .iter()
        .map(|plugin| plugin.id)
        .filter(move |other| required(cx, other).contains(&id))
}

/// Os ligados que param sem `id`.
pub fn needed_by(cx: &App, id: &str) -> Vec<&'static str> {
    dependents(cx, id)
        .filter(|other| is_on(cx, other))
        .collect()
}

/// Liga o plugin e o que ele precisa; devolve o que ligou junto.
pub fn turn_on(cx: &mut App, id: &str) -> Vec<&'static str> {
    let mut joined = required(cx, id);
    joined.retain(|need| !is_on(cx, need));
    let mut ids: Vec<&str> = joined.clone();
    ids.push(id);
    set_on(cx, &ids, true);
    joined
}

/// Desliga o plugin e os de [`needed_by`].
pub fn turn_off(cx: &mut App, id: &str) {
    let mut ids: Vec<&str> = needed_by(cx, id);
    ids.push(id);
    set_on(cx, &ids, false);
}

/// Os que são uma escolha da pessoa: o que está fora da página não é.
fn choosable(cx: &App) -> impl Iterator<Item = &Plugin> {
    catalogue(cx).iter().filter(|plugin| plugin.about.is_some())
}

/// A escolha de cada plugin numa das duas opções da primeira abertura: só notas
/// ou, com `full`, tudo.
pub fn profile(cx: &App, full: bool) -> BTreeMap<String, bool> {
    choosable(cx)
        .map(|plugin| {
            let on = match plugin.profile {
                Profile::Notes => true,
                Profile::Full => full,
                Profile::Manual => false,
            };
            (plugin.id.to_owned(), on)
        })
        .collect()
}

/// Marca `id` num rascunho da escolha, sem gravar nem perguntar: ligar traz o
/// que ele precisa e desligar leva quem precisa dele.
pub(crate) fn mark(cx: &App, draft: &mut BTreeMap<String, bool>, id: &str, on: bool) {
    let others = if on {
        required(cx, id)
    } else {
        dependents(cx, id).collect()
    };
    for each in others.into_iter().chain([id]) {
        draft.insert(each.to_owned(), on);
    }
}

/// Grava a escolha da primeira abertura: ligado ou desligado para cada plugin,
/// e não se pergunta mais. O que fica ligado traz o que precisa; o que `on` não
/// cita fica ligado.
pub fn choose(cx: &mut App, on: &BTreeMap<String, bool>) {
    let wanted = |id: &str| on.get(id).copied().unwrap_or(true);
    let mut choices: BTreeMap<String, bool> = choosable(cx)
        .map(|plugin| (plugin.id.to_owned(), wanted(plugin.id)))
        .collect();
    for plugin in catalogue(cx).iter().filter(|plugin| wanted(plugin.id)) {
        let needs = required(cx, plugin.id);
        choices.extend(needs.into_iter().map(|need| (need.to_owned(), true)));
    }
    save(cx, |settings| {
        settings.plugins.extend(choices);
        settings.choose_plugins = false;
    });
}

/// O que perguntar antes de desligar `id`: a pergunta dele ou a de quem vai
/// junto.
pub fn question(cx: &App, id: &str) -> Option<Question> {
    let ask = |id: &str| (find(cx, id)?.ask?)(cx);
    ask(id).or_else(|| needed_by(cx, id).into_iter().find_map(ask))
}

fn set_on(cx: &mut App, ids: &[&str], on: bool) {
    save(cx, |settings| {
        // Quem já mexeu nos plugins não é mais perguntado: a resposta da
        // primeira abertura passaria por cima do que a pessoa escolheu.
        settings.choose_plugins = false;
        for id in ids {
            settings.plugins.insert((*id).to_owned(), on);
        }
    });
}

/// Grava a escolha uma vez só. As janelas se refazem quando veem a preferência
/// mudar.
fn save(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    app::update_settings(cx, change);
    shell::rebind(cx);
}

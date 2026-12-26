//! O contrato de plugin. Cada contribuição é registrada uma vez, ao iniciar,
//! com o id de quem a trouxe; quem lê os registros pula os desligados.

use std::ops::{Deref, DerefMut};

use gpui_kit::assets::IconName;
use gpui_kit::{App, Global, SharedString};

use crate::app;
use crate::commands::shell;
use crate::i18n::{Locales, t};

/// O dono do que não é plugin: está sempre ligado.
pub const BASE: &str = "base";

#[derive(Clone, Copy)]
pub struct Plugin {
    pub id: &'static str,
    /// Os textos do crate que traz o plugin.
    pub locales: Locales,
    pub register: fn(&mut Registrar),
    /// `None` é o que ainda não é plugin (o dono [`BASE`]).
    pub about: Option<About>,
}

/// Como a página Plugins apresenta um plugin. Os textos saem do id:
/// `plugin.<id>.title`, `.summary`, `.about` e `.off`.
#[derive(Clone, Copy)]
pub struct About {
    pub icon: IconName,
    /// Posição na página; a ordem de registro é a das vistas.
    pub order: u8,
    pub brings: &'static [Brings],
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

/// O que [`listed`] devolve, guardado ao iniciar.
struct Catalogue(Vec<(&'static str, About)>);

impl Global for Catalogue {}

pub(crate) fn set_catalogue(cx: &mut App, plugins: &[Plugin]) {
    let mut list: Vec<_> = plugins
        .iter()
        .filter_map(|plugin| Some((plugin.id, plugin.about?)))
        .collect();
    list.sort_by_key(|(_, about)| about.order);
    cx.set_global(Catalogue(list));
}

/// Os plugins que ligam e desligam, na ordem da página.
pub fn listed(cx: &App) -> Vec<(&'static str, About)> {
    cx.global::<Catalogue>().0.clone()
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

/// Se o que `owner` registrou vale agora.
pub fn is_on(cx: &App, owner: &str) -> bool {
    owner == BASE
        || app::settings(cx)
            .plugins
            .get(owner)
            .copied()
            .unwrap_or(true)
}

/// Do que foi registrado com o dono, só o de quem está ligado, na mesma ordem.
pub(crate) fn enabled<'a, T: Copy>(
    cx: &'a App,
    registered: &'a [(&'static str, T)],
) -> impl Iterator<Item = T> + 'a {
    registered
        .iter()
        .filter(move |(owner, _)| is_on(cx, owner))
        .map(|(_, value)| *value)
}

/// Liga ou desliga um plugin. As janelas se refazem quando veem a preferência mudar.
pub fn set_on(cx: &mut App, id: &str, on: bool) {
    app::update_settings(cx, |settings| {
        settings.plugins.insert(id.to_owned(), on);
    });
    shell::rebind(cx);
}

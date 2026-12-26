//! O contrato de plugin. Cada contribuição é registrada uma vez, ao iniciar,
//! com o id de quem a trouxe; quem lê os registros pula os desligados.

use std::ops::{Deref, DerefMut};

use gpui_kit::App;

use crate::app;
use crate::commands::shell;
use crate::i18n::Locales;

/// O dono do que não é plugin: está sempre ligado.
pub const BASE: &str = "base";

#[derive(Clone, Copy)]
pub struct Plugin {
    pub id: &'static str,
    /// Os textos do crate que traz o plugin.
    pub locales: Locales,
    pub register: fn(&mut Registrar),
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

/// Liga ou desliga um plugin. As janelas se refazem quando veem a preferência mudar.
pub fn set_on(cx: &mut App, id: &str, on: bool) {
    app::update_settings(cx, |settings| {
        settings.plugins.insert(id.to_owned(), on);
    });
    shell::rebind(cx);
}

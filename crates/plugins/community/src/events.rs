//! O que faz um plugin agir fora de um desenho: um comando e uma nota gravada.

use gpui_kit::{App, Context};
use scriba_community::Failure;
use scriba_core::vault::VaultPath;
use scriba_plugin_api::{Message, Reply};
use scriba_shell::plugins::is_on;

use crate::notes::is_visible;
use crate::notices;
use crate::service::{Answered, Community, change, community, guest_id};

/// A pessoa usou o comando `id`; o que der errado ela fica sabendo.
pub(crate) fn command(plugin: String, id: String, cx: &mut App) {
    let Some(community) = community(cx) else {
        return;
    };
    let message = Message::Command { id };
    let Some(answered) = community.read(cx).tell(&plugin, message, cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        let result: Result<Reply, Failure> = answered.wait().await;
        cx.update(|cx| notices::report(&plugin, result, cx));
    })
    .detach();
}

/// Uma nota foi gravada. Os plugins que pediram ficam sabendo, menos se foi um
/// plugin quem gravou: dois deles se chamariam sem parar.
pub(crate) fn saved(path: &VaultPath, cx: &mut App) {
    change(cx, |community, cx| community.saved(path, cx));
}

impl Community {
    fn saved(&mut self, path: &VaultPath, cx: &mut Context<Self>) {
        let store = self.store.as_ref().map(|store| store.read(cx));
        if self.writing || !store.is_some_and(|store| is_visible(path, store)) {
            return;
        }
        for (id, loaded) in &mut self.loaded {
            if !loaded.package.manifest.contributes.saved || !is_on(cx, &guest_id(id)) {
                continue;
            }
            loaded.saved.insert(path.clone());
            if std::mem::replace(&mut loaded.telling, true) {
                continue;
            }
            let id = id.clone();
            cx.spawn(async move |this, cx| {
                // Uma por vez: gravações seguidas da mesma nota contam uma só.
                while let Ok(Some(answered)) = this.update(cx, |this, cx| this.next_saved(&id, cx))
                {
                    answered.wait().await.ok();
                }
            })
            .detach();
        }
    }

    fn next_saved(&mut self, id: &str, cx: &App) -> Option<Answered<Reply>> {
        let loaded = self.loaded.get_mut(id)?;
        let path = loaded.saved.pop_first();
        loaded.telling = path.is_some();
        let path = path?.as_str().to_owned();
        self.tell(id, Message::Saved { path }, cx)
    }
}

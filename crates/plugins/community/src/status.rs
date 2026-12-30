//! O texto que cada plugin põe na barra de status.

use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;
use scriba_plugin_api::{Context as Around, Message};
use scriba_shell::app::zoomed;
use scriba_shell::plugins::{Registrar, is_on};
use scriba_shell::theme::metrics::SPACE_3;
use scriba_shell::views::host::{self, StatusItem};

use crate::service::{Community, change, guest_id};

/// Mudanças seguidas viram um pedido só, depois desta pausa.
const PAUSE: Duration = Duration::from_millis(300);
/// O maior texto na barra, em caracteres.
const LONGEST: usize = 40;

/// Do que o texto depende.
#[derive(Clone, PartialEq)]
struct Ask {
    context: Around,
    /// A revisão das notas, para quem pode lê-las.
    notes: u64,
    refreshed: u64,
}

/// O texto de um plugin.
#[derive(Default)]
pub(crate) struct Line {
    asked: Option<Ask>,
    /// O pedido a caminho: enquanto existe, outro não sai.
    asking: Option<Task<()>>,
    text: Option<SharedString>,
}

pub(crate) fn register(cx: &mut Registrar) {
    host::register_status_item(
        cx,
        StatusItem {
            id: "community",
            order: 30,
            render,
        },
    );
}

fn render(_: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let texts = change(cx, |community, cx| community.status(cx))?;
    if texts.is_empty() {
        return None;
    }
    let shown = texts.into_iter().map(|text| {
        let selector = format!("plugin-status-{text}");
        div().debug_selector(move || selector).child(text)
    });
    let gap = zoomed(cx, SPACE_3);
    Some(div().h_flex().gap(gap).children(shown).into_any_element())
}

impl Community {
    /// O que mostrar agora; pede de novo o que mudou.
    fn status(&mut self, cx: &mut Context<Self>) -> Vec<SharedString> {
        let wants = |(id, loaded): (&String, &crate::service::Loaded)| {
            let shows = loaded.package.manifest.contributes.status && is_on(cx, &guest_id(id));
            shows.then(|| id.clone())
        };
        let ids: Vec<String> = self.loaded.iter().filter_map(wants).collect();
        ids.iter()
            .filter_map(|id| {
                self.follow_status(id, cx);
                self.loaded.get(id)?.status.text.clone()
            })
            .collect()
    }

    fn follow_status(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(context) = self.context(id, None, cx.theme(), cx) else {
            return;
        };
        let ask = Ask {
            context,
            notes: self.notes_revision(id, cx),
            refreshed: self.refreshed(id),
        };
        let Some(loaded) = self.loaded.get_mut(id) else {
            return;
        };
        let line = &mut loaded.status;
        if line.asking.is_some() || line.asked.as_ref() == Some(&ask) {
            return;
        }
        let first = line.asked.replace(ask).is_none();
        let id = id.to_owned();
        line.asking = Some(cx.spawn(async move |this, cx| {
            if !first {
                cx.background_executor().timer(PAUSE).await;
            }
            let asked = this.update(cx, |this, cx| this.tell(&id, Message::Status, cx));
            let reply = match asked {
                Ok(Some(answered)) => answered.wait().await.ok(),
                _ => None,
            };
            let text = reply.and_then(|reply| reply.status).unwrap_or_default();
            this.update(cx, |this, cx| {
                if let Some(loaded) = this.loaded.get_mut(&id) {
                    loaded.status.text = short(&text);
                    loaded.status.asking = None;
                    cx.notify();
                }
            })
            .ok();
        }));
    }
}

/// Uma linha curta; nada, se não sobra texto.
fn short(text: &str) -> Option<SharedString> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    let mut short: String = line.chars().take(LONGEST).collect();
    if short.len() < line.len() {
        short.push('…');
    }
    (!short.is_empty()).then(|| short.into())
}

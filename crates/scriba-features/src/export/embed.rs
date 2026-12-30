//! Embeds expandidos e imagens do corpo: o que `![…]` vira no HTML.

use pulldown_cmark::{CowStr, Event, LinkType};
use std::cell::RefCell;
use std::ops::Range;

use super::data_uri::{image_mime, img_tag};
use super::{Host, html};
use scriba_core::blocks::Later;
use scriba_core::links::EMBED_DEPTH;
use scriba_core::vault::VaultPath;

/// Onde o passe está: a nota de quem se resolvem os destinos e as notas já
/// abertas, da raiz até aqui.
pub(super) struct Scope<'a> {
    pub host: &'a dyn Host,
    pub from: &'a VaultPath,
    /// Os blocos demorados, na ordem em que aparecem no documento.
    pub later: &'a RefCell<Vec<Later>>,
    /// O texto não é do vault: links e imagens viram só o nome.
    pub outside: bool,
    stack: Vec<(VaultPath, String)>,
}

impl<'a> Scope<'a> {
    pub fn root(host: &'a dyn Host, from: &'a VaultPath, later: &'a RefCell<Vec<Later>>) -> Self {
        Scope {
            host,
            from,
            later,
            outside: false,
            stack: vec![(from.clone(), String::new())],
        }
    }
}

/// Imagem ou embed visto pelo passe, à espera do texto interno.
pub(super) struct Pending {
    pub link_type: LinkType,
    pub dest: String,
    pub text: String,
    pub range: Range<usize>,
}

pub(super) fn is_embed(event: &Event) -> bool {
    matches!(event, Event::Html(h) if h.starts_with("<div class=\"embed\">"))
}

/// O evento que substitui o `![…]` visto em `pending`.
pub(super) fn render(scope: &Scope, pending: Pending, source: &str) -> Event<'static> {
    let raw = source.get(pending.range.clone()).unwrap_or_default();
    let wiki = matches!(pending.link_type, LinkType::WikiLink { .. });
    let file = pending.dest.split('#').next().unwrap_or_default();
    let file = scriba_core::links::percent_decode(file);
    let file = file.as_str();
    if wiki && image_mime(file).is_none() {
        return embed(scope, &pending.dest, raw);
    }
    let size = wiki.then(|| pending.text.parse::<u32>().ok()).flatten();
    let alt = if size.is_some() { file } else { &pending.text };
    if scope.outside {
        return text(alt);
    }
    if is_external(&pending.dest) {
        let href = html::attr(&pending.dest);
        return Event::Html(format!("<a href=\"{href}\">{}</a>", html::attr(alt)).into());
    }
    match scope.host.image(file, scope.from) {
        Some(data) => Event::Html(img_tag(&data.mime, &data.bytes, &html::attr(alt), size).into()),
        None => text(raw),
    }
}

fn is_external(dest: &str) -> bool {
    let dest = dest.trim_start().to_ascii_lowercase();
    ["http://", "https://", "//"]
        .iter()
        .any(|s| dest.starts_with(s))
}

fn text(raw: &str) -> Event<'static> {
    Event::Text(CowStr::from(raw.to_owned()))
}

fn embed(scope: &Scope, target: &str, raw: &str) -> Event<'static> {
    let limit = || {
        let raw = html::escape(raw);
        Event::Html(format!("<span class=\"embed-limit\">{raw}</span>").into())
    };
    if scope.stack.len() > usize::from(EMBED_DEPTH) {
        return limit();
    }
    let Some(found) = scope.host.embed(target, scope.from) else {
        return text(raw);
    };
    let origin = found.origin.unwrap_or_else(|| scope.from.clone());
    let fragment = target.split_once('#').map_or("", |(_, f)| f).to_owned();
    let key = (origin, fragment);
    if scope.stack.contains(&key) {
        return limit();
    }
    let mut stack = scope.stack.clone();
    stack.push(key.clone());
    let origin = key.0;
    let child = Scope {
        host: scope.host,
        from: &origin,
        later: scope.later,
        outside: scope.outside,
        stack,
    };
    let inner = html::body(&found.text, &child);
    Event::Html(format!("<div class=\"embed\">{}</div>\n", inner.trim_end()).into())
}

//! As permissões em linguagem comum, no cartão de um plugin e nas perguntas.

use std::collections::BTreeSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_community::{Manifest, More, Permission};
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::settings_page::parts;
use scriba_shell::theme::metrics::{
    NOTICE_ICON, NOTICE_LINE_HEIGHT, NOTICE_PADDING_X, PLUGIN_BRINGS_ICON, PLUGIN_NAME_LINE,
    RADIUS_LG, SNIPPET_LINE_HEIGHT, SPACE_2P5, SPACE_3, SPACE_4, TEXT_BODY, TEXT_CAPTION,
    TEXT_SMALL,
};

/// O que um plugin alcança, ou o que não.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    selector: &'static str,
    icon: IconName,
    title: SharedString,
    text: SharedString,
}

fn line(selector: &'static str, icon: IconName, title: SharedString, text: SharedString) -> Line {
    Line {
        selector,
        icon,
        title,
        text,
    }
}

fn hosts(permissions: &BTreeSet<Permission>) -> String {
    let hosts = permissions
        .iter()
        .filter_map(|permission| match permission {
            Permission::Network(host) => Some(host.as_str()),
            _ => None,
        });
    hosts.collect::<Vec<_>>().join(", ")
}

/// Os nomes dos blocos entre aspas: soltos numa frase, parecem palavras dela.
fn quoted(blocks: &[String]) -> String {
    let blocks = blocks.iter().map(|block| format!("“{block}”"));
    blocks.collect::<Vec<_>>().join(", ")
}

fn may_read(permissions: &BTreeSet<Permission>) -> Option<Line> {
    let writes = permissions.contains(&Permission::WriteNotes);
    let reads = permissions.contains(&Permission::ReadNotes);
    if writes {
        let title = t("community.may.write");
        let text = t("community.may.write.text");
        return Some(line("plugin-may-write", IconName::Pencil, title, text));
    }
    let title = t("community.may.read");
    let text = t("community.may.read.text");
    reads.then(|| line("plugin-may-read", IconName::BookOpen, title, text))
}

/// `sent` são os blocos cujo texto pode ir junto.
fn may_connect(permissions: &BTreeSet<Permission>, sent: &[String]) -> Option<Line> {
    let hosts = hosts(permissions);
    let title = tf("community.may.connect", &[("hosts", &hosts)]);
    let text = if sent.is_empty() {
        t("community.may.connect.text")
    } else {
        tf("community.may.connect.blocks", &[("blocks", &quoted(sent))])
    };
    (!hosts.is_empty()).then(|| line("plugin-may-connect", IconName::Globe, title, text))
}

/// Tudo o que o plugin alcança, e o que não.
pub(crate) fn all(manifest: &Manifest) -> Vec<Line> {
    let permissions = &manifest.permissions;
    let notes = may_read(permissions).unwrap_or_else(|| {
        let blocks = quoted(&manifest.contributes.blocks);
        let text = if blocks.is_empty() {
            SharedString::default()
        } else {
            tf("community.no.notes.text", &[("blocks", &blocks)])
        };
        let title = t("community.no.notes");
        line("plugin-no-notes", IconName::ShieldCheck, title, text)
    });
    let only_reads = notes.selector == "plugin-may-read";
    let network = may_connect(permissions, manifest.sent_blocks()).unwrap_or_else(|| {
        let title = if only_reads {
            "community.no.change_or_network"
        } else {
            "community.no.network"
        };
        let text = t("community.no.network.text");
        line("plugin-no-network", IconName::ShieldCheck, t(title), text)
    });
    vec![notes, network]
}

/// Só o que ele passa a alcançar além do já aceito, em forma de pedido.
pub(crate) fn added(
    more: &More,
    accepted: &BTreeSet<Permission>,
    manifest: &Manifest,
) -> Vec<Line> {
    let new = &more.permissions;
    let notes = may_read(new).map(|line| {
        let title = if line.selector == "plugin-may-read" {
            "community.asks.read"
        } else if accepted.contains(&Permission::ReadNotes) {
            "community.asks.change"
        } else {
            "community.asks.write"
        };
        let title = t(title);
        Line { title, ..line }
    });
    let network = may_connect(new, manifest.sent_blocks()).map(|line| {
        let title = tf("community.asks.connect", &[("hosts", &hosts(new))]);
        Line { title, ..line }
    });
    // Com um endereço novo, a linha dele já diz todos os blocos.
    let blocks = (network.is_none() && !more.blocks.is_empty()).then(|| {
        let blocks: Vec<_> = more.blocks.iter().cloned().collect();
        let title = tf("community.asks.blocks", &[("blocks", &quoted(&blocks))]);
        let hosts = hosts(&manifest.permissions);
        let text = tf("community.asks.blocks.text", &[("hosts", &hosts)]);
        line("plugin-asks-blocks", IconName::Globe, title, text)
    });
    notes.into_iter().chain(network).chain(blocks).collect()
}

/// O aviso de quem lê as notas e usa a internet: uma coisa sem a outra não leva
/// nada para fora.
pub(crate) fn may_send(permissions: &BTreeSet<Permission>) -> Option<SharedString> {
    let hosts = hosts(permissions);
    let sends = may_read(permissions).is_some() && !hosts.is_empty();
    sends.then(|| tf("community.may.send", &[("hosts", &hosts)]))
}

/// As etiquetas da lista: o que mais importa de cada plugin, em duas palavras.
pub(crate) fn labels(permissions: &BTreeSet<Permission>, cx: &App) -> Div {
    let notes = match may_read(permissions) {
        Some(line) if line.icon == IconName::Pencil => (line.icon, t("community.label.write")),
        Some(line) => (line.icon, t("community.label.read")),
        None => (IconName::ShieldCheck, t("community.label.no_notes")),
    };
    let hosts = hosts(permissions);
    let network = (!hosts.is_empty()).then(|| (IconName::Globe, hosts.into()));
    let label = |(icon, text): (IconName, SharedString)| {
        let shown = label(icon, text, cx);
        if icon == IconName::Globe {
            shown.debug_selector(|| "community-label-network".to_owned())
        } else {
            shown
        }
    };
    div()
        .h_flex()
        .flex_wrap()
        .gap_x(zoomed(cx, NOTICE_PADDING_X))
        .children(std::iter::once(notes).chain(network).map(label))
}

pub(crate) fn label(icon: IconName, text: SharedString, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .h_flex()
        .gap(zoomed(cx, 5.))
        .text_size(zoomed(cx, TEXT_CAPTION))
        .text_color(theme.secondary_foreground)
        .child(
            Icon::new(icon)
                .size(zoomed(cx, TEXT_SMALL))
                .text_color(theme.muted_foreground),
        )
        .child(text)
}

impl Line {
    /// Uma linha de um cartão.
    pub(crate) fn draw(self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let Self {
            selector,
            icon,
            title,
            text,
        } = self;
        let icon = Icon::new(icon)
            .flex_none()
            .mt(px(2.))
            .size(zoomed(cx, PLUGIN_BRINGS_ICON))
            .text_color(theme.muted_foreground);
        let words = div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(1.))
            .text_size(zoomed(cx, TEXT_BODY))
            .line_height(zoomed(cx, PLUGIN_NAME_LINE))
            .child(title)
            .when(!text.is_empty(), |this| this.child(parts::help(text, cx)));
        div()
            .debug_selector(move || selector.to_owned())
            .h_flex()
            .items_start()
            .px(zoomed(cx, SPACE_4))
            .py(zoomed(cx, SPACE_2P5))
            .gap(zoomed(cx, SPACE_3))
            .child(icon)
            .child(words)
            .into_any_element()
    }
}

/// O meio de uma pergunta: de quem é o plugin, o que ele alcança e o risco.
pub(crate) struct Access {
    pub about: Option<SharedString>,
    pub lines: Vec<Line>,
    pub risk: Option<SharedString>,
}

impl Render for Access {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.lines.iter().cloned().map(|line| line.draw(cx));
        let lines = parts::card(lines.collect::<Vec<_>>(), cx).border_color(cx.theme().input);
        div()
            .v_flex()
            .gap(zoomed(cx, SPACE_3))
            .children(self.about.clone().map(|about| parts::caption(about, cx)))
            .child(lines)
            .children(self.risk.clone().map(|risk| warning(risk, cx)))
    }
}

fn warning(text: SharedString, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .debug_selector(|| "plugin-may-send".to_owned())
        .h_flex()
        .items_start()
        .px(zoomed(cx, NOTICE_PADDING_X))
        .py(zoomed(cx, SPACE_3))
        .gap(zoomed(cx, SPACE_3))
        .rounded(px(RADIUS_LG))
        .bg(theme.warning.opacity(0.1))
        .text_size(zoomed(cx, TEXT_BODY))
        .line_height(relative(SNIPPET_LINE_HEIGHT.max(NOTICE_LINE_HEIGHT)))
        .child(
            Icon::new(IconName::TriangleAlert)
                .flex_none()
                .mt(px(1.))
                .size(zoomed(cx, NOTICE_ICON))
                .text_color(theme.warning),
        )
        .child(div().flex_1().min_w_0().child(text))
}

#[cfg(test)]
mod tests {
    use super::{BTreeSet, Manifest, More, Permission, added, all, hosts, may_send};

    fn manifest(permissions: &[&str], blocks: &[&str]) -> Manifest {
        let manifest = serde_json::json!({
            "id": "prova", "version": "1.0.0", "api": "1.0", "name": {}, "summary": {},
            "author": "", "license": "", "repository": "",
            "permissions": permissions, "contributes": { "blocks": blocks },
        });
        serde_json::from_value(manifest).unwrap()
    }

    fn selectors(permissions: &[&str], blocks: &[&str]) -> Vec<&'static str> {
        let lines = all(&manifest(permissions, blocks));
        lines.iter().map(|line| line.selector).collect()
    }

    fn set(permissions: &[&str]) -> BTreeSet<Permission> {
        let permissions = permissions.iter();
        permissions.map(|text| text.parse().unwrap()).collect()
    }

    #[test]
    fn the_strongest_permission_is_the_one_that_shows() {
        let both = ["notes:read", "notes:write"];
        assert_eq!(
            selectors(&both, &[]),
            ["plugin-may-write", "plugin-no-network"]
        );
        assert_eq!(
            selectors(&[], &["a"]),
            ["plugin-no-notes", "plugin-no-network"]
        );
        let network = ["network:a.com", "network:b.com"];
        assert_eq!(
            selectors(&network, &["a"]),
            ["plugin-no-notes", "plugin-may-connect"]
        );
        assert_eq!(hosts(&set(&network)), "a.com, b.com");
    }

    #[test]
    fn what_is_new_reads_as_a_request() {
        let titles = |new: &[&str], accepted: &[&str]| -> Vec<String> {
            let more = More {
                permissions: set(new),
                ..More::default()
            };
            let lines = added(&more, &set(accepted), &manifest(new, &[]));
            lines.iter().map(|line| line.title.to_string()).collect()
        };
        let key = |key: &str| scriba_shell::i18n::t(key).to_string();
        assert_eq!(titles(&["notes:read"], &[]), [key("community.asks.read")]);
        assert_eq!(
            titles(&["notes:write"], &["notes:read"]),
            [key("community.asks.change")]
        );
        assert_eq!(titles(&["notes:write"], &[]), [key("community.asks.write")]);
        assert_eq!(titles(&["network:a.com"], &["notes:read"]).len(), 1);
    }

    /// O texto de um bloco com a internet já é algo que sai daqui: a linha do
    /// endereço diz, e um bloco novo é perguntado.
    #[test]
    fn blocks_that_may_be_sent_are_named() {
        let texts = |permissions: &[&str], blocks: &[&str]| -> Vec<String> {
            let lines = all(&manifest(permissions, blocks));
            lines.iter().map(|line| line.text.to_string()).collect()
        };
        let key = |key: &str| scriba_shell::i18n::t(key).to_string();
        let network = ["network:a.com"];
        let sent = key("community.may.connect.blocks");
        assert_eq!(texts(&network, &["dieta"])[1], sent);
        // Sem blocos, nada sai; de quem lê as notas, isso já está dito.
        let plain = key("community.may.connect.text");
        assert_eq!(texts(&network, &[])[1], plain);
        assert_eq!(
            texts(&["notes:read", "network:a.com"], &["dieta"])[1],
            plain
        );
        let more = More {
            blocks: ["treino".to_owned()].into(),
            ..More::default()
        };
        let lines = added(&more, &set(&network), &manifest(&network, &["treino"]));
        let selectors: Vec<_> = lines.iter().map(|line| line.selector).collect();
        assert_eq!(selectors, ["plugin-asks-blocks"]);
    }

    #[test]
    fn only_notes_with_the_internet_are_a_risk() {
        assert!(may_send(&set(&["notes:read"])).is_none());
        assert!(may_send(&set(&["network:a.com"])).is_none());
        assert!(may_send(&set(&["notes:read", "network:a.com"])).is_some());
        assert!(may_send(&set(&["notes:write", "network:a.com"])).is_some());
    }
}

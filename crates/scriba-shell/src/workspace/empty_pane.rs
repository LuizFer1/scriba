//! O painel sem nota aberta: as ações de partida, com os atalhos, e as
//! notas abertas por último.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::Zoned;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::file_kinds::file_kinds;
use super::render::shortcut;
use crate::app::zoomed;
use crate::commands::shell::Commands;
use crate::i18n::{t, tf};
use crate::keycaps::keycaps;
use crate::theme::metrics::*;

/// Quantas notas recentes a lista mostra.
const SHOWN: usize = 5;

/// Uma linha de partida: o fim do seletor dela, o ícone, o comando e o texto.
type Action = (&'static str, IconName, &'static str, &'static str);

/// As da base que vêm antes das linhas pedidas por comandos, e a que as fecha.
const FIRST: [Action; 2] = [
    ("new", IconName::FilePlus, "note.new", "cmd.note_new"),
    (
        "open",
        IconName::Search,
        "note.quick_open",
        "cmd.quick_open",
    ),
];
const LAST: Action = ("palette", IconName::Command, "palette.open", "cmd.palette");

/// As linhas do painel: as da base e, entre elas, as dos comandos que pedem uma.
fn actions(standalone: bool, cx: &App) -> Vec<Action> {
    let asked = cx
        .global::<Commands>()
        .registry
        .iter()
        .filter_map(|command| {
            let icon = command
                .on_empty_pane
                .filter(|_| !standalone || command.standalone)?;
            // `note.daily` é a linha `daily`.
            let name = command.id.rsplit('.').next()?;
            Some((name, icon, command.id, command.title_key))
        });
    FIRST.into_iter().chain(asked).chain([LAST]).collect()
}

/// Quando a nota ou o vault foi aberto, perto de `now`: hoje, ontem, o dia da semana ou a data.
pub(super) fn when(opened: i64, now: &Zoned) -> SharedString {
    let Ok(at) = jiff::Timestamp::from_second(opened) else {
        return SharedString::default();
    };
    let day = at.to_zoned(now.time_zone().clone()).date();
    let days = now.date().since(day).map_or(0, |span| span.get_days());
    match days {
        ..=0 => t("recent.today"),
        1 => t("recent.yesterday"),
        2..=6 => {
            let weekday = t(&format!(
                "calendar.weekday.{}",
                day.weekday().to_monday_one_offset()
            ));
            tf("recent.weekday", &[("weekday", &weekday)])
        }
        _ => tf(
            "recent.date",
            &[
                ("day", &format!("{:02}", day.day())),
                ("month", &format!("{:02}", day.month())),
            ],
        ),
    }
}

impl Workspace {
    /// `path` passou a ser a nota em foco: vai para o topo das recentes.
    pub(super) fn remember_opened(&self, path: &VaultPath, cx: &mut Context<Self>) {
        let now = jiff::Timestamp::now().as_second();
        self.store.update(cx, |store, cx| {
            let mut session = store.session().clone();
            session.recent.opened(path.as_str(), now);
            store.set_session(session, cx);
        });
    }

    fn render_action(
        &self,
        (name, icon, command, label): Action,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let id = SharedString::from(format!("empty-{name}"));
        let selector = id.clone();
        div()
            .id(id)
            .debug_selector(move || selector.into())
            .h_flex()
            .w_full()
            .h(zoomed(cx, EMPTY_ACTION_ROW))
            .px(zoomed(cx, SPACE_3))
            .gap(zoomed(cx, SPACE_3))
            .rounded(theme.radius)
            .text_size(zoomed(cx, TEXT_LARGE))
            .hover(|style| style.bg(theme.accent))
            .child(
                Icon::new(icon)
                    .size(zoomed(cx, 16.))
                    .text_color(theme.muted_foreground),
            )
            .child(div().flex_1().child(t(label)))
            .children(shortcut(command, cx).map(|keys| keycaps(&keys, cx)))
            .on_click(cx.listener(move |this, _, window, cx| {
                crate::commands::shell::run(this, command, window, cx)
            }))
            .into_any_element()
    }

    fn render_recent(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(fs) = self.fs(cx) else {
            return Vec::new();
        };
        let now = Zoned::now();
        let recent: Vec<(VaultPath, i64)> = self
            .store
            .read(cx)
            .session()
            .recent
            .iter()
            .filter_map(|note| Some((VaultPath::new(&note.path).ok()?, note.opened)))
            .filter(|(path, _)| fs.absolute(path).is_ok_and(|full| full.is_file()))
            .take(SHOWN)
            .collect();
        let kinds = file_kinds(cx);
        let theme = cx.theme();
        let (hover, muted) = (theme.accent, theme.muted_foreground);
        recent
            .into_iter()
            .enumerate()
            .map(|(index, (path, opened))| {
                let folder = path.parent().map(|folder| folder.to_string());
                div()
                    .id(("recent-note", index))
                    .debug_selector(move || format!("recent-note-{index}"))
                    .h_flex()
                    .w_full()
                    .h(zoomed(cx, RECENT_ROW))
                    .px(zoomed(cx, SPACE_3))
                    .gap(zoomed(cx, SPACE_2P5))
                    .rounded(theme.radius)
                    .text_size(zoomed(cx, TEXT_BODY))
                    .hover(move |style| style.bg(hover))
                    .child(
                        Icon::new(kinds.icon(&path))
                            .size(zoomed(cx, 15.))
                            .text_color(muted),
                    )
                    .child(
                        div()
                            .truncate()
                            .child(SharedString::from(kinds.listed_name(&path).to_owned())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(zoomed(cx, TEXT_SMALL))
                            .text_color(muted)
                            .children(folder.map(SharedString::from)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(zoomed(cx, TEXT_SMALL))
                            .text_color(muted)
                            .child(when(opened, &now)),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.go_to_note(&path, false, window, cx)
                    }))
                    .into_any_element()
            })
            .collect()
    }

    pub(super) fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let standalone = self.vault.read(cx).mode.is_standalone();
        let actions: Vec<AnyElement> = actions(standalone, cx)
            .into_iter()
            .map(|action| self.render_action(action, cx))
            .collect();
        let recent = self.render_recent(cx);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        div()
            .size_full()
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .child(
                div()
                    .v_flex()
                    .w(zoomed(cx, EMPTY_COLUMN_WIDTH))
                    .max_w_full()
                    .mx_auto()
                    .pt(zoomed(cx, EMPTY_COLUMN_TOP))
                    .gap(zoomed(cx, SPACE_1P5))
                    .child(
                        div()
                            .text_size(zoomed(cx, TEXT_TITLE))
                            .font_semibold()
                            .child(t("empty.title")),
                    )
                    .child(
                        div()
                            .mb(zoomed(cx, 18.))
                            .text_size(zoomed(cx, TEXT_LARGE))
                            .text_color(theme.secondary_foreground)
                            .child(t("empty.subtitle")),
                    )
                    .children(actions)
                    .when(!recent.is_empty(), |this| {
                        this.child(
                            div()
                                .pt(zoomed(cx, 22.))
                                .pb(zoomed(cx, SPACE_1))
                                .px(zoomed(cx, SPACE_3))
                                .text_caption()
                                .text_color(muted)
                                .child(t("empty.recent")),
                        )
                        .children(recent)
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::when;
    use crate::i18n::t;

    #[test]
    fn opened_dates_read_as_today_yesterday_weekday_or_date() {
        let now: jiff::Zoned = "2026-12-17T10:00[UTC]".parse().unwrap();
        let at = |text: &str| text.parse::<jiff::Timestamp>().unwrap().as_second();
        assert_eq!(when(at("2026-12-17T08:00Z"), &now), t("recent.today"));
        assert_eq!(when(at("2026-12-16T23:00Z"), &now), t("recent.yesterday"));
        let friday = when(at("2026-12-11T12:00Z"), &now);
        assert!(friday.contains(t("calendar.weekday.5").as_ref()));
        assert!(when(at("2026-11-02T12:00Z"), &now).contains("02"));
    }
}

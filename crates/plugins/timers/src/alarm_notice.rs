//! Aviso de alarme dentro da janela (P23): no canto inferior direito, acima
//! da barra de status, com as mesmas ações da notificação do sistema. Fechar
//! o aviso não dispensa o alarme, que segue no painel e no sino. O fim de uma
//! fase do pomodoro usa o mesmo aviso, sem ações, e some sozinho.
//!
//! O aviso é desenhado aqui, não pelo `Notification` do kit: o do kit só
//! mostra o ✕ sob o ponteiro e fixa título, bordas e largura.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::*;
use scriba_features::time::alarms::{Key, Snooze};

use crate::alarms;
use crate::timers_panel::{TIMERS_VIEW, text_button};
use scriba_shell::app::zoomed;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::{Handler, register_command};
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::{
    CANVAS_LINE_HEIGHT, NOTICE_GAP, NOTICE_ICON, NOTICE_INSET, NOTICE_LIFT, NOTICE_WIDTH,
    RADIUS_LG, SPACE_0P5, SPACE_1P5, SPACE_2P5, SPACE_3, SPACE_4, STATUS_BAR_HEIGHT, TEXT_CAPTION,
    TEXT_LARGE, TEXT_SMALL, TIMER_BUTTON, TIMER_SMALL_BUTTON,
};
use scriba_shell::theme::raise_notices;
use scriba_shell::views::{host, tray::show_view};
use scriba_shell::workspace::overlay::register_overlay;

/// Quanto o aviso de fim de fase fica na tela.
const PHASE_SECONDS: u64 = 6;

#[derive(Clone, Copy)]
pub(super) enum Act {
    Snooze(Snooze),
    Dismiss,
}

const ACTIONS: [(&str, &str, Act); 4] = [
    ("snooze5", "alarm.toast.snooze5", Act::Snooze(Snooze::Five)),
    ("snooze10", "alarm.toast.snooze10", Act::Snooze(Snooze::Ten)),
    (
        "snooze15",
        "alarm.toast.snooze15",
        Act::Snooze(Snooze::Fifteen),
    ),
    ("dismiss", "alarm.dismiss", Act::Dismiss),
];

/// Um aviso aberto: o de um alarme leva a chave dele; o do pomodoro, não.
#[derive(Clone)]
struct Notice {
    tag: String,
    key: Option<Key>,
    title: String,
    body: String,
}

/// Os avisos abertos, do mais antigo ao mais novo.
#[derive(Default)]
struct Open(Vec<Notice>);

impl Global for Open {}

/// Põe os avisos por cima da janela.
pub(super) fn register(cx: &mut Registrar) {
    register_overlay(cx, render);
}

/// Adiar e dispensar o primeiro alarme, e fechar os avisos.
pub(super) fn register_commands(cx: &mut Registrar) {
    let notice: [(&str, Handler); 4] = [
        ("alarm.snooze5", |_, _, cx| {
            act_on_first(Act::Snooze(Snooze::Five), cx)
        }),
        ("alarm.snooze10", |_, _, cx| {
            act_on_first(Act::Snooze(Snooze::Ten), cx)
        }),
        ("alarm.snooze15", |_, _, cx| {
            act_on_first(Act::Snooze(Snooze::Fifteen), cx)
        }),
        ("alarm.dismiss", |_, _, cx| act_on_first(Act::Dismiss, cx)),
    ];
    for (id, run) in notice {
        register_command(cx, Command::new(id, id, &[], run));
    }
    register_command(
        cx,
        Command::new(
            "alarm.close_notice",
            "alarm.cmd.close_notice",
            &["escape"],
            |_, window, cx| {
                // Sem aviso aberto, o Esc é de quem vier depois.
                if is_open(cx) {
                    close_all(window, cx);
                } else {
                    cx.propagate();
                }
            },
        ),
    );
}

/// Redesenha a janela principal depois de mudar os avisos.
fn refresh(cx: &mut App) {
    host::with_workspace(cx, |_, _, cx| cx.notify());
}

/// Muda os avisos abertos. Enquanto há um, o canto é deles, e os outros avisos
/// do Scriba sobem.
fn change(cx: &mut App, with: impl FnOnce(&mut Vec<Notice>)) {
    with(&mut cx.default_global::<Open>().0);
    raise_notices(is_open(cx), cx);
}

fn put(notice: Notice, cx: &mut App) {
    change(cx, |open| {
        open.retain(|known| known.tag != notice.tag);
        open.push(notice);
    });
    refresh(cx);
}

fn forget(tag: &str, cx: &mut App) {
    change(cx, |open| open.retain(|open| open.tag != tag));
}

/// Os timers saíram: os avisos não voltam com eles.
pub(super) fn clear(cx: &mut App) {
    change(cx, Vec::clear);
}

/// A ação de um botão pelo id (também o das notificações do sistema).
pub(super) fn act_of(id: &str) -> Option<Act> {
    ACTIONS
        .iter()
        .find(|(known, ..)| *known == id)
        .map(|(.., act)| *act)
}

/// Aplica a ação ao alarme; quem fecha os avisos é o próprio `Alarms`.
pub(super) fn act(action: Act, key: &Key, cx: &mut App) {
    let alarms = alarms::shared(cx);
    alarms.update(cx, |alarms, cx| match action {
        Act::Snooze(snooze) => alarms.snooze(key, snooze, cx),
        Act::Dismiss => alarms.dismiss(key, cx),
    });
}

/// Fecha o aviso de um alarme.
pub(super) fn close(tag: String, cx: &mut App) {
    forget(&tag, cx);
    refresh(cx);
}

/// Aplica a ação ao primeiro alarme pendente (comandos e atalhos).
pub(super) fn act_on_first(action: Act, cx: &mut App) {
    let now = host::now(cx);
    let first = alarms::shared(cx).read(cx).pending(&now).into_iter().next();
    if let Some(firing) = first {
        act(action, &firing.key, cx);
    }
}

/// Se há algum aviso na janela: sem ele, a tecla de fechar é de outro.
pub fn is_open(cx: &App) -> bool {
    cx.try_global::<Open>()
        .is_some_and(|open| !open.0.is_empty())
}

/// Fecha os avisos, sem dispensar nada.
pub(super) fn close_all(window: &mut Window, cx: &mut App) {
    change(cx, Vec::clear);
    window.refresh();
}

/// Mostra o aviso de um alarme na janela principal.
pub(super) fn show_alarm(tag: String, key: Key, title: String, body: String, cx: &mut App) {
    let key = Some(key);
    put(
        Notice {
            tag,
            key,
            title,
            body,
        },
        cx,
    );
}

/// Mostra o fim de uma fase do pomodoro, sem adiar; some depois de uns segundos.
pub(super) fn show_phase(title: String, body: String, cx: &mut App) {
    let tag = "pomodoro".to_owned();
    put(
        Notice {
            tag: tag.clone(),
            key: None,
            title,
            body,
        },
        cx,
    );
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs(PHASE_SECONDS))
            .await;
        cx.update(|cx| close(tag, cx));
    })
    .detach();
}

/// Abre os timers na janela como ela está, sem trazê-la à frente.
pub(super) fn show_alarms(cx: &mut App) {
    host::with_workspace(cx, |workspace, window, cx| {
        workspace.open_view(TIMERS_VIEW, window, cx);
    });
}

/// O começo das etiquetas das notificações do sistema: as dos alarmes, das
/// contagens e do pomodoro.
pub(super) const TAGS: &[&str] = &["alarm:", "countdown:", "pomodoro"];

/// O clique numa notificação do sistema.
pub(super) fn clicked(response: SystemNotificationResponse, cx: &mut App) {
    let key = alarms::shared(cx).read(cx).key_of(&response.tag);
    let action = response.action_id.as_deref().and_then(act_of);
    match (key, action) {
        (Some(key), Some(action)) => act(action, &key, cx),
        _ => show_view(cx, TIMERS_VIEW),
    }
}

/// Os avisos abertos, empilhados no canto inferior direito da janela.
fn render(cx: &App) -> Option<AnyElement> {
    let open = cx.try_global::<Open>().filter(|open| !open.0.is_empty())?;
    Some(
        div()
            .absolute()
            .right(zoomed(cx, NOTICE_INSET))
            .bottom(zoomed(cx, STATUS_BAR_HEIGHT + NOTICE_LIFT))
            .v_flex()
            .items_end()
            .gap(zoomed(cx, NOTICE_GAP))
            // os alarmes ficam junto ao canto, abaixo dos avisos de fase
            .children(
                open.0
                    .iter()
                    .filter(|n| n.key.is_none())
                    .map(|n| card(n, cx)),
            )
            .children(
                open.0
                    .iter()
                    .filter(|n| n.key.is_some())
                    .map(|n| card(n, cx)),
            )
            .into_any_element(),
    )
}

fn card(notice: &Notice, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (icon, color, selector) = match notice.key {
        Some(_) => (IconName::BellRing, theme.link, "alarm-notice"),
        None => (
            IconName::Clock,
            theme.secondary_foreground,
            "alarm-notice-pomodoro",
        ),
    };
    let tag = notice.tag.clone();
    let id = SharedString::from(format!("alarm-notice-close-{tag}"));
    let close = close_button(id, cx).on_click(move |_, _, cx| close(tag.clone(), cx));
    let head = div()
        .h_flex()
        .items_start()
        .gap(zoomed(cx, SPACE_2P5))
        .child(
            Icon::new(icon)
                .size(zoomed(cx, NOTICE_ICON))
                .text_color(color)
                .mt(px(SPACE_0P5)),
        )
        .child(
            div()
                .v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(SPACE_0P5))
                .child(
                    div()
                        .text_size(zoomed(cx, TEXT_LARGE))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child(notice.title.clone()),
                )
                .child(
                    div()
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(theme.secondary_foreground)
                        .child(notice.body.clone()),
                ),
        )
        .child(close);
    div()
        .id(SharedString::from(format!("notice-{}", notice.tag)))
        .debug_selector(move || selector.to_owned())
        .occlude()
        .v_flex()
        .w(zoomed(cx, NOTICE_WIDTH))
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .p(zoomed(cx, SPACE_4))
        .gap(zoomed(cx, SPACE_3))
        .rounded(px(RADIUS_LG))
        .bg(theme.popover)
        .border_1()
        .border_color(theme.input)
        .shadow_lg()
        .child(head)
        .children(notice.key.clone().map(|key| actions(key, cx)))
        .into_any_element()
}

/// "Adiar", os três botões de soneca e "Dispensar" cheio à direita.
fn actions(key: Key, cx: &App) -> Div {
    let button = |(id, label, action): (&'static str, &str, Act)| {
        let key = key.clone();
        let primary = matches!(action, Act::Dismiss);
        div()
            .debug_selector(move || format!("alarm-notice-{id}"))
            .child(
                text_button(id, t(label), primary, TIMER_BUTTON, cx)
                    .on_click(move |_, _, cx| act(action, &key, cx)),
            )
    };
    let [five, ten, fifteen, dismiss] = ACTIONS;
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_1P5))
        .child(
            div()
                .mr(px(SPACE_0P5))
                .text_size(zoomed(cx, TEXT_CAPTION))
                .text_color(cx.theme().muted_foreground)
                .child(t("alarm.snooze")),
        )
        .child(button(five))
        .child(button(ten))
        .child(button(fifteen))
        .child(div().flex_1())
        .child(button(dismiss))
}

/// O ✕ de 24 px do canto, sempre à vista.
fn close_button(id: impl Into<ElementId>, cx: &App) -> Button {
    Button::new(id)
        .ghost()
        .size(zoomed(cx, TIMER_SMALL_BUTTON))
        .px_0()
        .text_color(cx.theme().muted_foreground)
        .child(Icon::new(IconName::X).size(zoomed(cx, 14.)))
        .tooltip(t("alarm.cmd.close_notice"))
}

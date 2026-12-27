//! O tocador na nota: o botão, o nome com o tempo, a barra e a velocidade; e o
//! aviso do arquivo que não existe ou não toca.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, Side, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::{self, zoomed};
use scriba_shell::editor::EmbedFile;
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::{
    AUDIO_BAR, AUDIO_BAR_HIT, AUDIO_GAP, AUDIO_KNOB, AUDIO_LINE_HEIGHT, AUDIO_MIDDLE,
    AUDIO_NAME_GAP, AUDIO_NAME_TEXT, AUDIO_NOTICE_BUTTON, AUDIO_NOTICE_ICON, AUDIO_NOTICE_PADDING,
    AUDIO_PADDING_X, AUDIO_PADDING_Y, AUDIO_PLAY, AUDIO_PLAY_ICON, AUDIO_ROW_GAP,
    AUDIO_SPEED_HEIGHT, AUDIO_SPEED_MENU, AUDIO_SPEED_PADDING, AUDIO_SPEED_RADIUS, AUDIO_TIME_TEXT,
    RADIUS_LG, RADIUS_MD,
};

use crate::blocks::{Length, NowPlaying, Owner};
use crate::player::PlayError;

const SPEEDS: [f32; 5] = [0.75, 1., 1.25, 1.5, 2.];
/// Quanto as setas pulam na barra.
const STEP: Duration = Duration::from_secs(5);

/// Um áudio embutido, com o que se precisa para desenhá-lo.
#[derive(IntoElement)]
struct Audio {
    playing: Entity<NowPlaying>,
    owner: Owner,
    /// `None` se o arquivo não existe.
    path: Option<PathBuf>,
    name: String,
    target: String,
    interactive: bool,
}

pub(crate) fn audio(
    playing: Entity<NowPlaying>,
    owner: Owner,
    path: Option<PathBuf>,
    file: &EmbedFile,
) -> AnyElement {
    Audio {
        playing,
        owner,
        path,
        name: name(&file.target, &file.label),
        target: file.target.clone(),
        interactive: file.interactive,
    }
    .into_any_element()
}

/// O rótulo ou o nome do arquivo. O FLAC, que o Scriba grava, sem a extensão.
fn name(target: &str, label: &str) -> String {
    if !label.is_empty() {
        return label.to_owned();
    }
    let file = file_name(target);
    match file.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("flac") => stem.to_owned(),
        _ => file.to_owned(),
    }
}

fn file_name(target: &str) -> &str {
    target.rsplit('/').next().unwrap_or(target)
}

/// `m:ss`, e `h:mm:ss` a partir de uma hora.
pub(crate) fn time(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

/// O tempo de uma gravação: `02:14`, e `1:02:14` a partir de uma hora.
pub(crate) fn clock_time(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds < 3600 {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    } else {
        time(duration)
    }
}

/// `12 min 40 s`.
pub(crate) fn spelled(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, 0) => format!("{minutes} min"),
        (0, minutes, seconds) => format!("{minutes} min {seconds} s"),
        (hours, minutes, _) => format!("{hours} h {minutes} min"),
    }
}

/// `9,8 MB`, e em KB abaixo de um.
pub(crate) fn size(bytes: usize) -> String {
    let megabytes = bytes as f64 / f64::from(1 << 20);
    if megabytes < 1. {
        return format!("{} KB", bytes.div_ceil(1024));
    }
    let text = format!("{megabytes:.1} MB");
    text.replace('.', &t("settings.decimal_separator"))
}

/// Algarismos da mesma largura, para o tempo não tremer.
pub(crate) fn tabular() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

/// `1,5×`, com o separador decimal do idioma.
fn speed_label(speed: f32) -> SharedString {
    let text = format!("{speed}×");
    text.replace('.', &t("settings.decimal_separator")).into()
}

/// O que o tocador mostra agora.
#[derive(Clone, Copy)]
struct Shown {
    playing: bool,
    position: Duration,
    /// `None` enquanto é contada.
    length: Option<Duration>,
}

impl Shown {
    fn fraction(&self) -> f32 {
        let length = self.length.filter(|length| !length.is_zero());
        length.map_or(0., |length| {
            (self.position.as_secs_f32() / length.as_secs_f32()).min(1.)
        })
    }

    fn state(&self) -> &'static str {
        match (self.playing, self.position.is_zero()) {
            (true, _) => "playing",
            (false, true) => "stopped",
            (false, false) => "paused",
        }
    }
}

impl RenderOnce for Audio {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if let Some(message) = self.playing.update(cx, |playing, _| playing.take_failure()) {
            notify_failure(message, window, cx);
        }
        let Some(path) = self.path.clone() else {
            return self.missing(cx);
        };
        let length = self
            .playing
            .update(cx, |playing, cx| playing.length(&path, cx));
        let length = match length {
            Length::Broken(PlayError::File(std::io::ErrorKind::NotFound)) => {
                return self.missing(cx);
            }
            Length::Broken(_) => return self.unplayable(path, cx),
            Length::Known(length) => Some(length),
            Length::Counting => None,
        };
        let now = self.playing.read(cx).playback_of(&path);
        let shown = Shown {
            playing: now.is_some_and(|now| now.playing),
            position: now.map_or(Duration::ZERO, |now| now.position),
            // A do tocador é a do arquivo que está aberto agora.
            length: now.and_then(|now| now.duration).or(length),
        };
        self.player(&path, shown, window, cx)
    }
}

/// Fora do desenho, que não pode mexer na janela.
fn notify_failure(error: String, window: &mut Window, cx: &mut App) {
    window.defer(cx, move |window, cx| {
        let message = tf("audio.error.output", &[("error", &error)]);
        window.push_notification(Notification::error(message).title(t("error.title")), cx);
    });
}

fn card(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .w_full()
        .flex()
        // Numa coluna estreita os botões descem, em vez de cobrir o tempo.
        .flex_wrap()
        .items_center()
        .gap(zoomed(cx, AUDIO_GAP))
        .border_1()
        .border_color(theme.border)
        .rounded(px(RADIUS_LG))
        .bg(theme.sidebar)
        .font_family(theme.font_family.clone())
        .line_height(relative(AUDIO_LINE_HEIGHT))
        .cursor(CursorStyle::Arrow)
}

impl Audio {
    /// Um seletor por áudio e por estado, para os testes.
    fn selector(&self, part: &str) -> impl FnOnce() -> String + use<> {
        let (part, target) = (part.to_owned(), self.target.clone());
        move || format!("audio-{part}-{target}")
    }

    fn player(
        &self,
        path: &std::path::Path,
        shown: Shown,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let times = format!(
            "{} / {}",
            time(shown.position),
            shown.length.map_or_else(|| "–:––".to_owned(), time)
        );
        card(cx)
            .debug_selector(self.selector(shown.state()))
            .px(zoomed(cx, AUDIO_PADDING_X))
            .py(zoomed(cx, AUDIO_PADDING_Y))
            // Clicar no tocador não leva o cursor para a linha.
            .when(self.interactive, |this| {
                this.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            })
            .child(self.play_button(path, shown.playing, cx))
            .child(
                middle(cx)
                    .flex()
                    .flex_col()
                    .gap(zoomed(cx, AUDIO_ROW_GAP))
                    .child(self.title(times, cx))
                    .child(self.bar(path, shown, window, cx)),
            )
            .child(self.speed(cx))
            .into_any_element()
    }

    fn play_button(&self, path: &std::path::Path, playing: bool, cx: &App) -> Button {
        let (icon, label) = if playing {
            (IconName::Pause, "audio.pause")
        } else {
            (IconName::Play, "audio.play")
        };
        let button = Button::new("play")
            .map(|button| {
                if playing {
                    button.primary()
                } else {
                    button.secondary()
                }
            })
            .debug_selector(self.selector("play"))
            .flex_none()
            .w(zoomed(cx, AUDIO_PLAY))
            .h(zoomed(cx, AUDIO_PLAY))
            .p_0()
            .rounded(zoomed(cx, AUDIO_PLAY / 2.))
            .accessibility_label(t(label))
            .tab_stop(self.interactive)
            .child(
                Icon::new(icon)
                    .size(zoomed(cx, AUDIO_PLAY_ICON))
                    .when(!playing, |icon| icon.text_color(cx.theme().foreground)),
            );
        let (now, owner, path) = (self.playing.clone(), self.owner, path.to_owned());
        button.when(self.interactive, |button| {
            button.on_click(move |_, _, cx| {
                now.update(cx, |now, cx| now.toggle(owner, &path, cx));
            })
        })
    }

    fn title(&self, times: String, cx: &App) -> Div {
        let theme = cx.theme();
        let (name, clock) = (self.name.clone(), times.clone());
        div()
            .flex()
            .overflow_hidden()
            .items_center()
            .gap(zoomed(cx, AUDIO_NAME_GAP))
            .text_size(zoomed(cx, AUDIO_NAME_TEXT))
            .child(
                div()
                    .debug_selector(move || format!("audio-name-{name}"))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.foreground)
                    .child(self.name.clone()),
            )
            .child(
                div()
                    .debug_selector(move || format!("audio-time-{clock}"))
                    .flex_none()
                    .text_size(zoomed(cx, AUDIO_TIME_TEXT))
                    .font_features(tabular())
                    .text_color(theme.secondary_foreground)
                    .child(times),
            )
    }

    /// Clicar pula para o ponto; com o foco, as setas pulam e Espaço toca.
    fn bar(
        &self,
        path: &std::path::Path,
        shown: Shown,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (focus, bounds) = window
            .use_keyed_state("bar", cx, |_, cx| {
                let focus = cx.focus_handle().tab_stop(true);
                (focus, Rc::new(Cell::new(Bounds::<Pixels>::default())))
            })
            .read(cx)
            .clone();
        let seen = bounds.clone();
        let probe = canvas(move |area, _, _| seen.set(area), |_, _, _, _| {});
        let bar = div()
            .id("bar")
            .debug_selector(self.selector("bar"))
            .role(Role::Slider)
            .aria_label(t("audio.position"))
            .aria_numeric_value(shown.position.as_secs() as f64)
            .aria_min_numeric_value(0.)
            .when_some(shown.length, |bar, length| {
                bar.aria_max_numeric_value(length.as_secs() as f64)
            })
            .relative()
            .h(zoomed(cx, AUDIO_BAR_HIT))
            .flex()
            .items_center()
            .border_1()
            .border_color(transparent_black())
            .rounded(px(RADIUS_MD))
            .child(track(shown, cx))
            .child(probe.absolute().top_0().left_0().size_full());
        if !self.interactive {
            return bar.into_any_element();
        }
        let ring = cx.theme().ring;
        let (now, owner, file) = (self.playing.clone(), self.owner, path.to_owned());
        let seek = move |to: Duration, cx: &mut App| {
            now.update(cx, |now, cx| now.seek(owner, &file, to, cx));
        };
        let (now, file) = (self.playing.clone(), path.to_owned());
        bar.cursor_pointer()
            .track_focus(&focus)
            .focus_visible(move |style| style.border_color(ring))
            .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                let area = bounds.get();
                let Some(length) = shown.length.filter(|_| area.size.width > px(0.)) else {
                    return;
                };
                let at = (event.position.x - area.left()) / area.size.width;
                seek(length.mul_f32(at.clamp(0., 1.)), cx);
            })
            .on_key_down(move |event, _, cx| {
                let back = |at: Duration| at.saturating_sub(STEP);
                let forward = |at: Duration| (at + STEP).min(shown.length.unwrap_or(at));
                let key = event.keystroke.key.as_str();
                if !matches!(key, "left" | "right" | "space") {
                    return;
                }
                now.update(cx, |now, cx| match key {
                    "left" => now.seek_from_here(owner, &file, back, cx),
                    "right" => now.seek_from_here(owner, &file, forward, cx),
                    _ => now.toggle(owner, &file, cx),
                });
                cx.stop_propagation();
            })
            .into_any_element()
    }

    fn speed(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let speed = app::settings(cx).audio.speed;
        let button = Button::new("speed")
            .outline()
            .debug_selector(self.selector("speed"))
            .flex_none()
            .h(zoomed(cx, AUDIO_SPEED_HEIGHT))
            .px(zoomed(cx, AUDIO_SPEED_PADDING))
            .rounded(px(AUDIO_SPEED_RADIUS))
            .border_color(theme.input)
            .bg(transparent_black())
            .accessibility_label(t("audio.speed"))
            .tab_stop(self.interactive)
            .child(
                div()
                    .text_size(zoomed(cx, AUDIO_TIME_TEXT))
                    .text_color(theme.secondary_foreground)
                    .child(speed_label(speed)),
            );
        if !self.interactive {
            return button.into_any_element();
        }
        let now = self.playing.clone();
        button
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                speed_menu(menu, &now, cx)
            })
            .into_any_element()
    }

    fn missing(&self, cx: &App) -> AnyElement {
        let name = file_name(&self.target);
        notice(tf("audio.missing", &[("name", name)]), cx)
            .debug_selector(self.selector("missing"))
            .into_any_element()
    }

    fn unplayable(&self, path: PathBuf, cx: &App) -> AnyElement {
        let name = file_name(&self.target);
        let open = notice_button("open-outside", "audio.open_outside", cx)
            .on_click(move |_, _, cx| cx.open_with_system(&path));
        notice(tf("audio.unplayable", &[("name", name)]), cx)
            .debug_selector(self.selector("unplayable"))
            .when(self.interactive, |this| {
                this.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(open)
            })
            .into_any_element()
    }
}

/// O botão de um aviso.
pub(crate) fn notice_button(id: &'static str, label: &str, cx: &App) -> Button {
    let theme = cx.theme();
    Button::new(id)
        .outline()
        .debug_selector(move || id.to_owned())
        .flex_none()
        .max_w_full()
        .h(zoomed(cx, AUDIO_NOTICE_BUTTON))
        .px(zoomed(cx, AUDIO_GAP))
        .rounded(px(RADIUS_MD))
        .border_color(theme.input)
        .bg(theme.popover)
        .text_color(theme.foreground)
        .accessibility_label(t(label))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(zoomed(cx, AUDIO_NAME_TEXT))
                .child(t(label)),
        )
}

/// A linha de um arquivo que não dá para tocar.
fn notice(text: SharedString, cx: &App) -> Div {
    let theme = cx.theme();
    card(cx)
        .p(zoomed(cx, AUDIO_NOTICE_PADDING))
        .text_size(zoomed(cx, AUDIO_NAME_TEXT))
        .text_color(theme.secondary_foreground)
        .child(
            Icon::new(IconName::TriangleAlert)
                .flex_none()
                .size(zoomed(cx, AUDIO_NOTICE_ICON))
                .text_color(theme.warning),
        )
        .child(middle(cx).child(text))
}

/// O que ocupa a largura entre o ícone e o botão.
fn middle(cx: &App) -> Div {
    div()
        .flex_1()
        .flex_basis(zoomed(cx, AUDIO_MIDDLE))
        .min_w_0()
}

/// A trilha, o que já tocou e a bolinha.
fn track(shown: Shown, cx: &App) -> Div {
    let theme = cx.theme();
    let radius = zoomed(cx, AUDIO_BAR / 2.);
    let fraction = shown.fraction();
    let knob = shown.playing || !shown.position.is_zero();
    div()
        .relative()
        .w_full()
        .h(zoomed(cx, AUDIO_BAR))
        .rounded(radius)
        .bg(theme.input)
        .child(
            div()
                .h_full()
                .w(relative(fraction))
                .rounded(radius)
                .bg(theme.ring),
        )
        .when(knob, |this| {
            this.child(
                div()
                    .absolute()
                    .top(zoomed(cx, (AUDIO_BAR - AUDIO_KNOB) / 2.))
                    .left(relative(fraction))
                    .ml(zoomed(cx, -AUDIO_KNOB / 2.))
                    .size(zoomed(cx, AUDIO_KNOB))
                    .rounded(zoomed(cx, AUDIO_KNOB / 2.))
                    .bg(theme.foreground),
            )
        })
}

fn speed_menu(menu: PopupMenu, now: &Entity<NowPlaying>, cx: &App) -> PopupMenu {
    let current = app::settings(cx).audio.speed;
    let menu = menu
        .min_w(zoomed(cx, AUDIO_SPEED_MENU))
        .check_side(Side::Right);
    SPEEDS.into_iter().fold(menu, |menu, speed| {
        let now = now.clone();
        menu.item(
            PopupMenuItem::new(speed_label(speed))
                .checked(speed == current)
                .on_click(move |_, _, cx| {
                    now.update(cx, |now, cx| now.set_speed(speed, cx));
                }),
        )
    })
}

#[cfg(test)]
mod tests {
    // Sem `*`: o `test` do GPUI tomaria o lugar do padrão.
    use super::{Duration, clock_time, name, size, spelled, time};

    #[test]
    fn times_and_names_read_like_the_canvas() {
        let at = |seconds| time(Duration::from_secs(seconds));
        assert_eq!(at(0), "0:00");
        assert_eq!(at(2530), "42:10");
        assert_eq!(at(3723), "1:02:03");
        assert_eq!(name("a/Gravação 14.30.flac", ""), "Gravação 14.30");
        assert_eq!(name("Entrevista.mp3", ""), "Entrevista.mp3");
        assert_eq!(name("Entrevista.mp3", "Ana"), "Ana");
    }

    #[test]
    fn a_recording_reads_like_the_canvas() {
        let lasting = Duration::from_secs;
        assert_eq!(clock_time(lasting(134)), "02:14");
        assert_eq!(clock_time(lasting(3723)), "1:02:03");
        assert_eq!(spelled(lasting(760)), "12 min 40 s");
        assert_eq!(spelled(lasting(40)), "40 s");
        assert_eq!(spelled(lasting(600)), "10 min");
        // O separador depende do idioma em que o teste roda.
        assert_eq!(size(10_276_045).replace(',', "."), "9.8 MB");
        assert_eq!(size(2000), "2 KB");
    }
}

//! "Quem falou": ouvir um trecho de cada voz e dar nome a ela, em toda a
//! transcrição de uma vez. Dar o mesmo nome a duas junta as duas.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf, tn};
use scriba_shell::plugins::Question;
use scriba_shell::theme::metrics::{
    CHOICE_GAP, RADIUS_MD, SETTINGS_CONTROL, SPACE_1, SPACE_2P5, SPACE_3, SPEAKER_COUNT,
    SPEAKER_PLAY, SPEAKER_PLAY_ICON, SPEAKERS_HEIGHT, SPEAKERS_REST, TEXT_BODY, TEXT_SMALL,
};
use scriba_shell::ui::question::{self, button};

use super::parts::{cancel, framed};
use super::text_edit::edit;
use crate::blocks::{NowPlaying, Owner};
use crate::labels::tabular;
use crate::speeches::{Voice, clean, rename, speeches, voices};
use crate::transcribe::Request;

struct Row {
    voice: Voice,
    name: Entity<InputState>,
}

struct Names {
    request: Request,
    owner: Owner,
    playing: Entity<NowPlaying>,
    rows: Vec<Row>,
    scroll: ScrollHandle,
    _fields: Vec<Subscription>,
}

/// Pergunta os nomes de quem fala na transcrição de `request`, com a nota dela em
/// foco.
pub(crate) fn ask_names(request: Request, window: &mut Window, cx: &mut App) {
    let found = request.workspace.update(cx, |workspace, cx| {
        if workspace.active_path().as_ref() != Some(&request.note) {
            workspace.show_embed(&request.place(), &request.file, window, cx);
        }
        let from = workspace.embed_end(&request.file, request.anchor.as_ref(), cx)?;
        let text = workspace.active_text()?;
        let voices = voices(text, &speeches(text, from));
        let tab = workspace.active_tab_id()?;
        (!voices.is_empty()).then_some((voices, tab))
    });
    let Ok(Some((voices, tab))) = found else {
        return;
    };
    let owner = Owner {
        window: request.workspace.entity_id(),
        tab,
    };
    let names = cx.new(|cx| Names::new(request, owner, voices, window, cx));
    let question = Question {
        title: t("speakers.title"),
        text: t("speakers.text"),
        ok: t("speakers.save"),
        strong: None,
        other: None,
    };
    let save = {
        let names = names.clone();
        move |window: &mut Window, cx: &mut App| {
            names.update(cx, |names, cx| names.save(window, cx))
        }
    };
    let clicked = save.clone();
    let buttons = move |cx: &App| {
        let save = clicked.clone();
        let ok = button("speakers-ok", t("speakers.save"), cx)
            .primary()
            .font_semibold()
            .on_click(move |_, window, cx| {
                if save(window, cx) {
                    window.close_dialog(cx);
                }
            });
        vec![cancel("speakers-cancel", cx), ("speakers-ok", ok)]
    };
    let middle = Some(names.clone().into());
    question::ask_with("speakers", question, middle, buttons, save, window, cx);
    names.update(cx, |names, cx| names.focus_first(window, cx));
}

impl Names {
    fn new(
        request: Request,
        owner: Owner,
        voices: Vec<Voice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let playing = NowPlaying::shared(cx);
        cx.observe(&playing, |_, _, cx| cx.notify()).detach();
        // Fechado o diálogo, o trecho não continua sozinho.
        cx.on_release(|this, cx| this.playing.update(cx, NowPlaying::end_part))
            .detach();
        let mut rows = Vec::new();
        let mut fields = Vec::new();
        for (at, voice) in voices.into_iter().enumerate() {
            let name = voice.name.clone();
            let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
            fields.push(cx.subscribe(&name, move |this, _, event, cx| match event {
                InputEvent::Focus => this.scroll.scroll_to_item(at),
                InputEvent::Change => cx.notify(),
                _ => {}
            }));
            rows.push(Row { voice, name });
        }
        Self {
            request,
            owner,
            playing,
            rows,
            scroll: ScrollHandle::new(),
            _fields: fields,
        }
    }

    /// Começa no primeiro participante: "Eu" já diz quem é.
    fn focus_first(&self, window: &mut Window, cx: &mut Context<Self>) {
        let own = t("transcribe.side.own");
        let unnamed = |row: &&Row| row.voice.name != own.as_ref();
        let row = self.rows.iter().find(unnamed).or(self.rows.first());
        if let Some(row) = row {
            row.name.update(cx, |name, cx| {
                name.focus(window, cx);
                name.select_all(window, cx);
            });
        }
    }

    /// O nome de cada voz agora; um campo vazio não muda nada.
    fn typed(&self, cx: &App) -> Vec<String> {
        let name = |row: &Row| {
            let typed = clean(&row.name.read(cx).value());
            typed.unwrap_or_else(|| row.voice.name.clone())
        };
        self.rows.iter().map(name).collect()
    }

    /// Troca os nomes na nota, numa edição só. Diz se o diálogo pode fechar.
    fn save(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let old = self.rows.iter().map(|row| row.voice.name.clone());
        let names: Vec<_> = old.zip(self.typed(cx)).collect();
        let request = &self.request;
        let saved = request.workspace.update(cx, |workspace, cx| {
            let Some(from) = workspace.embed_end(&request.file, request.anchor.as_ref(), cx) else {
                return true;
            };
            let change = |text: &str| rename(text, &speeches(text, from), &names);
            edit(workspace, change, window, cx)
        });
        saved.unwrap_or(true)
    }

    fn row(&self, at: usize, row: &Row, same: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let count = tn("speakers.count", row.voice.speeches);
        let shown = format!("speakers-count-{at}-{count}");
        let field = Styled::h(Input::new(&row.name), zoomed(cx, SETTINGS_CONTROL))
            .px(zoomed(cx, SPACE_2P5))
            .rounded(px(RADIUS_MD))
            .bg(theme.background)
            .text_size(zoomed(cx, TEXT_BODY));
        let hint = same.then(|| {
            div()
                .debug_selector(move || format!("speakers-same-{at}"))
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(theme.secondary_foreground)
                .child(t("speakers.same"))
        });
        let typed = div()
            .h_flex()
            .gap(zoomed(cx, SPACE_3))
            .child(
                div()
                    .debug_selector(move || format!("speakers-name-{at}"))
                    .flex_1()
                    .min_w_0()
                    .child(field),
            )
            .child(
                div()
                    .debug_selector(move || shown)
                    .flex_none()
                    .w(zoomed(cx, SPEAKER_COUNT))
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .font_features(tabular())
                    .text_color(theme.muted_foreground)
                    .child(count),
            );
        div()
            .h_flex()
            .gap(zoomed(cx, SPACE_3))
            .px(zoomed(cx, CHOICE_GAP))
            .py(zoomed(cx, SPACE_2P5))
            .when(at > 0, |this| this.border_t_1().border_color(theme.border))
            .child(self.listen(at, &row.voice, cx))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(zoomed(cx, SPACE_1))
                    .child(typed)
                    .children(hint),
            )
    }

    /// O botão que toca a fala mais longa de `voice`.
    fn listen(&self, at: usize, voice: &Voice, cx: &mut Context<Self>) -> Button {
        let part: (Duration, Option<Duration>) = voice.sample;
        let on = self.playing.read(cx).part_of(&self.request.audio) == Some(part);
        let (icon, label, state) = match on {
            true => (IconName::Pause, t("audio.pause"), "pause"),
            false => {
                let label = tf("speakers.listen", &[("name", &voice.name)]);
                (IconName::Play, label, "play")
            }
        };
        let button = Button::new(("listen", at));
        let button = if on {
            button.primary()
        } else {
            button.secondary()
        };
        let color = cx.theme().foreground;
        button
            .debug_selector(move || format!("speakers-{state}-{at}"))
            .flex_none()
            .size(zoomed(cx, SPEAKER_PLAY))
            .p_0()
            .rounded(zoomed(cx, SPEAKER_PLAY / 2.))
            .accessibility_label(label)
            .child(
                Icon::new(icon)
                    .size(zoomed(cx, SPEAKER_PLAY_ICON))
                    .when(!on, |icon| icon.text_color(color)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let (owner, audio) = (this.owner, this.request.audio.clone());
                this.playing.update(cx, |playing, cx| match on {
                    true => playing.end_part(cx),
                    false => playing.play_part(owner, &audio, part, cx),
                });
            }))
    }
}

impl Render for Names {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // "Eu" e as oito vozes à vista. Numa janela baixa, a lista rola, e o
        // diálogo, que começa a um décimo da altura, continua inteiro.
        let room = window.viewport_size().height * 0.9 - zoomed(cx, SPEAKERS_REST);
        let height = zoomed(cx, SPEAKERS_HEIGHT).min(room);
        let typed = self.typed(cx);
        let mut rows = Vec::new();
        for (at, row) in self.rows.iter().enumerate() {
            let same = typed[..at].contains(&typed[at]);
            rows.push(self.row(at, row, same, cx));
        }
        framed(cx).child(
            div()
                .id("speakers-list")
                .max_h(height)
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .children(rows),
        )
    }
}

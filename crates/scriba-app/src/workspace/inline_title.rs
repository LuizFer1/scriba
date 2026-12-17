//! O título dentro da nota (`editor.inline_title`): um campo acima do texto
//! que mostra o nome do arquivo e o renomeia. Enter e sair do campo confirmam;
//! Esc volta ao nome atual.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use scriba_core::vault::is_forbidden_name_char;

use super::Workspace;
use super::tabs::Tab;
use crate::i18n::t;

/// Tamanho do título em relação ao texto do editor: 30 px sobre 17, como o H1.
const SCALE: f32 = 30. / 17.;
/// Altura da linha do título, em relação ao tamanho dele.
const LINE: f32 = 1.3;
/// Espaço até as propriedades, em relação ao texto do editor (14 px no de 17).
const GAP: f32 = 14. / 17.;

pub enum InlineTitleEvent {
    /// O nome digitado, diferente do atual.
    Submit(String),
}

pub struct InlineTitle {
    state: Entity<InputState>,
    stem: String,
    _subscription: Subscription,
}

impl EventEmitter<InlineTitleEvent> for InlineTitle {}

impl InlineTitle {
    pub fn new(stem: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let value = stem.to_owned();
        let state = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder(t("note.title_placeholder"));
            state.set_value(value, window, cx);
            state
        });
        let subscription =
            cx.subscribe_in(
                &state,
                window,
                |this, state, event, window, cx| match event {
                    InputEvent::Change => this.refuse_forbidden(state, window, cx),
                    InputEvent::PressEnter { .. } | InputEvent::Blur => this.submit(cx),
                    _ => {}
                },
            );
        Self {
            state,
            stem: stem.to_owned(),
            _subscription: subscription,
        }
    }

    /// O que o campo mostra agora.
    pub fn text(&self, cx: &App) -> String {
        self.state.read(cx).value().to_string()
    }

    /// Mostra o nome atual do arquivo.
    pub fn set_title(&mut self, stem: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.stem = stem.to_owned();
        self.restore(window, cx);
    }

    fn restore(&self, window: &mut Window, cx: &mut Context<Self>) {
        let stem = self.stem.clone();
        self.state.update(cx, |state, cx| {
            if state.value().as_ref() != stem {
                state.set_value(stem, window, cx);
            }
        });
    }

    /// Tira o que não pode estar num nome de arquivo, na hora de digitar. Limite
    /// conhecido: reescrever o campo leva o cursor ao fim e zera o desfazer.
    fn refuse_forbidden(
        &self,
        state: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = state.read(cx).value().to_string();
        let kept: String = value
            .chars()
            .filter(|c| !is_forbidden_name_char(*c))
            .collect();
        if kept != value {
            state.update(cx, |state, cx| state.set_value(kept, window, cx));
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let name = self.state.read(cx).value().to_string();
        if name != self.stem {
            cx.emit(InlineTitleEvent::Submit(name));
        }
    }
}

impl Render for InlineTitle {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let base = crate::app::zoomed(cx, crate::app::settings(cx).editor.font_size);
        let size = base * SCALE;
        div()
            .debug_selector(|| "inline-title".to_owned())
            .w_full()
            .mb(base * GAP)
            .text_size(size)
            .font_weight(FontWeight::SEMIBOLD)
            // O clique é do campo; o editor tomaria o foco.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.restore(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                Input::new(&self.state)
                    .appearance(false)
                    .p_0()
                    .h(size * LINE)
                    .line_height(size * LINE)
                    .text_size(size),
            )
    }
}

impl Workspace {
    /// O texto do título dentro da nota em foco.
    pub fn active_title(&self, cx: &App) -> String {
        let view = self.active_note().map(|note| note.view.read(cx));
        view.map(|view| view.title().read(cx).text(cx))
            .unwrap_or_default()
    }

    /// O título de cada aba de nota volta a ser o nome do arquivo: depois de
    /// mover ou renomear, ou de um renomear que falhou.
    pub(super) fn refresh_titles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let titles: Vec<_> = self
            .panes
            .iter()
            .filter_map(Tab::note)
            .map(|note| (note.view.clone(), note.path.stem().to_owned()))
            .collect();
        for (view, stem) in titles {
            view.update(cx, |view, cx| view.set_title(&stem, window, cx));
        }
    }

    /// O título da aba `id` foi confirmado: renomeia o arquivo.
    pub(super) fn rename_from_title(
        &mut self,
        id: u64,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self
            .tab(id)
            .and_then(Tab::note)
            .map(|note| note.path.clone())
        else {
            return;
        };
        // Também quando a pergunta de salvar adiou o renomear: o campo volta ao
        // nome atual e o blur do diálogo não confirma de novo.
        self.rename(&path, name, false, window, cx);
        self.refresh_titles(window, cx);
    }
}

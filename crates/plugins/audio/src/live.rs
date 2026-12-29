//! O som que falta enquanto se grava, do computador ou do microfone. Avisa
//! também fora do Scriba, porque quem está na reunião está em outra janela.

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::ui::notice::{card, card_button, done};
use scriba_shell::views::host;

use crate::recorder::Missing;
use crate::service::Recording;

/// As etiquetas dos avisos no sistema.
const COMPUTER: &str = "audio:computer";
const MICROPHONE: &str = "audio:microphone";

const HEAR_ALL: Action = Action {
    id: "hear-all-outputs",
    label: "audio.output.hear_all",
    run: hear_all,
};
const SOUND_SETTINGS: Action = Action {
    id: "open-sound-settings",
    label: "audio.open_settings",
    run: |_, cx| cx.open_url("ms-settings:sound"),
};

/// Os avisos na janela, um de cada por vez.
struct ComputerNotice;
struct MicrophoneNotice;

/// O botão de um aviso, igual dentro e fora do Scriba.
#[derive(Clone, Copy)]
struct Action {
    id: &'static str,
    label: &'static str,
    run: fn(&mut Window, &mut App),
}

struct Fault {
    selector: &'static str,
    tag: &'static str,
    icon: IconName,
    title: SharedString,
    text: SharedString,
    action: Option<Action>,
}

/// O que falta na gravação em andamento.
pub(crate) struct Faults {
    /// Também se grava o computador.
    meeting: bool,
    computer: Option<Missing>,
    mute: bool,
}

impl Faults {
    pub(crate) fn new(meeting: bool) -> Self {
        Self {
            meeting,
            computer: None,
            mute: false,
        }
    }

    /// Do computador falta `missing`; `None` tira o aviso. Com `all`, já se
    /// ouvem todas as saídas, e não há o que oferecer.
    pub(crate) fn computer(
        &mut self,
        missing: Option<Missing>,
        all: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.computer = missing;
        match self.computer_fault(all) {
            Some(fault) => fault.tell::<ComputerNotice>(window, cx),
            None => clear::<ComputerNotice>(COMPUTER, window, cx),
        }
        // O outro aviso diz se este lado está sendo gravado.
        if let Some(fault) = self.mute_fault() {
            fault.show::<MicrophoneNotice>(window, cx);
        }
    }

    /// O microfone está mudo, ou deixou de estar.
    pub(crate) fn microphone(&mut self, mute: bool, all: bool, window: &mut Window, cx: &mut App) {
        self.mute = mute;
        match self.mute_fault() {
            Some(fault) => fault.tell::<MicrophoneNotice>(window, cx),
            None => clear::<MicrophoneNotice>(MICROPHONE, window, cx),
        }
        if let Some(fault) = self.computer_fault(all) {
            fault.show::<ComputerNotice>(window, cx);
        }
    }

    fn computer_fault(&self, all: bool) -> Option<Fault> {
        let (title, text) = match (self.computer?, all) {
            (Missing::Lost, false) => ("audio.output.lost.title", "audio.output.lost.text"),
            (Missing::Lost, true) => ("audio.output.lost.title", "audio.output.lost.all"),
            (_, false) => ("audio.output.quiet.title", "audio.output.quiet.text"),
            (_, true) => ("audio.output.quiet.title", "audio.output.quiet.all"),
        };
        let lost = self.computer == Some(Missing::Lost);
        let other = (!lost && !self.mute).then_some("audio.mute.recorded");
        Some(Fault {
            selector: "audio-computer-warning",
            tag: COMPUTER,
            icon: IconName::VolumeOff,
            title: t(title),
            text: sentences(text, other),
            action: (!all).then_some(HEAR_ALL),
        })
    }

    fn mute_fault(&self) -> Option<Fault> {
        let text = match cfg!(windows) {
            true => "audio.mute.text",
            false => "audio.mute.text_linux",
        };
        let recorded = self.meeting && self.computer.is_none();
        self.mute.then(|| Fault {
            selector: "audio-mute",
            tag: MICROPHONE,
            icon: IconName::TriangleAlert,
            title: t("audio.mute.title"),
            text: sentences(text, recorded.then_some("audio.output.recorded")),
            // Só o Windows tem a página.
            action: cfg!(windows).then_some(SOUND_SETTINGS),
        })
    }
}

/// `text` e, se houver, a frase `more`.
fn sentences(text: &str, more: Option<&str>) -> SharedString {
    more.map_or_else(|| t(text), |more| format!("{} {}", t(text), t(more)).into())
}

impl Fault {
    /// Avisa na janela.
    fn show<Id: 'static>(&self, window: &mut Window, cx: &mut App) {
        let (title, text) = (self.title.clone(), self.text.clone());
        let color = |theme: &component::Theme| theme.warning;
        let mut notice = card(self.selector, self.icon.clone(), color, title, text, cx)
            .id::<Id>()
            .autohide(false);
        if let Some(Action { id, label, run }) = self.action {
            notice = notice.pr_0().action(move |_, _, cx| {
                // Depois do clique: dentro dele o aviso ainda está em uso.
                card_button(id, t(label), cx).on_click(move |_, window, cx| window.defer(cx, run))
            });
        }
        window.push_notification(notice, cx);
    }

    /// Avisa na janela e fora dela.
    fn tell<Id: 'static>(&self, window: &mut Window, cx: &mut App) {
        self.show::<Id>(window, cx);
        let action = self.action.map(|action| SystemNotificationAction {
            id: action.id.into(),
            label: t(action.label),
        });
        cx.show_system_notification(SystemNotification {
            tag: self.tag.into(),
            title: self.title.clone(),
            body: self.text.clone(),
            actions: action.into_iter().collect(),
        });
    }
}

fn clear<Id: 'static>(tag: &'static str, window: &mut Window, cx: &mut App) {
    window.remove_notification::<Id>(cx);
    cx.dismiss_system_notification(tag).detach();
}

/// A gravação acabou: já não falta nada.
pub(crate) fn clear_all(window: &mut Window, cx: &mut App) {
    clear::<ComputerNotice>(COMPUTER, window, cx);
    clear::<MicrophoneNotice>(MICROPHONE, window, cx);
}

fn hear_all(window: &mut Window, cx: &mut App) {
    clear::<ComputerNotice>(COMPUTER, window, cx);
    if Recording::shared(cx).update(cx, |recording, _| recording.hear_all()) {
        done(window, cx, "audio.output.hearing_all");
    }
}

pub(crate) fn register(cx: &mut Registrar) {
    host::register_notice_click(cx, &[COMPUTER, MICROPHONE], clicked);
}

/// O clique na notificação do sistema: o botão age sem trazer o Scriba.
fn clicked(response: SystemNotificationResponse, cx: &mut App) {
    let pressed = |action: &Action| response.action_id.as_deref() == Some(action.id);
    let action = [HEAR_ALL, SOUND_SETTINGS].into_iter().find(pressed);
    if let Some(Action { run, .. }) = action {
        host::with_workspace(cx, |_, window, cx| run(window, cx));
    } else {
        host::show_main_window(cx);
    }
}

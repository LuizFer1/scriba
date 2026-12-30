//! As gravações que uma queda deixou: ao abrir o vault delas, uma pergunta para
//! cada. Sem resposta, a pergunta volta na próxima abertura.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::{Rc, Weak};

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _};
use gpui_kit::*;
use jiff::Timestamp;
use scriba_core::vault::VaultPath;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::{Question, is_on};
use scriba_shell::ui::question;
use scriba_shell::ui::time::when_at_label;
use scriba_shell::views::host;

use crate::pending::{self, Pending};
use crate::service::{self, Recording, Take};
use crate::{labels, notices};

/// As que ainda falta perguntar.
type Left = VecDeque<Pending>;

/// A gravação perguntada e as que faltam, até a primeira resposta.
type Asked = RefCell<Option<(Pending, Left)>>;

/// A última pergunta aberta; o diálogo a segura enquanto está na tela.
struct OnScreen(Weak<Asked>);

impl Global for OnScreen {}

pub(crate) fn vault_changed(_: Option<&Path>, cx: &mut App) {
    // O serviço é chamado no meio da troca: a pergunta vem depois dela.
    cx.defer(offer);
}

/// Pergunta pelo que sobrou do vault aberto, no lugar da pergunta do anterior.
fn offer(cx: &mut App) {
    let left = left_behind(cx).unwrap_or_default();
    host::with_workspace(cx, |_, window, cx| {
        // A janela está em uso aqui: a pergunta abre depois.
        window.defer(cx, |window, cx| {
            withdraw(window, cx);
            ask(left, window, cx);
        });
    });
}

/// Fecha a pergunta que ainda está na tela, sem resposta.
fn withdraw(window: &mut Window, cx: &mut App) {
    let asked = cx
        .try_global::<OnScreen>()
        .and_then(|last| last.0.upgrade());
    if asked.is_some_and(|asked| asked.borrow_mut().take().is_some()) {
        window.close_dialog(cx);
    }
}

/// O que sobrou do vault aberto. A raiz vem da janela: a que o serviço recebe é
/// `None` no modo avulso, onde também se grava.
fn left_behind(cx: &App) -> Option<Left> {
    // Uma gravação em andamento está na mesma pasta, e não sobrou.
    if !is_on(cx, "audio") || !service::idle(cx) {
        return None;
    }
    let fs = host::workspace(cx)?.upgrade()?.read(cx).fs(cx)?;
    let left = pending::list(&service::folder(cx)?)
        .into_iter()
        .filter(|found| {
            found
                .target
                .as_ref()
                .is_none_or(|target| target.vault == fs.root())
        })
        .collect();
    Some(left)
}

fn ask(mut left: Left, window: &mut Window, cx: &mut App) {
    let Some(found) = left.pop_front() else {
        return;
    };
    let question = question_of(&found, cx);
    // A primeira resposta leva a gravação e as que faltam.
    let asked: Rc<Asked> = Rc::new(RefCell::new(Some((found, left))));
    cx.set_global(OnScreen(Rc::downgrade(&asked)));
    let ok = question.ok.clone();
    let buttons = {
        let asked = asked.clone();
        move |cx: &App| {
            let (delete, recover_it) = (asked.clone(), asked.clone());
            let discard = question::button("recording-discard", t("audio.recover.delete"), cx)
                .outline()
                .bg(cx.theme().popover)
                .text_color(cx.theme().danger)
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    if let Some((found, left)) = delete.borrow_mut().take() {
                        discard(&found, left, window, cx);
                    }
                });
            let recovery = question::button("recording-recover", ok.clone(), cx)
                .primary()
                .font_semibold()
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    if let Some((found, left)) = recover_it.borrow_mut().take() {
                        recover(found, left, window, cx);
                    }
                });
            vec![
                ("recording-discard", discard),
                ("recording-recover", recovery),
            ]
        }
    };
    let enter = move |window: &mut Window, cx: &mut App| {
        if let Some((found, left)) = asked.borrow_mut().take() {
            recover(found, left, window, cx);
        }
        true
    };
    question::ask("recording-ask", question, buttons, enter, window, cx);
}

fn question_of(found: &Pending, cx: &App) -> Question {
    let now = host::now(cx);
    let started = Timestamp::try_from(found.started).unwrap_or_else(|_| now.timestamp());
    let when = when_at_label(started.to_zoned(now.time_zone().clone()).datetime(), &now);
    let time = labels::spelled(found.duration);
    let note = found.target.as_ref().and_then(|target| {
        let note = VaultPath::new(&target.note).ok()?;
        Some(note.stem().to_owned())
    });
    let (when, time) = (("when", when.as_str()), ("time", time.as_str()));
    let text = match &note {
        Some(note) => tf("audio.recover.text", &[when, time, ("note", note)]),
        None => tf("audio.recover.text_unknown", &[when, time]),
    };
    Question {
        title: t("audio.recover.title"),
        text,
        ok: t("audio.recover.ok"),
        strong: note.map(SharedString::from),
        other: None,
    }
}

fn discard(found: &Pending, left: Left, window: &mut Window, cx: &mut App) {
    if let Err(error) = pending::discard(&found.wav) {
        let message = tf("error.delete", &[("error", &error.to_string())]);
        window.push_notification(Notification::error(message).title(t("error.title")), cx);
    }
    ask(left, window, cx);
}

/// Salva como uma gravação que acabou de parar, no fim da nota dela; depois vem
/// a próxima pergunta.
fn recover(found: Pending, left: Left, window: &mut Window, cx: &mut App) {
    let Some(take) = take_of(&found, window, cx) else {
        notices::fail("audio.error.save", window, cx);
        ask(left, window, cx);
        return;
    };
    let recording = Recording::shared(cx);
    let Some(saving) = recording.update(cx, |recording, cx| recording.recover(take, cx)) else {
        // Outra gravação está em andamento; esta continua guardada.
        notices::fail("audio.error.save", window, cx);
        ask(left, window, cx);
        return;
    };
    window
        .spawn(cx, async move |cx| {
            saving.await;
            let _ = cx.update(|window, cx| ask(left, window, cx));
        })
        .detach();
}

fn take_of(found: &Pending, window: &Window, cx: &App) -> Option<Take> {
    let workspace = host::workspace(cx)?.upgrade()?;
    let open = workspace.read(cx);
    let zone = host::now(cx).time_zone().clone();
    let started = Timestamp::try_from(found.started).ok()?;
    let name = service::recording_name(started.to_zoned(zone).datetime(), found.meeting);
    let vault = match &found.target {
        Some(target) => target.vault.clone(),
        None => open.fs(cx)?.root().to_owned(),
    };
    let target = found.target.as_ref();
    let note = match target.and_then(|target| VaultPath::new(&target.note).ok()) {
        Some(note) => note,
        // Sem saber para onde ia, ganha uma nota com o nome dela.
        None => VaultPath::new(&format!("{name}.md")).ok()?,
    };
    Some(Take {
        wav: found.wav.clone(),
        vault,
        mode: open.vault().read(cx).mode,
        note,
        anchor: None,
        name,
        window: window.window_handle(),
        workspace: workspace.downgrade(),
    })
}

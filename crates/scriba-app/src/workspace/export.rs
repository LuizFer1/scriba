//! A ponte da exportação: o `Host` do core sobre o vault aberto e a gravação
//! do HTML. Nenhuma lógica de HTML mora aqui.

use std::cell::{OnceCell, Ref};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::{App, AsyncWindowContext, Global, WeakEntity, Window};
use scriba_core::blocks::{BlockResult, TaskLine};
use scriba_core::vault::{ExcludedFolders, Vault, VaultPath};
use scriba_features::bases::Row;
use scriba_features::export::{Embedded, Host, ImageData, image_mime, to_html};
use scriba_features::export::{PdfError, find_browser, print_to_pdf};
use scriba_features::tasks::{Status, Task};

use super::Workspace;
use super::blocks::unavailable;
use super::file_kinds::{FileKinds, file_kinds};
use super::fs::FsError;
use super::index::IndexData;
use super::linking::embed_source;
use crate::app;
use crate::i18n::{t, tf};
use crate::theme;
use crate::ui::notice::notice;
use crate::views::base::blocks as base_blocks;
use crate::views::task_blocks::{self, TaskOutcome};
use crate::views::task_panel::labels::group_title;
use crate::views::{query_blocks, task_facts};

/// Responde ao core com o vault de agora; cada bloco sai como o editor o mostraria.
struct NoteExportHost<'a> {
    data: Ref<'a, IndexData>,
    vault: &'a Vault,
    kinds: FileKinds,
    ready: bool,
    excluded: ExcludedFolders,
    /// `None` antes da primeira leitura das tarefas.
    tasks: Option<Vec<Task>>,
    rows: OnceCell<Vec<Row>>,
}

impl NoteExportHost<'_> {
    fn query(&self, body: &str) -> BlockResult {
        query_blocks::export(&self.data.search, body, &self.excluded)
    }

    fn tasks(&self, tasks: &[Task], body: &str) -> BlockResult {
        let outcome = task_blocks::run(tasks, body, task_blocks::today());
        BlockResult::Tasks(task_groups(outcome))
    }

    fn base(&self, body: &str) -> BlockResult {
        let rows = self.rows.get_or_init(|| base_blocks::rows(&self.data));
        base_blocks::export(rows, body)
    }
}

fn task_groups(outcome: TaskOutcome) -> Vec<(Option<String>, Vec<TaskLine>)> {
    let line = |task: Task| TaskLine {
        done: task.status == Status::Done,
        text: task.description,
    };
    let groups = outcome.groups.into_iter();
    groups
        .map(|group| {
            let title = group.key.as_ref().map(|key| group_title(key).to_string());
            (title, group.tasks.into_iter().map(line).collect())
        })
        .collect()
}

impl Host for NoteExportHost<'_> {
    fn embed(&self, target: &str, from: &VaultPath) -> Option<Embedded> {
        let source = embed_source(&self.data, self.vault, &self.kinds, from, target)?;
        Some(Embedded {
            text: source.text,
            origin: source.origin,
        })
    }

    fn image(&self, target: &str, from: &VaultPath) -> Option<ImageData> {
        let path = self.data.resolve_any(from, target)?;
        let mime = image_mime(path.as_str())?;
        let bytes = std::fs::read(self.vault.absolute_path(&path).ok()?).ok()?;
        Some(ImageData {
            mime: mime.to_owned(),
            bytes,
        })
    }

    fn block(&self, language: &str, body: &str) -> Option<BlockResult> {
        let answer = match language {
            "query" => self.ready.then(|| self.query(body)),
            "tasks" => self.tasks.as_deref().map(|tasks| self.tasks(tasks, body)),
            "base" => self.ready.then(|| self.base(body)),
            _ => return None,
        };
        Some(answer.unwrap_or_else(unavailable))
    }
}

impl Workspace {
    /// Grava em `dest`, e só lá, o HTML da nota com o texto da aba (mesmo não
    /// salvo) e os blocos como estão agora.
    pub fn export_html_to(&self, note: &VaultPath, dest: &Path, cx: &App) -> Result<(), FsError> {
        let source = self.read_note(note, cx)?;
        let fs = self.fs(cx).ok_or(FsError::NotFound)?;
        let index = self.index.read(cx);
        let config = self.store.read(cx).config();
        let host = NoteExportHost {
            data: index.data(),
            vault: fs.vault(),
            kinds: file_kinds(cx),
            ready: index.is_ready(),
            excluded: ExcludedFolders::new(&config.excluded_folders),
            tasks: task_facts::ready_tasks(cx),
            rows: OnceCell::new(),
        };
        let mut options = app::settings(cx).export.options(note.stem());
        options.tokens = theme::light_tokens(cx);
        let html = to_html(&source, note, &options, &host);
        std::fs::write(dest, html).map_err(|error| {
            eprintln!("scriba: {error}");
            FsError::Io
        })
    }
}

/// O navegador que imprime o PDF, injetável: sem ele no `App`, vale o do sistema.
pub struct PdfBrowser(pub Option<PathBuf>);

impl Global for PdfBrowser {}

pub(super) fn pdf_browser(cx: &App) -> Option<PathBuf> {
    match cx.try_global::<PdfBrowser>() {
        Some(browser) => browser.0.clone(),
        None => find_browser(|name| std::env::var_os(name), |path| path.is_file()),
    }
}

const PDF_TIMEOUT: Duration = Duration::from_secs(60);

fn pdf_error_key(error: &PdfError) -> &'static str {
    match error {
        PdfError::NoBrowser => "export.pdf_no_browser",
        PdfError::Timeout => "export.pdf_timeout",
        PdfError::Failed(_) | PdfError::Io(_) => "export.pdf_failed",
    }
}

/// Um aviso de erro dentro da janela.
pub(super) fn notice_error(window: &mut Window, cx: &mut App, message: &str) {
    window.push_notification(
        Notification::error(message.to_owned()).title(t("error.title")),
        cx,
    );
}

/// Grava o HTML numa pasta temporária fora do vault, imprime em `dest` e apaga a pasta.
pub(super) async fn export_pdf(
    this: WeakEntity<Workspace>,
    note: &VaultPath,
    dest: &Path,
    browser: PathBuf,
    cx: &mut AsyncWindowContext,
) {
    let folder = std::env::temp_dir().join(format!("scriba-export-{}", std::process::id()));
    let html = folder.join("nota.html");
    let written = std::fs::create_dir_all(&folder).is_ok()
        && cx
            .update(|_, cx| this.read_with(cx, |this, cx| this.export_html_to(note, &html, cx)))
            .is_ok_and(|result| matches!(result, Ok(Ok(()))));
    let result = if written {
        let (html, pdf) = (html.clone(), dest.to_owned());
        let print = cx
            .background_executor()
            .spawn(async move { print_to_pdf(&browser, &html, &pdf, PDF_TIMEOUT) });
        print.await
    } else {
        Err(PdfError::Io(std::io::ErrorKind::Other.into()))
    };
    let _ = std::fs::remove_dir_all(&folder);
    cx.update(|window, cx| match result {
        Ok(()) => notice(window, cx, "export.pdf_done"),
        Err(error) => {
            eprintln!("scriba: {error:?}");
            let message = tf(pdf_error_key(&error), &[("error", &format!("{error:?}"))]);
            notice_error(window, cx, &message);
        }
    })
    .ok();
}

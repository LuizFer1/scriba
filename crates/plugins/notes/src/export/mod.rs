//! Exportação da nota para HTML e PDF: o `Host` do core sobre o vault aberto e
//! a gravação do arquivo. Nenhuma lógica de HTML mora aqui; o resultado de cada
//! bloco vem de quem o desenha.

mod dialog;
mod options;

use std::cell::Ref;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::{App, AsyncWindowContext, Global, Task, WeakEntity, Window};
use scriba_core::blocks::BlockResult;
use scriba_core::vault::{Vault, VaultPath};
use scriba_features::export::{Document, Embedded, Host, ImageData, image_mime, to_html};
use scriba_features::export::{PdfError, find_browser, print_to_pdf};

use dialog::{ExportFormat, open_dialog};
use scriba_shell::app;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command_after;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar};
use scriba_shell::theme;
use scriba_shell::ui::notice::notice;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::blocks::BlockExporter;
use scriba_shell::workspace::file_kinds::{FileKinds, file_kinds};
use scriba_shell::workspace::fs::FsError;
use scriba_shell::workspace::index::IndexData;
use scriba_shell::workspace::linking::embed_source;

pub const PLUGIN: Plugin = Plugin {
    id: "export",
    profile: Profile::Notes,
    locales: crate::LOCALES,
    register,
    about: Some(About {
        icon: IconName::FileDown,
        group: Group::Outside,
        order: 1,
        brings: &[
            Brings {
                icon: IconName::Terminal,
                key: "plugin.export.html",
                command: Some("note.export_html"),
            },
            Brings {
                icon: IconName::Terminal,
                key: "plugin.export.pdf",
                command: Some("note.export_pdf"),
            },
        ],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

/// Depois de "copiar caminho", na ordem da paleta e dos atalhos.
fn register(cx: &mut Registrar) {
    register_command_after(
        cx,
        "note.copy_path",
        Command {
            in_note_menu: true,
            ..Command::new(
                "note.export_html",
                "cmd.note_export_html",
                &[],
                |workspace, window, cx| open_dialog(workspace, ExportFormat::Html, window, cx),
            )
        },
    );
    register_command_after(
        cx,
        "note.export_html",
        Command {
            in_note_menu: true,
            ..Command::new(
                "note.export_pdf",
                "cmd.note_export_pdf",
                &[],
                |workspace, window, cx| open_dialog(workspace, ExportFormat::Pdf, window, cx),
            )
        },
    );
}

/// Responde ao core com o vault de agora; cada bloco sai como o editor o mostraria.
struct NoteExportHost<'a> {
    data: Ref<'a, IndexData>,
    vault: &'a Vault,
    kinds: FileKinds,
    exporters: HashMap<&'static str, BlockExporter<'a>>,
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

    fn block(&self, language: &str, body: &str, from: &VaultPath) -> Option<BlockResult> {
        self.exporters.get(language).map(|run| run(body, from))
    }
}

/// O HTML da nota com o texto da aba (mesmo não salvo) e os blocos como estão
/// agora.
fn document(workspace: &Workspace, note: &VaultPath, cx: &App) -> Result<Document, FsError> {
    let source = workspace.read_note(note, cx)?;
    let fs = workspace.fs(cx).ok_or(FsError::NotFound)?;
    let host = NoteExportHost {
        data: workspace.index().read(cx).data(),
        vault: fs.vault(),
        kinds: file_kinds(cx),
        exporters: workspace.block_exporters(cx),
    };
    let mut options = options::options(&app::settings(cx).export, note.stem());
    options.tokens = theme::light_tokens(cx);
    Ok(to_html(&source, note, &options, &host))
}

/// Grava em `dest`, e só lá, o HTML da nota de agora. Os blocos demorados e a
/// gravação ficam fora da thread da interface.
pub fn html_to(
    workspace: &Workspace,
    note: &VaultPath,
    dest: &Path,
    cx: &App,
) -> Task<Result<(), FsError>> {
    let document = document(workspace, note, cx);
    let dest = dest.to_owned();
    cx.background_executor().spawn(async move {
        std::fs::write(dest, document?.finish()).map_err(|error| {
            eprintln!("scriba: {error}");
            FsError::Io
        })
    })
}

/// O navegador que imprime o PDF, injetável: sem ele no `App`, vale o do sistema.
pub struct PdfBrowser(pub Option<PathBuf>);

impl Global for PdfBrowser {}

fn pdf_browser(cx: &App) -> Option<PathBuf> {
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
fn notice_error(window: &mut Window, cx: &mut App, message: &str) {
    window.push_notification(
        Notification::error(message.to_owned()).title(t("error.title")),
        cx,
    );
}

/// Uma pasta temporária por exportação: duas ao mesmo tempo não se misturam.
fn temp_folder() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("scriba-export-{}-{number}", std::process::id()))
}

/// Grava o HTML numa pasta temporária fora do vault, imprime em `dest` e apaga a pasta.
async fn export_pdf(
    this: WeakEntity<Workspace>,
    note: &VaultPath,
    dest: &Path,
    browser: PathBuf,
    cx: &mut AsyncWindowContext,
) {
    let folder = temp_folder();
    let html = folder.join("nota.html");
    let written = std::fs::create_dir_all(&folder).is_ok()
        && match this.read_with(cx, |this, cx| html_to(this, note, &html, cx)) {
            Ok(writing) => writing.await.is_ok(),
            Err(_) => false,
        };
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

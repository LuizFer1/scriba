//! PDF por um navegador instalado, sem interface: Edge ou Chrome no Windows, Chromium no Linux.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum PdfError {
    NoBrowser,
    Failed(std::process::ExitStatus),
    Timeout,
    Io(std::io::Error),
}

impl From<std::io::Error> for PdfError {
    fn from(error: std::io::Error) -> Self {
        PdfError::Io(error)
    }
}

/// Primeiro navegador que existe; `env` lê variáveis e `exists` testa um caminho.
pub fn find_browser(
    env: impl Fn(&str) -> Option<OsString>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    candidates(&env).into_iter().find(|path| exists(path))
}

#[cfg(windows)]
fn candidates(env: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = ["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"]
        .iter()
        .filter_map(|name| env(name).map(PathBuf::from))
        .collect();
    let apps = [
        ["Microsoft", "Edge", "Application", "msedge.exe"],
        ["Google", "Chrome", "Application", "chrome.exe"],
    ];
    apps.iter()
        .flat_map(|app| {
            roots
                .iter()
                .map(|root| root.join(app.iter().collect::<PathBuf>()))
        })
        .collect()
}

#[cfg(not(windows))]
fn candidates(env: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let names = [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "microsoft-edge",
    ];
    let path = env("PATH").unwrap_or_default();
    names
        .iter()
        .flat_map(|name| std::env::split_paths(&path).map(move |dir| dir.join(name)))
        .collect()
}

/// Argumentos do navegador para imprimir `html` em `pdf` com um perfil temporário.
pub fn print_args(html: &Path, pdf: &Path, profile: &Path) -> Vec<OsString> {
    let mut user_dir = OsString::from("--user-data-dir=");
    user_dir.push(profile);
    let mut output = OsString::from("--print-to-pdf=");
    output.push(pdf);
    vec![
        "--headless".into(),
        "--disable-gpu".into(),
        "--no-pdf-header-footer".into(),
        user_dir,
        output,
        file_url(html).into(),
    ]
}

fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    if !text.starts_with('/') {
        url.push('/');
    }
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                url.push(byte as char)
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

/// Imprime `html` em `pdf`; mata o navegador se passar de `timeout`.
pub fn print_to_pdf(
    browser: &Path,
    html: &Path,
    pdf: &Path,
    timeout: Duration,
) -> Result<(), PdfError> {
    let profile = std::env::temp_dir().join(format!("scriba-pdf-{}", std::process::id()));
    let result = run(browser, &print_args(html, pdf, &profile), timeout);
    let _ = std::fs::remove_dir_all(&profile);
    result?;
    match std::fs::metadata(pdf) {
        Ok(meta) if meta.len() > 0 => Ok(()),
        Ok(_) => Err(PdfError::Io(std::io::ErrorKind::UnexpectedEof.into())),
        Err(error) => Err(error.into()),
    }
}

fn run(browser: &Path, args: &[OsString], timeout: Duration) -> Result<(), PdfError> {
    let mut child = Command::new(browser).args(args).spawn()?;
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(PdfError::Failed(status))
            };
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PdfError::Timeout);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

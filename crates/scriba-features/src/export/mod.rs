//! Exportação de uma nota: o HTML básico, sem frontmatter nem comentários.

mod callouts;
mod css;
mod data_uri;
mod embed;
mod html;
mod pdf;
mod properties;
mod results;
#[cfg(test)]
mod tests;

pub use css::{PageSetup, Paper};
pub use data_uri::image_mime;
pub use pdf::{PdfError, find_browser, print_args, print_to_pdf};

use std::cell::RefCell;

use scriba_core::blocks::{BlockResult, Later};
use scriba_core::vault::VaultPath;

/// O lugar de um bloco demorado no documento. O texto da nota sai escapado, e
/// não pode conter esta marca.
const LATER: &str = "<!--scriba:later-->";

/// Escolhas de uma exportação.
#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    /// Título do documento; vira `<title>` e `<h1>`.
    pub title: Option<String>,
    pub include_frontmatter: bool,
    /// Cores do tema claro como `(nome, #rrggbb)`; viram `--nome` no CSS.
    pub tokens: Vec<(String, String)>,
    pub page: PageSetup,
}

/// Trecho de uma nota para um embed, já recortado pela seção ou pelo bloco.
#[derive(Debug, Clone)]
pub struct Embedded {
    pub text: String,
    /// Nota de onde veio; serve para achar ciclos e resolver os links do trecho.
    pub origin: Option<VaultPath>,
}

/// Bytes de uma imagem; `mime` deve vir de `image_mime`, pois entra no `src`.
#[derive(Debug, Clone)]
pub struct ImageData {
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// O que só quem abriu o vault sabe. Sem resposta, o trecho sai como texto.
pub trait Host {
    /// O que `![[target]]` mostra, visto de `from`.
    fn embed(&self, _target: &str, _from: &VaultPath) -> Option<Embedded> {
        None
    }

    /// Os bytes da imagem `target` (já decodificado de `%20`), vista de `from`.
    fn image(&self, _target: &str, _from: &VaultPath) -> Option<ImageData> {
        None
    }

    /// O resultado do bloco de código `language` da nota `from`; sem resposta,
    /// sai como código.
    fn block(&self, _language: &str, _body: &str, _from: &VaultPath) -> Option<BlockResult> {
        None
    }
}

/// Um documento HTML à espera dos blocos demorados.
pub struct Document {
    html: String,
    later: Vec<Later>,
}

impl Document {
    /// O texto inteiro. Calcula o que falta, e por isso pode demorar.
    pub fn finish(self) -> String {
        let mut parts = self.html.split(LATER);
        let mut out = parts.next().unwrap_or_default().to_owned();
        for (run, after) in self.later.into_iter().zip(parts) {
            out.push_str(&results::render(run()));
            out.push_str(after);
        }
        out
    }
}

/// Documento HTML inteiro da nota `from`.
pub fn to_html(
    source: &str,
    from: &VaultPath,
    options: &ExportOptions,
    host: &dyn Host,
) -> Document {
    let title = options.title.as_deref().map(html::escape);
    let mut out = String::from("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str(&format!(
        "<title>{}</title>\n<style>\n{}</style>\n</head>\n<body>\n",
        title.as_deref().unwrap_or_default(),
        css::stylesheet(&options.tokens, &options.page)
    ));
    if let Some(title) = &title {
        out.push_str(&format!("<h1>{title}</h1>\n"));
    }
    if options.include_frontmatter {
        out.push_str(&properties::table(source));
    }
    let later = RefCell::default();
    let scope = embed::Scope::root(host, from, &later);
    out.push_str(&html::body(source, &scope));
    out.push_str("</body>\n</html>\n");
    Document {
        html: out,
        later: later.into_inner(),
    }
}

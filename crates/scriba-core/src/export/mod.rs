//! Exportação de uma nota: o HTML básico, sem frontmatter nem comentários.

mod callouts;
mod html;
mod properties;
#[cfg(test)]
mod tests;

/// Escolhas de uma exportação.
#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    /// Título do documento; vira `<title>` e `<h1>`.
    pub title: Option<String>,
    pub include_frontmatter: bool,
}

/// O que só quem abriu o vault sabe. Sem resposta, o trecho sai como está.
pub trait Host {
    /// HTML do conteúdo de um embed (`![[nota]]`).
    fn embed_html(&self, _target: &str) -> Option<String> {
        None
    }

    /// Endereço embutido de uma imagem da nota.
    fn image_src(&self, _src: &str) -> Option<String> {
        None
    }
}

/// Documento HTML inteiro da nota.
pub fn to_html(source: &str, options: &ExportOptions, _host: &dyn Host) -> String {
    let title = options.title.as_deref().map(html::escape);
    let mut out = String::from("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str(&format!(
        "<title>{}</title>\n</head>\n<body>\n",
        title.as_deref().unwrap_or_default()
    ));
    if let Some(title) = &title {
        out.push_str(&format!("<h1>{title}</h1>\n"));
    }
    if options.include_frontmatter {
        out.push_str(&properties::table(source));
    }
    out.push_str(&html::body(source));
    out.push_str("</body>\n</html>\n");
    out
}

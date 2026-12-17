//! O CSS embutido no documento: sem fonte nem recurso externo.

use std::fmt::Write;

/// Tamanho do papel da página impressa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

/// Página do PDF: papel, margem e numeração.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageSetup {
    pub paper: Paper,
    pub margin_mm: u32,
    pub page_numbers: bool,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            margin_mm: 20,
            page_numbers: false,
        }
    }
}

const BODY: &str = "\
body { font-family: system-ui, -apple-system, \"Segoe UI\", Roboto, \"Helvetica Neue\", Arial, sans-serif; \
line-height: 1.6; color: var(--foreground, #1f2328); background: var(--background, #ffffff); max-width: 48rem; margin: 0 auto; }
h1, h2, h3, h4, h5, h6 { line-height: 1.25; }
a { color: var(--link, #0b57d0); }
mark { background: var(--highlight, #fff1a1); color: inherit; }
code, pre { font-family: ui-monospace, SFMono-Regular, Consolas, \"Liberation Mono\", monospace; font-size: 0.9em; }
pre { padding: 0.75em 1em; overflow-x: auto; background: var(--muted, #f3f4f6); border-radius: 4px; }
code { background: var(--muted, #f3f4f6); padding: 0.1em 0.3em; border-radius: 3px; }
pre code { padding: 0; background: none; }
img { max-width: 100%; }
table { border-collapse: collapse; margin: 1em 0; }
th, td { border: 1px solid var(--border, #d0d7de); padding: 0.35em 0.7em; text-align: left; }
th { background: var(--muted, #f3f4f6); }
blockquote { margin: 1em 0; padding-left: 1em; border-left: 3px solid var(--border, #d0d7de); }
.callout { --c: var(--callout-info, #0b57d0); margin: 1em 0; padding: 0.5em 1em; border-left: 4px solid var(--c); background: var(--muted, #f3f4f6); }
.callout-title { font-weight: 600; color: var(--c); }
.callout-tip, .callout-success { --c: var(--callout-success, #1a7f37); }
.callout-warning, .callout-question { --c: var(--callout-warning, #9a6700); }
.callout-danger, .callout-failure, .callout-bug { --c: var(--callout-danger, #cf222e); }
.callout-quote, .callout-abstract, .callout-example { --c: var(--callout-muted, #6e7781); }
.embed { margin: 1em 0; padding: 0 1em; border-left: 3px solid var(--border, #d0d7de); }
.embed-limit { color: var(--muted-foreground, #6e7781); font-style: italic; }
.properties { font-size: 0.9em; }
.properties th { width: 1%; white-space: nowrap; }
.unavailable { color: var(--muted-foreground, #6e7781); font-style: italic; }
";

/// Folha de estilo; `tokens` são `(nome, #rrggbb)` do tema claro, e o que não
/// for uma cor válida é ignorado.
pub(super) fn stylesheet(tokens: &[(String, String)], page: &PageSetup) -> String {
    let mut out = String::from(":root {");
    for (name, value) in tokens
        .iter()
        .filter(|(n, v)| valid_name(n) && valid_color(v))
    {
        let _ = write!(out, " --{name}: {value};");
    }
    out.push_str(" }\n");
    out.push_str(&at_page(page));
    out.push_str(BODY);
    out
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn valid_color(value: &str) -> bool {
    value
        .strip_prefix('#')
        .is_some_and(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn at_page(page: &PageSetup) -> String {
    let size = match page.paper {
        Paper::A4 => "A4",
        Paper::Letter => "Letter",
    };
    let numbers = if page.page_numbers {
        " @bottom-center { content: counter(page); }"
    } else {
        ""
    };
    format!(
        "@page {{ size: {size}; margin: {}mm;{numbers} }}\n",
        page.margin_mm
    )
}

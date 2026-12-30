//! O CSS embutido no documento: sem fonte nem recurso externo.

use std::fmt::Write;

use scriba_core::preview::CalloutKind;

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
            paper: Paper::default(),
            margin_mm: 20,
            page_numbers: false,
        }
    }
}

const BODY: &str = "\
body { font-family: system-ui, -apple-system, \"Segoe UI\", Roboto, \"Helvetica Neue\", Arial, sans-serif; \
line-height: 1.6; color: var(--foreground, #1f2328); background: var(--background, #ffffff); max-width: 48rem; margin: 0 auto; padding: 0 1rem; }
h1, h2, h3, h4, h5, h6 { line-height: 1.25; color: var(--heading, inherit); }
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
.callout { --c: var(--callout_note, #0b57d0); margin: 1em 0; padding: 0.5em 1em; border-left: 4px solid var(--c); background: var(--muted, #f3f4f6); }
.callout-title { font-weight: 600; color: var(--c); }
.embed { margin: 1em 0; padding: 0 1em; border-left: 3px solid var(--border, #d0d7de); }
.embed-limit { color: var(--foreground, #1f2328); opacity: 0.7; font-style: italic; }
.properties { font-size: 0.9em; }
.properties th { width: 1%; white-space: nowrap; }
.muted { opacity: 0.7; }
.error { color: var(--callout_danger, #cf222e); }
.unavailable { color: var(--foreground, #1f2328); opacity: 0.7; font-style: italic; }
.drawing { margin: 1em 0; }
.drawing svg { max-width: 100%; height: auto; }
";

/// Um desenho não se parte entre duas páginas, nem deixa o título dele para trás.
const PRINT: &str = "\
@media print { body { max-width: none; padding: 0; } .drawing { break-inside: avoid; } \
h1, h2, h3, h4, h5, h6 { break-after: avoid; } }
";

fn callout_rules() -> String {
    let mut out = String::new();
    for kind in CalloutKind::ALL {
        let name = kind.name();
        let fallback = match kind {
            CalloutKind::Note | CalloutKind::Info | CalloutKind::Todo => "#0b57d0",
            CalloutKind::Tip | CalloutKind::Success => "#1a7f37",
            CalloutKind::Warning | CalloutKind::Question => "#9a6700",
            CalloutKind::Danger | CalloutKind::Failure | CalloutKind::Bug => "#cf222e",
            CalloutKind::Abstract | CalloutKind::Example | CalloutKind::Quote => "#6e7781",
        };
        let _ = writeln!(
            out,
            ".callout-{name} {{ --c: var(--callout_{name}, {fallback}); }}"
        );
    }
    out
}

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
    out.push_str(&callout_rules());
    out.push_str(PRINT);
    out
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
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

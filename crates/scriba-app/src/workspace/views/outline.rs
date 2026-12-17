//! Os títulos da nota em foco; clicar leva até lá.

use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::{empty_state, row};
use crate::i18n::t;
use crate::workspace::Workspace;
use crate::workspace::panels::PanelContext;
use gpui_kit::assets::IconName;
use scriba_core::links::heading;

#[derive(Debug, PartialEq, Eq)]
struct Title {
    level: usize,
    text: String,
    /// Onde a linha começa.
    at: usize,
}

/// O texto de um título sem a marcação mais comum.
fn plain(title: &str) -> String {
    let mut out = String::new();
    let mut rest = title;
    while let Some(open) = rest.find("[[") {
        let Some(close) = rest[open..].find("]]") else {
            break;
        };
        out.push_str(&rest[..open]);
        let inside = &rest[open + 2..open + close];
        out.push_str(inside.rsplit('|').next().unwrap_or(inside));
        rest = &rest[open + close + 2..];
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace('`', "")
}

/// Títulos fora de blocos de código e do frontmatter.
fn titles(content: &str) -> Vec<Title> {
    let mut found = Vec::new();
    let mut at = 0;
    let mut fence: Option<&str> = None;
    let mut frontmatter = false;
    for (number, line) in content.split_inclusive('\n').enumerate() {
        let start = at;
        at += line.len();
        let text = line.trim_end_matches(['\n', '\r']);
        if number == 0 && text.trim_end() == "---" {
            frontmatter = true;
            continue;
        }
        if frontmatter {
            frontmatter = !matches!(text.trim_end(), "---" | "...");
            continue;
        }
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|marker| text.trim_start().starts_with(marker));
        match (fence, marker) {
            (None, Some(open)) => fence = Some(open),
            (Some(open), Some(close)) if open == close => fence = None,
            (None, None) => {
                if let Some((level, title)) = heading(text) {
                    found.push(Title {
                        level,
                        text: plain(title),
                        at: start,
                    });
                }
            }
            _ => {}
        }
    }
    found
}

pub(crate) struct Outline {
    workspace: WeakEntity<Workspace>,
    note: Option<VaultPath>,
    titles: Vec<Title>,
    _subscription: Option<Subscription>,
}

impl Outline {
    pub fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // A janela avisa a cada mudança de aba ou de texto.
        let subscription = context
            .workspace
            .upgrade()
            .map(|workspace| cx.observe(&workspace, |this, _, cx| this.refresh(cx)));
        // A janela está ocupada construindo esta vista: ler depois.
        cx.defer_in(window, |this, _, cx| this.refresh(cx));
        Self {
            workspace: context.workspace.clone(),
            note: None,
            titles: Vec::new(),
            _subscription: subscription,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let (note, found) = workspace.read_with(cx, |workspace, _| {
            let found = workspace.active_text().map(titles).unwrap_or_default();
            (workspace.active_path(), found)
        });
        if (&note, &found) != (&self.note, &self.titles) {
            (self.note, self.titles) = (note, found);
            cx.notify();
        }
    }
}

impl Render for Outline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = self
            .titles
            .iter()
            .enumerate()
            .map(|(index, title)| {
                let at = title.at;
                row(("title", index), cx)
                    .child(
                        div()
                            .pl(px(12. * title.level.saturating_sub(1) as f32))
                            .truncate()
                            .child(SharedString::from(title.text.clone())),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.workspace
                            .update(cx, |workspace, cx| {
                                workspace.reveal_in_active(at..at, window, cx)
                            })
                            .ok();
                    }))
                    .into_any_element()
            })
            .collect();
        let empty = rows.is_empty();
        div()
            .id("outline")
            .v_flex()
            .size_full()
            .overflow_y_scroll()
            .px_1()
            .py_1()
            .when(empty, |this| {
                this.child(empty_state(
                    IconName::ListTree,
                    t("outline.empty.title"),
                    t("outline.empty.text"),
                    None,
                    cx,
                ))
            })
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::titles;

    #[test]
    fn code_blocks_and_frontmatter_have_no_titles() {
        let text = "---\n# não\n---\n# A **b**\n```\n# não\n```\ntexto #tag\n### [[x|C]]\n";
        let titles = titles(text);
        let found: Vec<(usize, &str)> = titles
            .iter()
            .map(|title| (title.level, title.text.as_str()))
            .collect();
        assert_eq!(found, [(1, "A b"), (3, "C")]);
        assert_eq!(&text[titles[0].at..][..3], "# A");
    }
}

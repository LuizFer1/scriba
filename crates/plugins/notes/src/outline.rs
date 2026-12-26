//! Os títulos da nota em foco; clicar leva até lá.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use gpui_kit::assets::IconName;
use scriba_core::links::heading;
use scriba_shell::app::zoomed;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command_after;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::{
    OUTLINE_INDENT, OUTLINE_PADDING, SPACE_1P5, TREE_ROW_HEIGHT, TREE_TEXT,
};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::panel_parts::{empty_state, row};
use scriba_shell::workspace::panels::{PanelContext, Placement, ViewSpec, register_view};

pub(crate) fn register(cx: &mut Registrar) {
    register_view(
        cx,
        ViewSpec {
            id: "outline",
            title_key: "view.outline",
            icon: IconName::ListTree,
            placement: Placement::Right,
            rail: false,
            build: |context, window, cx| cx.new(|cx| Outline::new(context, window, cx)).into(),
        },
    );
    register_command_after(
        cx,
        "view.tags",
        Command {
            id: "view.outline",
            title_key: "cmd.outline",
            default_keys: &[],
            run: |w, window, cx| w.open_view("outline", window, cx),
        },
    );
}

#[derive(Debug, PartialEq, Eq)]
struct Title {
    level: usize,
    text: String,
    /// Onde a linha começa.
    at: usize,
    /// A linha, contada a partir de 1.
    line: u32,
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
                        line: number as u32 + 1,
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
    /// O título em que o cursor está.
    current: Option<usize>,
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
            current: None,
            _subscription: subscription,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let (note, found, line) = workspace.read_with(cx, |workspace, cx| {
            let found = workspace.active_text().map(titles).unwrap_or_default();
            let line = workspace
                .active_note()
                .and_then(|note| note.view.read(cx).cursor())
                .map(|(line, _)| line);
            (workspace.active_path(), found, line)
        });
        let current = line.and_then(|line| found.iter().rposition(|title| title.line <= line));
        if (&note, &found, current) != (&self.note, &self.titles, self.current) {
            (self.note, self.titles, self.current) = (note, found, current);
            cx.notify();
        }
    }
}

impl Render for Outline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (on, off, current_bg) = (theme.foreground, theme.secondary_foreground, theme.accent);
        let rows: Vec<AnyElement> = self
            .titles
            .iter()
            .enumerate()
            .map(|(index, title)| {
                let at = title.at;
                let current = self.current == Some(index);
                row(("title", index), cx)
                    .h(zoomed(cx, TREE_ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .pl(zoomed(
                        cx,
                        OUTLINE_PADDING + OUTLINE_INDENT * title.level.saturating_sub(1) as f32,
                    ))
                    .text_color(if current { on } else { off })
                    .when(current, |row| row.bg(current_bg))
                    .child(
                        div()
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
            .gap_px()
            .size_full()
            .overflow_y_scroll()
            .p(zoomed(cx, SPACE_1P5))
            .text_size(zoomed(cx, TREE_TEXT))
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

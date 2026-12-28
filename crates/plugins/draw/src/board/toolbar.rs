//! A barra de ferramentas do quadro (canvas `Quadro`), no alto, e as teclas
//! dela, que valem só com o foco no quadro.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::*;
use scriba_shell::workspace::chrome::icon_button;

use super::Board;
use crate::edit::Tool;

struct Entry {
    tool: Tool,
    id: &'static str,
    name: &'static str,
    icon: IconName,
    /// A letra, que também aparece na dica, e o número.
    keys: [&'static str; 2],
}

const fn entry(
    tool: Tool,
    id: &'static str,
    name: &'static str,
    icon: IconName,
    keys: [&'static str; 2],
) -> Entry {
    Entry {
        tool,
        id,
        name,
        icon,
        keys,
    }
}

/// Na ordem da barra; um risco separa os dois primeiros.
const TOOLS: [Entry; 11] = [
    entry(
        Tool::Select,
        "draw-tool-select",
        "draw.tool.select",
        IconName::MousePointer2,
        ["v", "1"],
    ),
    entry(
        Tool::Hand,
        "draw-tool-hand",
        "draw.tool.hand",
        IconName::Hand,
        ["h", ""],
    ),
    entry(
        Tool::Rectangle,
        "draw-tool-rectangle",
        "draw.tool.rectangle",
        IconName::Square,
        ["r", "2"],
    ),
    entry(
        Tool::Diamond,
        "draw-tool-diamond",
        "draw.tool.diamond",
        IconName::Diamond,
        ["d", "3"],
    ),
    entry(
        Tool::Ellipse,
        "draw-tool-ellipse",
        "draw.tool.ellipse",
        IconName::Circle,
        ["o", "4"],
    ),
    entry(
        Tool::Arrow,
        "draw-tool-arrow",
        "draw.tool.arrow",
        IconName::ArrowRight,
        ["a", "5"],
    ),
    entry(
        Tool::Line,
        "draw-tool-line",
        "draw.tool.line",
        IconName::Minus,
        ["l", "6"],
    ),
    entry(
        Tool::Freedraw,
        "draw-tool-freedraw",
        "draw.tool.freedraw",
        IconName::Pencil,
        ["p", "7"],
    ),
    entry(
        Tool::Text,
        "draw-tool-text",
        "draw.tool.text",
        IconName::Type,
        ["t", "8"],
    ),
    entry(
        Tool::Image,
        "draw-tool-image",
        "draw.tool.image",
        IconName::Image,
        ["9", ""],
    ),
    entry(
        Tool::Eraser,
        "draw-tool-eraser",
        "draw.tool.eraser",
        IconName::Eraser,
        ["e", "0"],
    ),
];

fn button(
    id: &'static str,
    name: &str,
    icon: IconName,
    key: &str,
    on: bool,
    click: impl Fn(&mut Board, &mut Window, &mut Context<Board>) + 'static,
    cx: &mut Context<Board>,
) -> Div {
    let label = t(name);
    let tip: SharedString = format!("{label} ({})", key.to_uppercase()).into();
    let button = icon_button(id, icon, DRAW_TOOL_BUTTON - 2., DRAW_TOOL_ICON, on, cx)
        .tooltip(tip)
        .accessibility_label(label)
        .when(!on, |this| this.text_color(cx.theme().secondary_foreground))
        .on_click(cx.listener(move |this, _, window, cx| {
            click(this, window, cx);
            window.focus(&this.focus.clone(), cx);
        }));
    div()
        .debug_selector(move || id.to_owned())
        .size(zoomed(cx, DRAW_TOOL_BUTTON))
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(if on {
            cx.theme().input
        } else {
            cx.theme().transparent
        })
        .child(button)
}

fn rule(cx: &App) -> Div {
    div()
        .w(px(1.))
        .h(zoomed(cx, DRAW_TOOLS_RULE))
        .mx(zoomed(cx, DRAW_TOOLS_PADDING))
        .bg(cx.theme().input)
}

impl Board {
    pub(super) fn tool(&self) -> Tool {
        match &self.sheet {
            Some(Ok(sheet)) => sheet.editor.tool(),
            _ => Tool::Select,
        }
    }

    fn choose(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_text(window, cx);
        // A imagem não é uma ferramenta: o arquivo é escolhido na hora.
        if tool == Tool::Image {
            return self.pick_image(window, cx);
        }
        let Some(Ok(sheet)) = &mut self.sheet else {
            return;
        };
        let changes = sheet.editor.choose(tool);
        self.apply(changes, window, cx);
    }

    fn keep_tool(&mut self, cx: &mut Context<Self>) {
        if let Some(Ok(sheet)) = &mut self.sheet {
            sheet.editor.keep_tool();
            cx.notify();
        }
    }

    /// A letra ou o número de uma ferramenta, ou o Q do cadeado.
    pub(super) fn tool_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if key == "q" {
            self.keep_tool(cx);
            return true;
        }
        let found = TOOLS
            .iter()
            .find(|one| !key.is_empty() && one.keys.contains(&key));
        if let Some(found) = found {
            self.choose(found.tool, window, cx);
        }
        found.is_some()
    }

    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current = self.tool();
        let locked = matches!(&self.sheet, Some(Ok(sheet)) if sheet.editor.keeps_tool());
        let mut tools: Vec<Div> = TOOLS
            .iter()
            .map(|one| {
                let tool = one.tool;
                let choose =
                    move |this: &mut Board, window: &mut Window, cx: &mut Context<Board>| {
                        this.choose(tool, window, cx)
                    };
                let on = tool == current;
                button(one.id, one.name, one.icon, one.keys[0], on, choose, cx)
            })
            .collect();
        let rest = tools.split_off(2);
        let lock = button(
            "draw-tool-lock",
            "draw.tool.lock",
            IconName::Lock,
            "q",
            locked,
            |this, _, cx| this.keep_tool(cx),
            cx,
        );
        let bar = div()
            .h_flex()
            .gap(px(DRAW_TOOLS_GAP))
            .p(px(DRAW_TOOLS_PADDING))
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(cx.theme().input)
            .bg(cx.theme().popover)
            .occlude()
            .children(tools)
            .child(rule(cx))
            .children(rest)
            .child(rule(cx))
            .child(lock);
        div()
            .absolute()
            .top(px(DRAW_TOOLS_TOP))
            .w_full()
            .flex()
            .justify_center()
            .child(bar)
    }
}

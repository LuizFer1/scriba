use gpui_kit::{AnyView, Bounds};

use super::*;

const NOTE: &str = "---\ntags: [a]\n---\n\ncorpo\n";

struct Header;

impl Render for Header {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().h(px(40.)).debug_selector(|| "header".to_owned())
    }
}

fn set_header(editor: &Editor, cx: &mut VisualTestContext, on: bool) {
    let view = on.then(|| cx.new(|_| Header));
    editor.update(cx, |e, cx| e.set_header(view.map(AnyView::from), cx));
    settle(cx);
}

fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(name)
}

#[gpui_kit::test]
fn the_header_sits_above_the_properties_and_leaves_with_none(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx, NOTE);
    assert!(bounds(cx, "header").is_none());
    set_header(&editor, cx, true);
    let header = bounds(cx, "header").expect("cabeçalho");
    let properties = bounds(cx, "properties").expect("properties");
    assert!(header.bottom() <= properties.top());
    set_header(&editor, cx, false);
    assert!(bounds(cx, "header").is_none());
}

#[gpui_kit::test]
fn the_header_scrolls_with_the_note(cx: &mut TestAppContext) {
    let long = format!("{NOTE}{}", "linha\n\n".repeat(200));
    let (editor, cx) = open(cx, &long);
    set_header(&editor, cx, true);
    assert!(bounds(cx, "header").is_some());
    editor.update(cx, |e, cx| e.scroll_to_offset(long.len(), cx));
    settle(cx);
    assert!(bounds(cx, "header").is_none());
}

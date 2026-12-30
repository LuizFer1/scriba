//! Um texto em Markdown parado dentro de outra tela, da altura dele.

use super::*;

const TEXT: &str = "# Título\n\n**1 min** de [leitura](http://x.y)\n\n- [ ] item\n\n\
                    ```mermaid\ngraph TD\n```\n\n![[nota]]\n";

struct Page {
    text: Editor,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(
                div()
                    .debug_selector(|| "text".into())
                    .child(self.text.clone()),
            )
            .child(div().debug_selector(|| "after".into()).h(px(10.)))
    }
}

fn open_still<'a>(cx: &'a mut TestAppContext, text: &str) -> (Editor, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let text = text.to_owned();
    let (page, cx) = cx.add_window_view(|_, cx| Page {
        text: cx.new(|cx| {
            let mut editor = MarkdownEditor::new(text, cx);
            editor.set_still();
            editor
        }),
    });
    settle(cx);
    let editor = page.read_with(cx, |page, _| page.text.clone());
    (editor, cx)
}

#[gpui_kit::test]
fn a_still_text_takes_the_height_of_all_of_it(cx: &mut TestAppContext) {
    let (editor, cx) = open_still(cx, "uma linha");
    let one = cx.debug_bounds("text").unwrap();
    assert!(
        one.size.height > px(10.) && one.size.height < px(60.),
        "{one:?}"
    );
    editor.update(cx, |editor, cx| editor.set_text(TEXT, cx));
    settle(cx);
    let all = cx.debug_bounds("text").unwrap();
    assert!(all.size.height > one.size.height * 4., "{all:?}");
    assert_eq!(cx.debug_bounds("after").unwrap().top(), all.bottom());
}

#[gpui_kit::test]
fn a_click_or_a_key_does_nothing_in_a_still_text(cx: &mut TestAppContext) {
    let (editor, cx) = open_still(cx, TEXT);
    let events = Rc::new(RefCell::new(0));
    let count = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&editor, move |_, _: &MarkdownEditorEvent, _| {
            *count.borrow_mut() += 1
        })
        .detach();
    });
    let bounds = cx.debug_bounds("text").unwrap();
    for row in 0..40 {
        let at = point(bounds.left() + px(60.), bounds.top() + px(row as f32 * 10.));
        cx.simulate_click(at, Modifiers::control());
        cx.simulate_click(point(bounds.left() + px(8.), at.y), Modifiers::default());
    }
    cx.simulate_input("x");
    settle(cx);
    assert_eq!(text(&editor, cx), TEXT);
    assert_eq!(*events.borrow(), 0);
}

#[gpui_kit::test]
fn a_compact_text_has_card_headings_and_short_gaps(cx: &mut TestAppContext) {
    let height = |cx: &mut VisualTestContext| cx.debug_bounds("text").unwrap().size.height;
    let (editor, cx) = open_still(cx, "a");
    let line = height(cx);
    let mut measure = |text: &str, compact: bool| {
        editor.update(cx, |editor, cx| {
            editor.set_compact(compact, cx);
            editor.set_text(text, cx);
        });
        settle(cx);
        height(cx)
    };
    assert!(measure("# a", false) > line * 1.2);
    assert!(measure("# a", true) < line * 1.1);
    assert_eq!(measure("a\n\na", false), line * 3.);
    let short = measure("a\n\na", true);
    assert!(short > line * 2. && short < line * 2.6, "{short:?}");
}

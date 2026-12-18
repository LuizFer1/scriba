//! Elemento em volta da lista: coleta a geometria do que foi desenhado, pinta
//! o cursor com a geometria do próprio quadro e liga a entrada de texto (IME).

use gpui_kit::base::text::editor_host::collect_leaf_geometry;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use super::MarkdownEditor;

pub(super) struct Surface {
    editor: Entity<MarkdownEditor>,
    child: AnyElement,
}

impl Surface {
    pub(super) fn new(editor: Entity<MarkdownEditor>, child: AnyElement) -> Self {
        Self { editor, child }
    }
}

impl Element for Surface {
    type RequestLayoutState = ();
    /// Retângulo do cursor neste quadro.
    type PrepaintState = Option<Bounds<Pixels>>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let decorations = self.editor.update(cx, |editor, cx| {
            editor.frame.texts.clear();
            editor.decorations(window, cx)
        });
        let child = &mut self.child;
        let (_, geometry) = collect_leaf_geometry(decorations, || {
            child.prepaint(window, cx);
        });
        self.editor
            .update(cx, |editor, cx| editor.after_prepaint(geometry, window, cx))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        caret: &mut Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // As marcas da busca ficam sob o texto e, como ele, dentro do editor.
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.editor
                .update(cx, |editor, cx| editor.paint_found(window, cx))
        });
        self.child.paint(window, cx);
        self.editor.update(cx, |editor, cx| {
            editor.paint_line_numbers(bounds, window, cx)
        });
        if let Some(caret) = caret.take() {
            window.paint_quad(fill(caret, cx.theme().caret));
        }

        let (focus_handle, dragging) = {
            let editor = self.editor.read(cx);
            (editor.focus_handle.clone(), editor.drag.is_some())
        };
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        if dragging {
            let editor = self.editor.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.pressed_button == Some(MouseButton::Left)
                {
                    editor.update(cx, |editor, cx| editor.mouse_drag(event.position, cx));
                }
            });
            let editor = self.editor.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    editor.update(cx, |editor, cx| editor.mouse_up(cx));
                }
            });
        }
    }
}

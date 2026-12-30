use super::*;

/// Escuta uma ação só quando o próprio editor tem o foco; com o foco num
/// campo dentro dele (propriedades), a tecla segue adiante sem mexer na nota.
fn own<A: Action>(
    cx: &mut Context<MarkdownEditor>,
    handler: impl Fn(&mut MarkdownEditor, &A, &mut Window, &mut Context<MarkdownEditor>) + 'static,
) -> impl Fn(&A, &mut Window, &mut App) + 'static {
    cx.listener(move |this, action: &A, window, cx| {
        if this.focus_handle.is_focused(window) {
            handler(this, action, window, cx);
        } else {
            cx.propagate();
        }
    })
}

impl Render for MarkdownEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.still {
            return self.render_still(window, cx).into_any_element();
        }
        let theme = cx.theme();
        let family = if self.mode == EditorMode::Source {
            self.mono_family(cx)
        } else {
            self.text_family(cx)
        };
        let editor = cx.entity();
        let items = list(self.list.clone(), move |ix, window, cx| {
            editor.update(cx, |this, cx| this.render_item(ix, window, cx))
        })
        .size_full();

        macro_rules! moves {
            ($element:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $element$(.on_action(own(cx, |$this: &mut Self, _: &$action, $window: &mut Window, $cx: &mut Context<Self>| {
                    let _ = &$window;
                    $body
                })))*
            };
        }

        let mut context = KeyContext::default();
        context.add(KEY_CONTEXT);
        if self.completion.is_open() {
            context.add(complete::COMPLETION_CONTEXT);
        }
        let element = div()
            .id("markdown-editor")
            .key_context(context)
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(family)
            .text_size(self.appearance.font_size)
            .line_height(relative(self.appearance.line_height))
            .cursor(if self.hint.is_some() {
                CursorStyle::PointingHand
            } else {
                CursorStyle::IBeam
            })
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                this.modifiers_changed(event.modifiers.secondary(cx), cx);
            }))
            .on_action(own(cx, Self::copy))
            .on_action(own(cx, Self::cut))
            .on_action(own(cx, Self::paste_clipboard))
            .on_action(own(cx, Self::enter))
            .on_action(own(cx, Self::completion_next))
            .on_action(own(cx, Self::completion_previous))
            .on_action(own(cx, Self::completion_accept))
            .on_action(own(cx, Self::completion_dismiss));
        let element = moves!(element,
            Backspace => |this, window, cx| this.backspace(cx),
            LineBreak => |this, window, cx| this.edit(cx, Self::line_break),
            Delete => |this, window, cx| this.edit(cx, |b| { b.delete(); }),
            BackspaceWord => |this, window, cx| this.edit(cx, |b| { b.backspace_word(); }),
            DeleteWord => |this, window, cx| this.edit(cx, |b| { b.delete_word(); }),
            // Na Leitura não há o que recuar: o Tab anda pelos controles da nota.
            Indent => |this, window, cx| if this.mode == EditorMode::Reading { cx.propagate() } else { this.indent(cx) },
            Outdent => |this, window, cx| if this.mode == EditorMode::Reading { cx.propagate() } else { this.outdent(cx) },
            Undo => |this, window, cx| this.edit(cx, |b| { b.undo(); }),
            Redo => |this, window, cx| this.edit(cx, |b| { b.redo(); }),
            Left => |this, window, cx| {
                let selection = this.selection();
                let to = if selection.is_empty() { this.buffer.prev(this.cursor()) } else { selection.start };
                this.move_to(to, false, cx)
            },
            Right => |this, window, cx| {
                let selection = this.selection();
                let to = if selection.is_empty() { this.buffer.next(this.cursor()) } else { selection.end };
                this.move_to(to, false, cx)
            },
            SelectLeft => |this, window, cx| { let to = this.buffer.prev(this.cursor()); this.move_to(to, true, cx) },
            SelectRight => |this, window, cx| { let to = this.buffer.next(this.cursor()); this.move_to(to, true, cx) },
            WordLeft => |this, window, cx| { let to = this.buffer.prev_word(this.cursor()); this.move_to(to, false, cx) },
            WordRight => |this, window, cx| { let to = this.buffer.next_word(this.cursor()); this.move_to(to, false, cx) },
            SelectWordLeft => |this, window, cx| { let to = this.buffer.prev_word(this.cursor()); this.move_to(to, true, cx) },
            SelectWordRight => |this, window, cx| { let to = this.buffer.next_word(this.cursor()); this.move_to(to, true, cx) },
            Up => |this, window, cx| this.vertical(false, false, window, cx),
            Down => |this, window, cx| this.vertical(true, false, window, cx),
            SelectUp => |this, window, cx| this.vertical(false, true, window, cx),
            SelectDown => |this, window, cx| this.vertical(true, true, window, cx),
            Home => |this, window, cx| this.line_edge(false, false, window, cx),
            End => |this, window, cx| this.line_edge(true, false, window, cx),
            SelectHome => |this, window, cx| this.line_edge(false, true, window, cx),
            SelectEnd => |this, window, cx| this.line_edge(true, true, window, cx),
            DocumentStart => |this, window, cx| this.move_to(0, false, cx),
            DocumentEnd => |this, window, cx| { let to = this.text().len(); this.move_to(to, false, cx) },
            SelectDocumentStart => |this, window, cx| this.move_to(0, true, cx),
            SelectDocumentEnd => |this, window, cx| { let to = this.text().len(); this.move_to(to, true, cx) },
            PageUp => |this, window, cx| this.page(false, false, window, cx),
            PageDown => |this, window, cx| this.page(true, false, window, cx),
            SelectPageUp => |this, window, cx| this.page(false, true, window, cx),
            SelectPageDown => |this, window, cx| this.page(true, true, window, cx),
            SelectAll => |this, window, cx| { let end = this.text().len(); this.buffer.set_selection(0, end); this.after_move(cx) },
        );

        let element = element
            .child(
                div()
                    .id("markdown-editor-surface")
                    .size_full()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !hovered {
                            this.pointer_left(cx);
                        }
                    }))
                    .on_scroll(cx.listener(|this, _, _, cx| {
                        this.close_hint(cx);
                        this.end_link_hover(cx);
                    }))
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        if event.pressed_button.is_none() {
                            this.mouse_hover(event.position, event.modifiers.secondary(cx), cx);
                        }
                    }))
                    .child(surface::Surface::new(cx.entity(), items.into_any_element())),
            )
            .vertical_scrollbar(&self.list);

        // A busca fica fora do contexto de edição, para as teclas dos campos
        // não mexerem na nota.
        div()
            .size_full()
            .relative()
            .key_context(find::FIND_CONTEXT)
            .on_action(
                cx.listener(|this, _: &find::OpenFind, window, cx| {
                    this.open_find(false, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &find::OpenReplace, window, cx| {
                this.open_find(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &find::FindNext, _, cx| this.step_match(true, cx)))
            .on_action(
                cx.listener(|this, _: &find::FindPrevious, _, cx| this.step_match(false, cx)),
            )
            .on_action(cx.listener(|this, _: &find::CloseFind, window, cx| {
                if this.close_hint(cx) {
                    return;
                }
                if this.find.is_some() {
                    this.close_find(window, cx);
                } else {
                    // Sem busca aberta, o Escape segue para o app.
                    cx.propagate();
                }
            }))
            .child(element)
            .children(self.render_find(cx))
            .children(self.render_hint())
            .children(self.render_completion(window, cx))
            .into_any_element()
    }
}

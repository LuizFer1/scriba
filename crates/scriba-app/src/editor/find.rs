//! Buscar e substituir dentro da nota (Ctrl+F, Ctrl+H).

use std::collections::HashMap;
use std::ops::Range;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, IconName, Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::buffer::EditKind;
use super::{EditorMode, MarkdownEditor, leaf_key};

actions!(
    scriba_markdown,
    [OpenFind, OpenReplace, FindNext, FindPrevious, CloseFind]
);

pub(super) const FIND_CONTEXT: &str = "ScribaMarkdown";
/// Quantas unidades a partir do topo visível recebem destaque.
const HIGHLIGHT_UNITS: usize = 150;

pub(super) fn key_bindings() -> [KeyBinding; 5] {
    let context = Some(FIND_CONTEXT);
    [
        KeyBinding::new("ctrl-f", OpenFind, context),
        KeyBinding::new("ctrl-h", OpenReplace, context),
        KeyBinding::new("f3", FindNext, context),
        KeyBinding::new("shift-f3", FindPrevious, context),
        KeyBinding::new("escape", CloseFind, context),
    ]
}

/// As ocorrências de `query`, sem sobreposição, em bytes de `text`.
pub fn matches(text: &str, query: &str, match_case: bool) -> Vec<Range<usize>> {
    let needle: Vec<char> = query.chars().collect();
    let mut found = Vec::new();
    let Some(&first) = needle.first() else {
        return found;
    };
    let same = |a: char, b: char| a == b || (!match_case && a.to_lowercase().eq(b.to_lowercase()));
    let mut skip = 0;
    for (at, c) in text.char_indices() {
        if at < skip || !same(c, first) {
            continue;
        }
        let mut rest = text[at..].char_indices();
        if needle
            .iter()
            .all(|&wanted| rest.next().is_some_and(|(_, c)| same(c, wanted)))
        {
            skip = rest.next().map_or(text.len(), |(next, _)| at + next);
            found.push(at..skip);
        }
    }
    found
}

/// O fundo das ocorrências da busca, também usado no destaque de chegada.
pub(super) fn match_color(cx: &App) -> Hsla {
    cx.theme().warning.opacity(0.35)
}

/// A barra de busca aberta.
pub(super) struct FindBar {
    query: Entity<InputState>,
    replacement: Entity<InputState>,
    replacing: bool,
    match_case: bool,
    matches: Vec<Range<usize>>,
    current: usize,
    _subscriptions: [Subscription; 2],
}

impl MarkdownEditor {
    /// Abre a busca, com o campo de substituição se `replacing`.
    pub fn open_find(&mut self, replacing: bool, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.selection();
        let selected = self.text()[selection].to_owned();
        let prefill = (!selected.is_empty() && !selected.contains('\n')).then_some(selected);
        if self.find.is_none() {
            let labels = self.labels.clone();
            let query = cx.new(|cx| InputState::new(window, cx).placeholder(labels.find));
            let replacement = cx.new(|cx| InputState::new(window, cx).placeholder(labels.replace));
            let on_query =
                cx.subscribe_in(
                    &query,
                    window,
                    |this, _, event: &InputEvent, _, cx| match event {
                        InputEvent::Change => this.search(cx),
                        InputEvent::PressEnter { shift, .. } => this.step_match(!*shift, cx),
                        _ => {}
                    },
                );
            let on_replacement = cx.subscribe_in(
                &replacement,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.replace_match(window, cx);
                    }
                },
            );
            self.find = Some(FindBar {
                query,
                replacement,
                replacing,
                match_case: false,
                matches: Vec::new(),
                current: 0,
                _subscriptions: [on_query, on_replacement],
            });
        }
        if let Some(find) = self.find.as_mut() {
            find.replacing |= replacing;
            let query = find.query.clone();
            query.update(cx, |input, cx| {
                if let Some(prefill) = prefill {
                    input.set_value(prefill, window, cx);
                }
                input.focus(window, cx);
            });
        }
        self.search(cx);
    }

    pub fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_some() {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// Com a busca aberta, a ocorrência atual (a partir de 1) e o total.
    pub fn find_status(&self) -> Option<(usize, usize)> {
        let find = self.find.as_ref()?;
        let total = find.matches.len();
        Some((if total == 0 { 0 } else { find.current + 1 }, total))
    }

    /// Refaz a lista de ocorrências sem mexer no cursor.
    pub(super) fn refresh_matches(&mut self, cx: &App) {
        let Some(find) = self.find.as_mut() else {
            return;
        };
        let query = find.query.read(cx).value();
        find.matches = matches(self.buffer.text(), &query, find.match_case);
        find.current = find.current.min(find.matches.len().saturating_sub(1));
    }

    /// Busca de novo e vai para a primeira ocorrência a partir do cursor.
    fn search(&mut self, cx: &mut Context<Self>) {
        let from = self.selection().start;
        self.refresh_matches(cx);
        if let Some(find) = self.find.as_mut() {
            find.current = find
                .matches
                .iter()
                .position(|range| range.start >= from)
                .unwrap_or(0);
        }
        self.show_match(cx);
    }

    pub(super) fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let selection = self.selection();
        let Some(find) = self.find.as_mut() else {
            return;
        };
        let total = find.matches.len();
        if total == 0 {
            return;
        }
        find.current = if find.matches.get(find.current) == Some(&selection) {
            let step = if forward { 1 } else { total - 1 };
            (find.current + step) % total
        } else if forward {
            // O cursor foi para outro lugar: segue a partir dele.
            let next = find
                .matches
                .iter()
                .position(|range| range.start >= selection.end);
            next.unwrap_or(0)
        } else {
            let previous = find
                .matches
                .iter()
                .rposition(|range| range.end <= selection.start);
            previous.unwrap_or(total - 1)
        };
        self.show_match(cx);
    }

    /// Seleciona a ocorrência atual e rola até ela.
    fn show_match(&mut self, cx: &mut Context<Self>) {
        let range = self
            .find
            .as_ref()
            .and_then(|find| find.matches.get(find.current).cloned());
        if let Some(range) = range {
            self.buffer.set_selection(range.start, range.end);
            self.reveal(range.start);
            self.after_move(cx);
        }
        cx.notify();
    }

    fn replacement(&self, cx: &App) -> Option<(Vec<Range<usize>>, usize, String)> {
        let find = self.find.as_ref()?;
        if self.mode == EditorMode::Reading || find.matches.is_empty() {
            return None;
        }
        let new = find.replacement.read(cx).value().to_string();
        Some((find.matches.clone(), find.current, new))
    }

    /// Troca a ocorrência atual e passa à seguinte.
    fn replace_match(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some((matches, current, new)) = self.replacement(cx) else {
            return;
        };
        let Some(range) = matches.get(current).cloned() else {
            return;
        };
        self.edit(cx, |buffer| buffer.replace(range, &new, EditKind::Other));
        self.search(cx);
    }

    /// Troca todas num único passo de desfazer.
    fn replace_all(&mut self, cx: &mut Context<Self>) {
        let Some((matches, _, new)) = self.replacement(cx) else {
            return;
        };
        let edits: Vec<_> = matches
            .into_iter()
            .map(|range| (range, new.clone()))
            .collect();
        self.edit(cx, |buffer| buffer.apply_edits(&edits));
    }

    /// Destaca `ranges`, as ocorrências de uma busca do vault, até a próxima edição.
    pub fn mark_found(&mut self, ranges: Vec<Range<usize>>, cx: &mut Context<Self>) {
        self.found = ranges;
        cx.notify();
    }

    /// Acrescenta o destaque das ocorrências perto do que está na tela: as da
    /// barra de busca ou, sem ela, as da busca do vault.
    pub(super) fn highlight_matches(
        &self,
        decorations: &mut HashMap<u64, Vec<(Range<usize>, Hsla)>>,
        window: &Window,
        cx: &App,
    ) {
        let (matches, color) = match self.find.as_ref() {
            Some(find) => (&find.matches, match_color(cx)),
            None => (&self.found, crate::theme::found(cx)),
        };
        if matches.is_empty() {
            return;
        }
        let top = self.list.logical_scroll_top().item_ix.saturating_sub(5);
        let selection = self.selection();
        let source = self.text();
        for (ix, unit) in self
            .units
            .iter()
            .enumerate()
            .skip(top)
            .take(HIGHLIGHT_UNITS)
        {
            let first = matches.partition_point(|range| range.end <= unit.range.start);
            let inside: Vec<_> = matches[first..]
                .iter()
                .take_while(|range| range.start < unit.range.end)
                // A atual já está pintada como seleção.
                .filter(|range| **range != selection)
                .collect();
            if inside.is_empty() {
                continue;
            }
            for part in self.parts(source, unit, self.is_revealed(ix, window)) {
                for range in &inside {
                    let shown =
                        part.display.to_display(range.start)..part.display.to_display(range.end);
                    if !shown.is_empty() {
                        decorations
                            .entry(leaf_key(ix, part.part))
                            .or_default()
                            .push((shown, color));
                    }
                }
            }
        }
    }

    /// A barra, no canto superior direito do editor.
    pub(super) fn render_find(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let find = self.find.as_ref()?;
        let theme = cx.theme();
        let (current, total) = self.find_status()?;
        let labels = &self.labels;
        let editable = self.mode != EditorMode::Reading;
        // `debug_selector` serve aos testes.
        let marked = |name: &'static str| div().debug_selector(move || name.to_owned());
        let button = |name: &'static str, icon: IconName, tooltip: &SharedString| {
            let tooltip = tooltip.clone();
            Button::new(name)
                .ghost()
                .small()
                .icon(icon)
                .when(!tooltip.is_empty(), |button| button.tooltip(tooltip))
        };

        let search_row = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                marked("find-query")
                    .w(px(220.))
                    .child(Input::new(&find.query).small()),
            )
            .child(
                div()
                    .min_w(px(48.))
                    .text_color(theme.muted_foreground)
                    .child(format!("{current}/{total}")),
            )
            .child(
                marked("find-previous").child(
                    button("find-previous", IconName::ChevronUp, &labels.previous)
                        .on_click(cx.listener(|this, _, _, cx| this.step_match(false, cx))),
                ),
            )
            .child(
                marked("find-next").child(
                    button("find-next", IconName::ChevronDown, &labels.next)
                        .on_click(cx.listener(|this, _, _, cx| this.step_match(true, cx))),
                ),
            )
            .child(
                marked("find-case").child(
                    button("find-case", IconName::CaseSensitive, &labels.match_case)
                        .selected(find.match_case)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(find) = this.find.as_mut() {
                                find.match_case = !find.match_case;
                            }
                            this.search(cx);
                        })),
                ),
            )
            .child(
                marked("find-close").child(
                    button("find-close", IconName::Close, &labels.close)
                        .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
                ),
            );

        let text_button = |name: &'static str, label: &SharedString| {
            Button::new(name).small().label(label.clone())
        };
        let replace_row = (find.replacing && editable).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(
                    marked("find-replacement")
                        .w(px(220.))
                        .child(Input::new(&find.replacement).small()),
                )
                .child(marked("find-replace-one").child(
                    text_button("find-replace-one", &labels.replace_one).on_click(
                        cx.listener(|this, _, window, cx| this.replace_match(window, cx)),
                    ),
                ))
                .child(
                    marked("find-replace-all").child(
                        text_button("find-replace-all", &labels.replace_all)
                            .on_click(cx.listener(|this, _, _, cx| this.replace_all(cx))),
                    ),
                )
        });

        Some(
            div()
                .absolute()
                .top(px(8.))
                .right(px(20.))
                // O clique na barra não chega ao texto por baixo.
                .occlude()
                .flex()
                .flex_col()
                .gap(px(4.))
                .p(px(6.))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .rounded(px(8.))
                .shadow_md()
                .child(search_row)
                .children(replace_row)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    fn found<'a>(text: &'a str, query: &str, match_case: bool) -> Vec<&'a str> {
        matches(text, query, match_case)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    #[test]
    fn ignores_case_across_accents() {
        assert_eq!(
            found("Ação AÇÃO ação acao", "ação", false),
            ["Ação", "AÇÃO", "ação"]
        );
        assert_eq!(
            found("Ação AÇÃO ação", "AÇÃO", false),
            ["Ação", "AÇÃO", "ação"]
        );
        assert_eq!(found("Ação AÇÃO ação", "ação", true), ["ação"]);
        assert_eq!(matches("é É", "é", false), [0..2, 3..5]);
    }

    #[test]
    fn matches_never_overlap() {
        assert_eq!(matches("aaaa a", "aa", false), [0..2, 2..4]);
        let found = matches("abab", "bab", false);
        assert_eq!(found, std::iter::once(1..4).collect::<Vec<_>>());
        assert!(matches("abc", "", false).is_empty());
        assert!(matches("ab", "abc", false).is_empty());
    }
}

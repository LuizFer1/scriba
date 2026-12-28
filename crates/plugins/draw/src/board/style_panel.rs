//! O painel de estilo (canvas `Quadro` e `Quadro-estados`), à esquerda, com
//! algo escolhido ou uma ferramenta de desenho: só o que serve ao que está
//! escolhido, sem marca onde os valores diferem.

mod choices;

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Enter, Escape, Input, InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::*;
use serde_json::{Value, json};

use super::Board;
use crate::edit::{Command, Prop, number};
use crate::files;
use crate::paint::color;
use choices::{Choice, Face as Shown, HEADS, LAYERS, SECTIONS, Section};

/// A fonte à mão, que vem com o plugin.
const HAND: &str = "Excalifont";

/// As propriedades com o valor comum, ou nenhum.
type Found = Vec<(Prop, Option<Value>)>;

/// O que o painel guarda entre um quadro e outro.
pub(super) struct Panel {
    opacity: Entity<SliderState>,
    /// O campo "Outra cor", e de que cor ele é.
    hex: Option<(Prop, Entity<InputState>, Subscription)>,
    _subscription: Subscription,
}

impl Panel {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Board>) -> Self {
        let opacity = cx.new(|_| SliderState::new().max(100.).step(10.).default_value(100.));
        let subscription = cx.subscribe_in(&opacity, window, |this, _, event, window, cx| {
            // Arrastando, só a tela muda; ao soltar, o texto.
            let (value, done) = match event {
                SliderEvent::Change(value) => (value.end(), false),
                SliderEvent::Release(value) => (value.end(), true),
            };
            let value = number(f64::from(value));
            this.act(window, cx, |editor| {
                editor.slide(Prop::Opacity, value, done)
            });
        });
        Self {
            opacity,
            hex: None,
            _subscription: subscription,
        }
    }

    /// Há um campo do painel aberto: as teclas são dele.
    pub(super) fn typing(&self) -> bool {
        self.hex.is_some()
    }
}

/// Uma cor digitada, como vai para o arquivo.
fn hex_color(typed: &str) -> Option<String> {
    let digits = typed.trim().trim_start_matches('#');
    let valid = matches!(digits.len(), 3 | 6) && digits.bytes().all(|one| one.is_ascii_hexdigit());
    valid.then(|| format!("#{}", digits.to_ascii_lowercase()))
}

/// Um desenho do canvas na cor pedida. O SVG já nasce do tamanho em que
/// aparece: o GPUI reduz a imagem sem suavizar.
fn glyph(face: (u32, &str), size: Pixels, ink: Hsla) -> Img {
    let (side, body) = face;
    let ink = Rgba::from(ink);
    let [r, g, b] = [ink.r, ink.g, ink.b].map(|one| (one * 255.).round() as u8);
    let width = if side == 20 { 1.5 } else { 1.75 };
    let shown = f32::from(size);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{shown}\" height=\"{shown}\" \
         viewBox=\"0 0 {side} {side}\" color=\"#{r:02x}{g:02x}{b:02x}\" fill=\"none\" \
         stroke=\"currentColor\" stroke-width=\"{width}\" stroke-linecap=\"round\" \
         stroke-linejoin=\"round\">{body}</svg>"
    );
    let image = Image::from_bytes(ImageFormat::Svg, svg.into_bytes());
    img(Arc::new(image)).size(size)
}

/// O nome de uma fonte, escrito nela.
fn sample(word: &str, family: SharedString, ink: Hsla, cx: &App) -> AnyElement {
    div()
        .text_size(zoomed(cx, DRAW_FONT_SAMPLE))
        .font_family(family)
        .text_color(ink)
        .child(t(word))
        .into_any_element()
}

/// O botão de uma opção, marcado se é o valor de agora.
fn option(
    choice: &'static Choice,
    on: bool,
    cx: &mut Context<Board>,
    click: impl Fn(&mut Board, &mut Window, &mut Context<Board>) + 'static,
) -> Div {
    let theme = cx.theme();
    let ink = if on {
        theme.foreground
    } else {
        theme.secondary_foreground
    };
    let (accent, edge) = (theme.accent, theme.input);
    let face = match choice.face {
        Shown::Glyph(side, body) => {
            // Os de caixa 24 aparecem com 16 px, como os das barras.
            let shown = if side > 20 {
                DRAW_BAR_ICON
            } else {
                side as f32
            };
            let size = zoomed(cx, shown);
            glyph((side, body), size, ink).into_any_element()
        }
        Shown::Word(word) => div()
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(ink)
            .child(t(word))
            .into_any_element(),
        Shown::Hand(word) => sample(word, HAND.into(), ink, cx),
        Shown::Code(word) => sample(word, theme.mono_font_family.clone(), ink, cx),
    };
    let label = t(choice.name);
    let button = Button::new(choice.id)
        .ghost()
        .h(zoomed(cx, DRAW_OPTION_HEIGHT))
        .min_w(zoomed(cx, DRAW_OPTION_WIDTH))
        .px(px(SPACE_2))
        .tooltip(label.clone())
        .accessibility_label(label)
        .when(on, |this| this.bg(accent).border_1().border_color(edge))
        .child(face)
        .on_click(cx.listener(move |this, _, window, cx| {
            click(this, window, cx);
            window.focus(&this.focus.clone(), cx);
        }));
    div()
        .debug_selector(move || choice.id.to_owned())
        .child(button)
}

/// O que uma amostra mostra: a cor, sem cor ou o botão de outra cor.
enum Face {
    Color(Rgba),
    None,
    Other,
}

/// Uma amostra de cor, com o anel se é a de agora.
fn swatch(
    id: String,
    name: &str,
    face: Face,
    on: bool,
    cx: &mut Context<Board>,
    click: impl Fn(&mut Board, &mut Window, &mut Context<Board>) + 'static,
) -> Div {
    let theme = cx.theme();
    let (edge, ring) = (theme.input, theme.link);
    let (none, muted) = (theme.danger, theme.muted_foreground);
    let [away, thick] = DRAW_SWATCH_RING;
    let icon = |icon, size, ink| Icon::new(icon).size(zoomed(cx, size)).text_color(ink);
    let size = zoomed(cx, DRAW_SWATCH);
    let inside = div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(edge)
        .map(|this| match face {
            Face::Color(fill) => this.bg(fill),
            Face::None => this.child(icon(IconName::Slash, DRAW_SWATCH - 2., none)),
            Face::Other => this.child(icon(IconName::Plus, DRAW_SWATCH_PLUS, muted)),
        });
    let around = div()
        .absolute()
        .inset(px(-away))
        .rounded(px(RADIUS_MD + away))
        .border(px(thick))
        .border_color(ring);
    let label = t(name);
    let button = Button::new(SharedString::from(id.clone()))
        .ghost()
        .size(size)
        .p_0()
        .rounded(px(RADIUS_MD))
        .tooltip(label.clone())
        .accessibility_label(label)
        .child(inside)
        .on_click(cx.listener(move |this, _, window, cx| click(this, window, cx)));
    div()
        .debug_selector(move || id)
        .relative()
        .child(button)
        .when(on, |this| this.child(around))
}

fn section(name: &str, cx: &App) -> Div {
    div().v_flex().gap(px(SPACE_1P5)).child(
        div()
            .text_size(zoomed(cx, TEXT_SMALL))
            .line_height(zoomed(cx, DRAW_LABEL_LINE))
            .text_color(cx.theme().muted_foreground)
            .child(t(name)),
    )
}

fn row() -> Div {
    div().h_flex().items_center().gap(px(SPACE_1))
}

impl Board {
    fn set_style(&mut self, prop: Prop, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.act(window, cx, |editor| editor.set(prop, value));
    }

    fn close_hex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.hex.take().is_some() {
            window.focus(&self.focus.clone(), cx);
            cx.notify();
        }
    }

    /// Confirma a cor digitada. O Enter para aqui: seguindo adiante, ele
    /// trocaria o texto escolhido por uma linha nova.
    fn confirm_hex(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        let Some((prop, state, _)) = &self.panel.hex else {
            return;
        };
        let (prop, value) = (*prop, hex_color(&state.read(cx).value()));
        if let Some(value) = value {
            self.close_hex(window, cx);
            self.set_style(prop, json!(value), window, cx);
        }
    }

    /// Abre ou fecha o campo da cor de `prop`, que começa na cor de agora.
    fn toggle_hex(
        &mut self,
        prop: Prop,
        current: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.panel.hex.as_ref().is_some_and(|(of, ..)| *of == prop);
        self.close_hex(window, cx);
        if open {
            return;
        }
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("#1e1e1e")
                .default_value(current)
        });
        let subscription = cx.subscribe(&state, |this, _, event, cx| {
            if matches!(event, InputEvent::Blur) {
                this.panel.hex = None;
                cx.notify();
            }
        });
        state.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.panel.hex = Some((prop, state, subscription));
        cx.notify();
    }

    fn colors(
        &self,
        section_of: &'static Section,
        current: Option<&Value>,
        cx: &mut Context<Self>,
    ) -> Div {
        let prop = section_of.prop;
        let theme = files::theme(cx);
        let swatches = section_of
            .colors
            .iter()
            .enumerate()
            .map(|(ix, &(css, name))| {
                let fill = color(css, theme).and_then(|hex| Rgba::try_from(hex.as_str()).ok());
                let face = match fill {
                    Some(fill) => Face::Color(fill),
                    None => Face::None,
                };
                let on = current.and_then(Value::as_str) == Some(css);
                let id = format!("{}-{ix}", section_of.name);
                swatch(id, name, face, on, cx, move |this, window, cx| {
                    this.set_style(prop, json!(css), window, cx);
                    window.focus(&this.focus.clone(), cx);
                })
            });
        let swatches: Vec<Div> = swatches.collect();
        let other = format!("{}-other", section_of.name);
        let hex = current.and_then(Value::as_str).and_then(hex_color);
        let hex = hex.unwrap_or_default();
        let more = swatch(
            other,
            "draw.color.other",
            Face::Other,
            false,
            cx,
            move |this, window, cx| this.toggle_hex(prop, &hex, window, cx),
        );
        let field = self.panel.hex.as_ref().filter(|(of, ..)| *of == prop);
        let field = field.map(|(_, state, _)| {
            div()
                .debug_selector(|| "draw-hex".to_owned())
                // O foco do campo não encosta no contorno da cor escolhida.
                .mt(px(SPACE_0P5))
                .on_action(cx.listener(Self::confirm_hex))
                .on_action(cx.listener(|this, _: &Escape, window, cx| this.close_hex(window, cx)))
                .child(Input::new(state))
        });
        section(section_of.name, cx)
            .child(row().gap(px(SPACE_2)).children(swatches).child(more))
            .children(field)
    }

    fn options(
        &self,
        section_of: &'static Section,
        current: Option<&Value>,
        cx: &mut Context<Self>,
    ) -> Div {
        let prop = section_of.prop;
        let buttons = section_of.choices.iter().map(|choice| {
            let value = choice.value.json();
            let on = current == Some(&value);
            option(choice, on, cx, move |this, window, cx| {
                this.set_style(prop, value.clone(), window, cx)
            })
        });
        let buttons: Vec<Div> = buttons.collect();
        section(section_of.name, cx).child(row().children(buttons))
    }

    /// As duas pontas da seta: cada botão mostra como está a sua, e a troca.
    fn heads(&self, found: &Found, cx: &mut Context<Self>) -> Div {
        let buttons = HEADS.iter().filter_map(|(prop, without, with)| {
            let (_, current) = found.iter().find(|(one, _)| one == prop)?;
            let has = current.as_ref().is_some_and(|value| !value.is_null());
            let choice = if has { with } else { without };
            let (prop, next) = (*prop, if has { Value::Null } else { json!("arrow") });
            Some(option(choice, true, cx, move |this, window, cx| {
                this.set_style(prop, next.clone(), window, cx)
            }))
        });
        let buttons: Vec<Div> = buttons.collect();
        section("draw.style.heads", cx).child(row().children(buttons))
    }

    fn opacity(&self, current: Option<&Value>, cx: &mut Context<Self>) -> Div {
        let shown = current.and_then(Value::as_f64);
        let text = shown.map_or_else(String::new, |value| format!("{value:.0}"));
        section("draw.style.opacity", cx).child(
            row()
                .h(zoomed(cx, DRAW_LABEL_LINE))
                .gap(px(SPACE_2P5))
                .child(
                    div()
                        .debug_selector(|| "draw-opacity".to_owned())
                        .flex_1()
                        .child(
                            Slider::new(&self.panel.opacity)
                                .accessibility_label(t("draw.style.opacity")),
                        ),
                )
                .child(
                    div()
                        .w(zoomed(cx, DRAW_OPACITY_VALUE))
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(cx.theme().secondary_foreground)
                        .text_right()
                        .child(text),
                ),
        )
    }

    fn layer_buttons(&self, cx: &mut Context<Self>) -> Div {
        let buttons = LAYERS.iter().map(|(to, choice)| {
            option(choice, false, cx, move |this, window, cx| {
                this.act(window, cx, |editor| editor.run(Command::Layer(*to)))
            })
        });
        let buttons: Vec<Div> = buttons.collect();
        section("draw.style.layers", cx).child(row().children(buttons))
    }

    pub(super) fn style_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let asked: Vec<Prop> = SECTIONS
            .iter()
            .map(|one| one.prop)
            .chain(HEADS.iter().map(|(prop, ..)| *prop))
            .chain([Prop::Opacity])
            .collect();
        let found = match &self.sheet {
            Some(Ok(sheet)) => sheet.editor.properties(&asked),
            _ => Vec::new(),
        };
        let value = |prop| found.iter().find(|(one, _)| *one == prop);
        let (_, opacity) = value(Prop::Opacity)?;
        let wanted = opacity.as_ref().and_then(Value::as_f64).unwrap_or(100.) as f32;
        self.panel.opacity.update(cx, |state, cx| {
            if state.value().end() != wanted {
                state.set_value(wanted, window, cx);
            }
        });
        let mut sections = Vec::new();
        for one in &SECTIONS {
            // As pontas vêm depois do traçado, como no canvas.
            if one.prop == Prop::Corners && HEADS.iter().any(|(prop, ..)| value(*prop).is_some()) {
                sections.push(self.heads(&found, cx));
            }
            if let Some((_, current)) = value(one.prop) {
                sections.push(match one.colors {
                    [] => self.options(one, current.as_ref(), cx),
                    _ => self.colors(one, current.as_ref(), cx),
                });
            }
        }
        sections.push(self.opacity(opacity.as_ref(), cx));
        if self.selected() > 0 {
            sections.push(self.layer_buttons(cx));
        }
        let room = f32::from(self.bounds.size.height) - DRAW_PANEL_TOP - DRAW_PANEL_BOTTOM;
        let theme = cx.theme();
        let panel = div()
            .id("draw-style")
            .debug_selector(|| "draw-style".to_owned())
            .absolute()
            .left(px(SPACE_3))
            .top(px(DRAW_PANEL_TOP))
            .v_flex()
            .gap(px(DRAW_PANEL_GAP))
            .w(zoomed(cx, DRAW_PANEL_WIDTH))
            .max_h(px(room.max(0.)))
            .overflow_y_scroll()
            .p(px(DRAW_PANEL_GAP))
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(theme.input)
            .bg(theme.popover)
            .occlude()
            .children(sections);
        Some(panel.into_any_element())
    }
}

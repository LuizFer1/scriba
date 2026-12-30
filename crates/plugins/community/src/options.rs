//! As opções que cada manifesto declara, uma página de configurações por plugin
//! ligado.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use scriba_community::Manifest;
use scriba_community::manifest::{OptionKind, OptionSpec, Texts};
use scriba_shell::app::zoomed;
use scriba_shell::guests::keep;
use scriba_shell::i18n::{language, t, tf};
use scriba_shell::plugins::{Registrar, is_on};
use scriba_shell::settings_page::model::{Page, Row, Section};
use scriba_shell::settings_page::parts;
use scriba_shell::settings_page::registry::register_guest_pages;
use scriba_shell::theme::metrics::{PART_FIELD, RADIUS_MD, SETTINGS_CONTROL, SPACE_2P5, TEXT_BODY};
use serde_json::Value;

use crate::icon::icon;
use crate::service::{Community, change, community, guest_id};

pub(crate) fn register(cx: &mut Registrar) {
    register_guest_pages(cx, |cx| {
        let Some(community) = community(cx) else {
            return Vec::new();
        };
        let community = community.read(cx);
        let loaded = community.loaded.iter();
        loaded
            .filter(|(id, _)| is_on(cx, &guest_id(id)))
            .filter_map(|(_, loaded)| page(community, &loaded.package.manifest))
            .collect()
    });
}

/// Nenhuma para quem não tem opções.
fn page(community: &Community, manifest: &Manifest) -> Option<Page> {
    let options = &manifest.contributes.options;
    if options.is_empty() {
        return None;
    }
    let mut values = community
        .records()
        .plugins
        .get(&manifest.id)?
        .options(manifest);
    let rows = options
        .iter()
        .filter_map(|spec| Some(row(&manifest.id, spec, values.remove(&spec.id)?)))
        .collect();
    let title = keep(&format!("plugin.{}.title", guest_id(&manifest.id)));
    let version = manifest.version.to_string();
    let made_by = [("author", manifest.author.as_str()), ("version", &version)];
    let made_by = tf("community.options.from", &made_by);
    let sections = vec![Section::card("community.options", rows)];
    let page = Page::new(title, icon(&manifest.icon), sections);
    Some(page.lead(move |_, cx| parts::caption(made_by, cx)))
}

/// O que se digita na busca vale no idioma em uso e em inglês.
fn words(texts: &Texts) -> Vec<SharedString> {
    let both = [language().code(), "en"];
    both.map(|code| texts.get(code).to_owned().into()).to_vec()
}

fn row(plugin: &str, spec: &OptionSpec, value: Value) -> Row {
    let (plugin, spec) = (plugin.to_owned(), spec.clone());
    Row::new(words(&spec.title), move |window, cx| {
        let title = spec.title.get(language().code()).to_owned();
        let selector = format!("plugin-option-{}", spec.id);
        let control = control(plugin, &spec, value, window, cx);
        let control = div().debug_selector(move || selector).child(control);
        parts::option_row(title.into(), None, control.into_any_element(), cx)
    })
}

fn control(
    plugin: String,
    spec: &OptionSpec,
    value: Value,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    // Dois plugins podem ter opções com o mesmo id.
    let id = SharedString::from(format!("plugin-option-{plugin}-{}", spec.id));
    let option = spec.id.clone();
    let set = move |value: Value, cx: &mut App| {
        change(cx, |community, cx| {
            community.set_option(&plugin, &option, value, cx)
        });
    };
    let text = value.as_str().unwrap_or_default().to_owned();
    match spec.kind {
        OptionKind::Toggle => {
            let on = value == Value::Bool(true);
            parts::toggle(id, on, move |on, _, cx| set(on.into(), cx), cx).into_any_element()
        }
        OptionKind::Choice => {
            let choices = spec.choices.iter().map(|choice| {
                let label = choice.title.get(language().code()).to_owned();
                (choice.value.clone().into(), label.into())
            });
            let pick = move |value: SharedString, cx: &mut App| set(value.to_string().into(), cx);
            parts::select(id, PART_FIELD, choices.collect(), text.into(), pick, cx)
        }
        OptionKind::Text => {
            let changed =
                move |value: SharedString, cx: &mut App| set(value.to_string().into(), cx);
            let empty = SharedString::default();
            let input = parts::text_state(id, text.into(), empty, changed, window, cx);
            field(&input, cx)
        }
        OptionKind::Number => {
            let field = window.use_keyed_state(id, cx, |window, cx| {
                NumberField::new(value.clone(), set, window, cx)
            });
            field.update(cx, |field, cx| field.follow(value, window, cx));
            let input = field.read(cx).input.clone();
            self::field(&input, cx)
        }
    }
}

fn field(input: &Entity<InputState>, cx: &App) -> AnyElement {
    Styled::h(Input::new(input), zoomed(cx, SETTINGS_CONTROL))
        .w(zoomed(cx, PART_FIELD))
        .px(zoomed(cx, SPACE_2P5))
        .rounded(px(RADIUS_MD))
        .bg(cx.theme().popover)
        .text_size(zoomed(cx, TEXT_BODY))
        .into_any_element()
}

/// Um campo que só aceita números. O que se digita fica como está até a pessoa
/// sair dele, porque `1,` ainda vai ser um número.
struct NumberField {
    input: Entity<InputState>,
    value: Value,
    _changes: Subscription,
}

impl NumberField {
    fn new(
        value: Value,
        set: impl Fn(Value, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let start = written(&value);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(start));
        let changed = move |this: &mut Self,
                            input: &Entity<InputState>,
                            event: &InputEvent,
                            window: &mut Window,
                            cx: &mut Context<Self>| match event {
            InputEvent::Change => {
                if let Some(value) = number(&input.read(cx).value()) {
                    this.value = value.clone();
                    set(value, cx);
                }
            }
            InputEvent::Blur => this.rewrite(window, cx),
            _ => {}
        };
        Self {
            _changes: cx.subscribe_in(&input, window, changed),
            input,
            value,
        }
    }

    /// O valor mudou por fora do campo.
    fn follow(&mut self, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        if self.value != value {
            self.value = value;
            self.rewrite(window, cx);
        }
    }

    fn rewrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = written(&self.value);
        self.input.update(cx, |input, cx| {
            if input.value() != text {
                input.set_value(text, window, cx);
            }
        });
    }
}

/// Com vírgula ou ponto; um inteiro continua inteiro.
fn number(text: &str) -> Option<Value> {
    let text = text.trim().replace(',', ".");
    let whole = text.parse::<i64>().ok().map(Value::from);
    whole.or_else(|| {
        let number = text.parse::<f64>().ok()?;
        serde_json::Number::from_f64(number).map(Value::Number)
    })
}

fn written(value: &Value) -> String {
    let text = value.to_string();
    text.replace('.', &t("settings.decimal_separator"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::number;

    #[test]
    fn a_number_is_read_with_a_comma_or_a_point() {
        assert_eq!(number(" 12 "), Some(json!(12)));
        assert_eq!(number("-1,5"), Some(json!(-1.5)));
        assert_eq!(number("1.5"), Some(json!(1.5)));
        assert_eq!(number("1,"), Some(json!(1.0)));
        for text in ["", "x", "1,2,3", "inf", "NaN"] {
            assert_eq!(number(text), None, "{text}");
        }
    }
}

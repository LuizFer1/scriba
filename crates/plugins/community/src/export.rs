//! O bloco de um plugin no HTML e no PDF.

use scriba_community::content::fit;
use scriba_community::{Failure, site, svg};
use scriba_core::blocks::{BlockResult, TextStyle};
use scriba_plugin_api::{Content, Part, Reply, TextStyle as Style};
use scriba_shell::i18n::t;

use crate::content::refusal;
use crate::drawing::explain;

/// A largura do texto na página exportada, em pixels: 48 rem menos as margens.
pub(crate) const WIDTH: f32 = 736.;

/// O que a página mostra no lugar do bloco do plugin `name`.
pub(crate) fn result(name: &str, reply: Result<Reply, Failure>) -> BlockResult {
    match reply {
        Ok(Reply {
            error: Some(why), ..
        }) => BlockResult::Unavailable(format!("{name}: {why}")),
        Ok(reply) => content(reply.content.unwrap_or_default()),
        Err(failure) => BlockResult::Unavailable(explain(name, &failure)),
    }
}

fn content(content: Content) -> BlockResult {
    let (content, cut) = fit(content);
    let mut parts: Vec<_> = content.parts.into_iter().filter_map(part).collect();
    if cut {
        parts.push(BlockResult::Unavailable(t("community.part.cut").into()));
    }
    BlockResult::Several(parts)
}

/// Um campo sai com o valor dele; um botão, que ninguém pode usar, não sai.
fn part(part: Part) -> Option<BlockResult> {
    let plain = |text: String| BlockResult::Text {
        text,
        style: TextStyle::Normal,
    };
    let field = |label: String, value: &str| match label.is_empty() {
        true => plain(value.to_owned()),
        false => plain(format!("{label}: {value}")),
    };
    Some(match part {
        Part::Text { text, style } => BlockResult::Text {
            text,
            style: match style {
                Style::Heading => TextStyle::Heading,
                Style::Muted => TextStyle::Muted,
                Style::Error => TextStyle::Error,
                _ => TextStyle::Normal,
            },
        },
        Part::Markdown { text } => BlockResult::Markdown(text),
        Part::Svg { svg, label } => match svg::rewrite(&svg) {
            Ok(drawing) => BlockResult::Drawing {
                svg: drawing.svg,
                label,
            },
            Err(why) => BlockResult::Unavailable(refusal(&why).to_string()),
        },
        Part::List { items } => {
            let items = items.into_iter().map(|item| (item.text, item.detail));
            BlockResult::Items(items.collect())
        }
        Part::Table { columns, rows } => BlockResult::Table { columns, rows },
        Part::Button { .. } => return None,
        Part::Input { label, value, .. } => field(label, &value),
        Part::Checkbox { label, checked, .. } => {
            plain(format!("{} {label}", if checked { "☑" } else { "☐" }))
        }
        Part::Select {
            label,
            value,
            choices,
            ..
        } => {
            let chosen = choices.iter().find(|choice| choice.value == value);
            field(label, chosen.map_or(&value, |choice| &choice.label))
        }
        Part::Link { label, target } => BlockResult::Link {
            label,
            url: site(&target).is_some().then_some(target),
        },
        _ => BlockResult::Unavailable(t("community.part.unknown").into()),
    })
}

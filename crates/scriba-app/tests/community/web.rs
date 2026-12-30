//! O que um plugin busca na internet, com uma de mentira.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use scriba_community::{Fetch, WebCall};
use scriba_plugin_api::{Error, ErrorKind, Response};

use super::blocks::open_with;
use super::notes::{configure, text_of};
use super::*;

const QUOTE: &str = "citacao-do-dia";
const ADD: &str = "community.citacao-do-dia.add";

static OFFLINE: AtomicBool = AtomicBool::new(false);

struct Pretend;

impl Fetch for Pretend {
    fn fetch(&self, call: &WebCall, _: Instant) -> scriba_plugin_api::Result<Response> {
        if OFFLINE.load(Ordering::Relaxed) {
            return Err(Error::new(ErrorKind::Offline, "sem rede"));
        }
        assert_eq!(call.url(), "https://zenquotes.io/api/today");
        let body = r#"[{"q": "Uma frase.", "a": "Alguém"}]"#.to_owned();
        Ok(Response { status: 200, body })
    }
}

pub fn network() -> Box<dyn Fetch> {
    Box::new(Pretend)
}

fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn the_quote_of_the_day_goes_to_the_daily_note(cx: &mut TestAppContext) {
    let config = Config::with(&[QUOTE]);
    let (dir, shell, cx) = open_with(&config, cx, &[("a.md", "a")]);
    configure(&shell, cx, |config| config.daily_format = "---".into());
    // Sem rede, a pessoa fica sabendo e nada muda na nota.
    OFFLINE.store(true, Ordering::Relaxed);
    run_from_palette(cx, ADD);
    until(cx, |cx| has(cx, "plugin-problem-Citação do dia"));
    OFFLINE.store(false, Ordering::Relaxed);
    run_from_palette(cx, ADD);
    until(cx, |cx| active(&shell, cx).as_deref() == Some("---.md"));
    let text = text_of(&shell, cx);
    assert!(
        text.starts_with("> Uma frase.\n> — Alguém, [ZenQuotes]"),
        "{text}"
    );
    drop(dir);
}

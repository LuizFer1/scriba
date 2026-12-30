//! Um Scriba de mentira, para testar um plugin com `cargo test`, sem WASM.

use std::cell::RefCell;

use crate::{Answer, Request};

type Host = Box<dyn FnMut(Request) -> Answer>;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

/// Roda `run` com `host` respondendo aos pedidos desta thread.
///
/// ```
/// use scriba_plugin_api::{Answer, notes, testing};
///
/// let host = |_| Answer::Ok(serde_json::json!(["a.md"]));
/// let list = testing::with_host(host, notes::list);
/// assert_eq!(list.unwrap(), ["a.md"]);
/// ```
pub fn with_host<R>(host: impl FnMut(Request) -> Answer + 'static, run: impl FnOnce() -> R) -> R {
    HOST.set(Some(Box::new(host)));
    let result = run();
    HOST.set(None);
    result
}

/// Sem um Scriba de mentira, tudo é negado.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn exchange(request: &[u8]) -> Vec<u8> {
    use crate::{Error, ErrorKind};

    let answer = match serde_json::from_slice(request) {
        Ok(request) => HOST.with_borrow_mut(|host| match host {
            Some(host) => host(request),
            None => Answer::Error(Error::new(ErrorKind::Denied, "")),
        }),
        Err(error) => Answer::Error(error.into()),
    };
    serde_json::to_vec(&answer).unwrap_or_default()
}

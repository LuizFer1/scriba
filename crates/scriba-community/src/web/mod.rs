//! A internet de um plugin: o que ele pode pedir, e quem busca.

mod address;
mod net;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use scriba_plugin_api::{Error, ErrorKind, Method, Response, Result};
use ureq::http::{HeaderValue, Uri};

use crate::Permission;

pub use net::Net;

/// O maior corpo que um plugin manda.
const SENT: usize = 1 << 20;
/// Os cabeçalhos que ele escolhe. `Host` e `Cookie` ficam de fora: diriam a um
/// servidor que o pedido é de outro lugar, ou de outra pessoa.
const HEADERS: [&str; 4] = ["accept", "accept-language", "authorization", "content-type"];

/// Vai à internet por um plugin. Espera até `until`, na thread dele.
pub trait Fetch: Send {
    fn fetch(&self, call: &WebCall, until: Instant) -> Result<Response>;
}

/// Um pedido já conferido com as permissões do plugin.
#[derive(Clone, Debug)]
pub struct WebCall {
    method: Method,
    url: Uri,
    headers: Vec<(String, String)>,
    body: String,
}

impl WebCall {
    /// `url` só vale em HTTPS, na porta de sempre, sem usuário nem senha e num
    /// endereço escrito no manifesto.
    pub(crate) fn new(
        granted: &BTreeSet<Permission>,
        method: Method,
        url: &str,
        headers: BTreeMap<String, String>,
        body: String,
    ) -> Result<Self> {
        let invalid = |what: &str| Error::new(ErrorKind::Invalid, what);
        let denied = |what: &str| Error::new(ErrorKind::Denied, what);
        // O mesmo valor vai para a rede: ninguém lê o endereço de outro jeito.
        let url: Uri = url.parse().map_err(|_| invalid("invalid address"))?;
        let host = url.host().unwrap_or_default().to_ascii_lowercase();
        let plain = url.authority().is_some_and(|it| !it.as_str().contains('@'));
        let port = url.port_u16().is_none_or(|port| port == 443);
        if url.scheme_str() != Some("https") || !plain || !port {
            return Err(denied("only https, on the default port and without a user"));
        }
        if !granted.contains(&Permission::Network(host)) {
            return Err(denied("this address is not in the manifest"));
        }
        for (name, value) in &headers {
            if !HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
                return Err(denied("this header is not allowed"));
            }
            HeaderValue::from_str(value).map_err(|_| invalid("invalid header"))?;
        }
        if body.len() > SENT {
            return Err(Error::new(ErrorKind::TooLarge, ""));
        }
        let headers = headers.into_iter().collect();
        Ok(Self {
            method,
            url,
            headers,
            body,
        })
    }

    pub fn url(&self) -> String {
        self.url.to_string()
    }

    pub fn headers(&self) -> impl Iterator<Item = (&str, &str)> {
        let pairs = self.headers.iter();
        pairs.map(|(name, value)| (name.as_str(), value.as_str()))
    }

    pub fn body(&self) -> &str {
        &self.body
    }
}

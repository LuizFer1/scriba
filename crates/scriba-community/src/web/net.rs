//! A rede de verdade.

use std::fmt;
use std::time::{Duration, Instant};

use scriba_plugin_api::{Error, ErrorKind, Method, Response};
use ureq::config::Config;
use ureq::http::{Request, Uri};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Proxy};

use super::address::is_public;
use super::{Fetch, WebCall};

/// A maior resposta.
const RECEIVED: u64 = 5 << 20;
/// Menos que a chamada inteira, para o plugin ainda poder dizer que não deu.
const LONGEST: Duration = Duration::from_secs(20);

/// Vai direto ao endereço conferido. Um proxy resolveria o nome por conta
/// própria: com um configurado, nada sai.
pub struct Net(Option<Agent>);

impl Net {
    pub fn new() -> Self {
        if Proxy::try_from_env().is_some() {
            return Self::behind_a_proxy();
        }
        Self::over(Guarded(DefaultResolver::default()), true)
    }

    pub(super) fn behind_a_proxy() -> Self {
        Self(None)
    }

    pub(super) fn over(resolver: impl Resolver, https_only: bool) -> Self {
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Agent::config_builder()
            .https_only(https_only)
            .proxy(None)
            // O endereço novo não passou pela conferência.
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent("Scriba")
            .accept("")
            .accept_encoding("")
            .tls_config(tls)
            .build();
        let connector = DefaultConnector::default();
        Self(Some(Agent::with_parts(config, connector, resolver)))
    }
}

impl Default for Net {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetch for Net {
    fn fetch(&self, call: &WebCall, until: Instant) -> Result<Response, Error> {
        let Some(agent) = &self.0 else {
            let why = "plugins do not use the network behind a proxy";
            return Err(Error::new(ErrorKind::Offline, why));
        };
        let wait = until.saturating_duration_since(Instant::now());
        send(agent, call, wait.min(LONGEST)).map_err(refusal)
    }
}

fn send(agent: &Agent, call: &WebCall, wait: Duration) -> Result<Response, ureq::Error> {
    let mut request = Request::builder().uri(call.url.clone());
    for (name, value) in call.headers() {
        request = request.header(name, value);
    }
    let answer = match call.method {
        Method::Get => {
            let request = agent.configure_request(request.body(())?);
            agent.run(request.timeout_global(Some(wait)).build())
        }
        Method::Post => {
            let request = request.method("POST").body(call.body.as_str())?;
            let request = agent.configure_request(request);
            agent.run(request.timeout_global(Some(wait)).build())
        }
    };
    let mut answer = answer?;
    let body = answer.body_mut().with_config().limit(RECEIVED);
    let body = body.read_to_vec()?;
    Ok(Response {
        status: answer.status().as_u16(),
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

fn refusal(error: ureq::Error) -> Error {
    let kind = match &error {
        ureq::Error::BodyExceedsLimit(_) | ureq::Error::LargeResponseHeader(..) => {
            ErrorKind::TooLarge
        }
        ureq::Error::Other(why) if why.is::<Internal>() => ErrorKind::Denied,
        ureq::Error::BadUri(_) | ureq::Error::Http(_) => ErrorKind::Invalid,
        _ => ErrorKind::Offline,
    };
    Error::new(kind, error.to_string())
}

/// Resolve o nome e recusa se algum endereço dele não é da internet. A conexão
/// só usa o que sai daqui: o nome não é perguntado outra vez.
#[derive(Debug)]
pub(super) struct Guarded<R>(pub(super) R);

impl<R: Resolver> Resolver for Guarded<R> {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        if found.iter().all(|address| is_public(address.ip())) {
            Ok(found)
        } else {
            Err(ureq::Error::Other(Box::new(Internal)))
        }
    }
}

#[derive(Debug)]
struct Internal;

impl fmt::Display for Internal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("this name leads to an internal address")
    }
}

impl std::error::Error for Internal {}

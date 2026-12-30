//! O pouco de HTTP de que a atualização precisa, e quanto esperar quando o
//! servidor pede.

use std::io::{self, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Nunca perguntar de novo antes disto.
pub const MIN_WAIT: Duration = Duration::from_secs(60);
/// Nem adiar para depois disto: é o intervalo normal entre verificações (D26).
pub const MAX_WAIT: Duration = Duration::from_secs(6 * 60 * 60);
/// A primeira espera quando o servidor não diz quanto; dobra a cada recusa.
const FIRST_BACKOFF: Duration = Duration::from_secs(15 * 60);

/// A resposta de um pedido: o status e os cabeçalhos que interessam, como
/// vieram.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// `Location`.
    pub location: Option<String>,
    /// `Retry-After`.
    pub retry_after: Option<String>,
    /// `X-RateLimit-Remaining`.
    pub limit_remaining: Option<String>,
    /// `X-RateLimit-Reset`, em segundos desde 1970.
    pub limit_reset: Option<String>,
}

/// A rede, trocada por um servidor de mentira nos testes. Um status de erro é
/// uma resposta, não um `Err`.
pub trait Fetch {
    /// Pede `url` **sem seguir** redirecionamentos e não lê o conteúdo.
    fn ask(&self, url: &str) -> io::Result<Response>;

    /// Pede `url`, seguindo redirecionamentos. Só com status 200 copia o
    /// conteúdo para `out`; se ele passa de `limit` bytes, o erro é
    /// [`io::ErrorKind::FileTooLarge`].
    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<Response>;
}

/// Segundos desde 1970.
pub(super) fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Quanto o servidor pediu para esperar, se pediu: `Retry-After` em segundos ou,
/// numa recusa por limite (403 ou 429), `X-RateLimit-Reset`.
pub(super) fn asked_wait(response: &Response, now: SystemTime) -> Option<Duration> {
    let number = |value: &Option<String>| value.as_deref()?.trim().parse::<u64>().ok();
    if let Some(seconds) = number(&response.retry_after) {
        return Some(Duration::from_secs(seconds));
    }
    // Com pedidos sobrando, o `reset` não tem a ver com esta recusa.
    let spent = number(&response.limit_remaining).is_none_or(|left| left == 0);
    if !matches!(response.status, 403 | 429) || !spent {
        return None;
    }
    let reset = number(&response.limit_reset)?;
    Some(Duration::from_secs(reset.saturating_sub(unix_seconds(now))))
}

/// A espera depois da `attempts`-ésima recusa seguida, sem o servidor dizer
/// quanto.
pub(super) fn backoff(attempts: u32) -> Duration {
    let doublings = attempts.saturating_sub(1).min(16);
    (FIRST_BACKOFF * (1 << doublings)).min(MAX_WAIT)
}

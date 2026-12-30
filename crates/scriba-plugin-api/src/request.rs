//! O que o plugin pede ao Scriba. Cada pedido espera a resposta.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::runtime;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ask")]
#[non_exhaustive]
pub enum Request {
    #[serde(rename = "notes.list")]
    NotesList,
    #[serde(rename = "notes.read")]
    NotesRead { path: String },
    #[serde(rename = "notes.search")]
    NotesSearch { query: String, limit: u32 },
    #[serde(rename = "notes.create")]
    NotesCreate { path: String, text: String },
    /// `before` é o texto que o plugin leu: se a nota mudou, nada é gravado.
    #[serde(rename = "notes.edit")]
    NotesEdit {
        path: String,
        before: String,
        text: String,
    },
    #[serde(rename = "notes.trash")]
    NotesTrash { path: String },
    #[serde(rename = "notes.daily")]
    NotesDaily { create: bool },
    #[serde(rename = "http")]
    Http {
        method: Method,
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default)]
        body: String,
    },
    #[serde(rename = "store.get")]
    StoreGet { key: String },
    /// `value` nulo apaga.
    #[serde(rename = "store.set")]
    StoreSet { key: String, value: Value },
    #[serde(rename = "open")]
    Open { path: String },
    #[serde(rename = "notice")]
    Notice { text: String },
    #[serde(rename = "refresh")]
    Refresh,
    #[serde(rename = "log")]
    Log { text: String },
    #[serde(rename = "now")]
    Now,
    #[serde(rename = "random")]
    Random { bytes: u32 },
    /// De uma versão mais nova da API: a resposta é [`ErrorKind::Unsupported`].
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Get,
    Post,
}

/// O que volta de um pedido.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Ok(Value),
    Error(Error),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Error {
    pub kind: ErrorKind,
    #[serde(default)]
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ErrorKind {
    /// Não está no manifesto, ou a pessoa não permitiu.
    Denied,
    NotFound,
    /// A nota mudou depois de lida, ou já existe.
    Conflict,
    TooLarge,
    /// Sem rede, ou a rede dos plugins está desligada.
    Offline,
    /// Pedidos demais nesta chamada.
    Limited,
    /// O Scriba é mais antigo que o pedido.
    Unsupported,
    /// O pedido não faz sentido, ou o plugin devolveu o próprio erro.
    #[serde(other)]
    Invalid,
}

impl Error {
    pub fn new(kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() {
            write!(f, "{:?}", self.kind)
        } else {
            f.write_str(&self.detail)
        }
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(detail: String) -> Self {
        Self::new(ErrorKind::Invalid, detail)
    }
}

impl From<&str> for Error {
    fn from(detail: &str) -> Self {
        detail.to_owned().into()
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        error.to_string().into()
    }
}

/// O que veio da rede, qualquer que seja o status.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    pub fn new(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
        }
    }
}

/// A hora de agora, no relógio e no fuso da pessoa.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Now {
    /// `2026-12-29`.
    pub date: String,
    /// `19:42:08`.
    pub time: String,
    /// `America/Sao_Paulo`.
    pub zone: String,
    /// Quanto o fuso está à frente do UTC; negativo no Brasil.
    pub offset_minutes: i32,
    /// Milissegundos desde 1970, em UTC.
    pub unix_ms: i64,
}

fn ask<T: DeserializeOwned>(request: &Request) -> Result<T> {
    match runtime::ask(request)? {
        Answer::Ok(value) => Ok(serde_json::from_value(value)?),
        Answer::Error(error) => Err(error),
    }
}

/// As notas do vault aberto, pelo caminho (`pasta/nota.md`). Ler pede
/// `notes:read`; o resto, `notes:write`. As pastas excluídas não existem aqui, e
/// um caminho só vale escrito como em [`notes::list`].
///
/// Nada muda enquanto o Scriba desenha: num bloco, num painel ou no indicador,
/// gravar devolve [`ErrorKind::Denied`].
pub mod notes {
    use super::{Request, Result, ask};

    pub fn list() -> Result<Vec<String>> {
        ask(&Request::NotesList)
    }

    pub fn read(path: &str) -> Result<String> {
        let path = path.to_owned();
        ask(&Request::NotesRead { path })
    }

    /// Os caminhos das notas que a busca do Scriba acha, até `limit`.
    pub fn search(query: &str, limit: u32) -> Result<Vec<String>> {
        let query = query.to_owned();
        ask(&Request::NotesSearch { query, limit })
    }

    /// Cria a nota e devolve o caminho dela, com as pastas escritas como já
    /// estão no vault; [`super::ErrorKind::Conflict`] se ela já existe.
    pub fn create(path: &str, text: &str) -> Result<String> {
        let (path, text) = (path.to_owned(), text.to_owned());
        ask(&Request::NotesCreate { path, text })
    }

    /// Troca o texto da nota pelo que `change` devolve.
    pub fn edit(path: &str, change: impl FnOnce(&str) -> String) -> Result<()> {
        let before = read(path)?;
        let text = change(&before);
        let path = path.to_owned();
        ask(&Request::NotesEdit { path, before, text })
    }

    /// Manda a nota para a lixeira do sistema.
    pub fn trash(path: &str) -> Result<()> {
        let path = path.to_owned();
        ask(&Request::NotesTrash { path })
    }

    /// O caminho da nota do dia, na pasta e no formato do vault. Com `create`,
    /// ela passa a existir.
    pub fn daily(create: bool) -> Result<String> {
        ask(&Request::NotesDaily { create })
    }
}

/// O que o plugin guarda de uma vez para outra, só dele: até 1 MB.
pub mod store {
    use super::{Request, Result, Value, ask};

    /// O que está guardado em `key`, ou nulo.
    pub fn get(key: &str) -> Result<Value> {
        let key = key.to_owned();
        ask(&Request::StoreGet { key })
    }

    /// Guarda `value` em `key`; nulo apaga.
    pub fn set(key: &str, value: impl Into<Value>) -> Result<()> {
        let (key, value) = (key.to_owned(), value.into());
        ask(&Request::StoreSet { key, value })
    }
}

/// O Scriba em volta do plugin.
pub mod app {
    use super::{Now, Request, Result, ask};

    /// Abre uma nota, só em resposta a um comando ou a um clique.
    pub fn open(path: &str) -> Result<()> {
        let path = path.to_owned();
        ask(&Request::Open { path })
    }

    /// Mostra um aviso curto, um por chamada.
    pub fn notice(text: &str) -> Result<()> {
        let text = text.to_owned();
        ask(&Request::Notice { text })
    }

    /// Pede para desenhar de novo tudo o que é do plugin.
    pub fn refresh() -> Result<()> {
        ask(&Request::Refresh)
    }

    /// Escreve no registro de mensagens do plugin.
    pub fn log(text: &str) -> Result<()> {
        let text = text.to_owned();
        ask(&Request::Log { text })
    }

    /// A hora. O relógio do Rust não funciona dentro de um plugin.
    pub fn now() -> Result<Now> {
        ask(&Request::Now)
    }

    /// Até 1024 bytes sorteados pelo sistema.
    pub fn random(bytes: u32) -> Result<Vec<u8>> {
        ask(&Request::Random { bytes })
    }

    /// Um número de 0 a `below`, sem ele; 0 se `below` é 0.
    pub fn pick(below: usize) -> Result<usize> {
        let bytes = random(8)?;
        let number = bytes
            .iter()
            .fold(0_u64, |all, byte| all << 8 | u64::from(*byte));
        Ok(number.checked_rem(below as u64).unwrap_or(0) as usize)
    }
}

/// A internet, só nos endereços do manifesto (`network:<endereço>`) e por
/// HTTPS.
pub mod http {
    use super::{BTreeMap, Method, Request, Response, Result, ask};

    pub fn get(url: &str) -> Result<Response> {
        send(Method::Get, url, &[], "")
    }

    /// Cabeçalhos aceitos: `Accept`, `Accept-Language`, `Authorization` e
    /// `Content-Type`.
    pub fn send(
        method: Method,
        url: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<Response> {
        let headers: BTreeMap<_, _> = headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        ask(&Request::Http {
            method,
            url: url.to_owned(),
            headers,
            body: body.to_owned(),
        })
    }
}

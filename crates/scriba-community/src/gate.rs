//! A porta entre um plugin e o Scriba: o que ele não tem permissão de pedir
//! para aqui, e o que não depende da janela se responde aqui.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use jiff::Zoned;
use scriba_plugin_api::{Answer, Error, ErrorKind, Message, Method, Now, Request, Result};
use serde_json::Value;

use crate::store::Store;
use crate::{Fetch, Host, Log, Permission, WebCall};

/// O maior sorteio de uma vez, em bytes.
const RANDOM: u32 = 1024;

pub struct Gate {
    granted: BTreeSet<Permission>,
    store: Store,
    log: Log,
    web: Box<dyn Fetch>,
    /// Quem responde ao que passa: as notas e a janela.
    app: Box<dyn Host>,
    turn: Turn,
    /// O que só vale uma vez por chamada, e já foi.
    opened: bool,
    noticed: bool,
}

/// O que deu motivo à chamada em curso.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// O Scriba está desenhando: nada muda.
    Drawing,
    /// O plugin ligou, ou uma nota foi gravada.
    Happened,
    /// A pessoa usou um comando ou clicou.
    Asked,
}

impl Gate {
    pub fn new(
        granted: BTreeSet<Permission>,
        store: Store,
        log: Log,
        web: Box<dyn Fetch>,
        app: Box<dyn Host>,
    ) -> Self {
        Self {
            granted,
            store,
            log,
            web,
            app,
            turn: Turn::Drawing,
            opened: false,
            noticed: false,
        }
    }

    fn allows(&self, request: &Request) -> bool {
        let has = |permission| self.granted.contains(&permission);
        match request {
            Request::NotesList | Request::NotesRead { .. } | Request::NotesSearch { .. } => {
                has(Permission::ReadNotes) || has(Permission::WriteNotes)
            }
            Request::NotesDaily { create: false } => has(Permission::WriteNotes),
            Request::NotesCreate { .. }
            | Request::NotesEdit { .. }
            | Request::NotesTrash { .. }
            | Request::NotesDaily { .. } => {
                has(Permission::WriteNotes) && self.turn != Turn::Drawing
            }
            Request::Open { .. } => self.turn == Turn::Asked,
            // Pedir de novo no meio do desenho não acabaria nunca.
            Request::Refresh => self.turn != Turn::Drawing,
            Request::StoreGet { .. }
            | Request::StoreSet { .. }
            | Request::Notice { .. }
            | Request::Log { .. }
            | Request::Now
            | Request::Random { .. } => true,
            // Qual endereço, é [`WebCall`] que confere.
            Request::Http { .. } => true,
            // Um pedido novo nasce negado.
            _ => false,
        }
    }
}

impl Gate {
    fn browse(
        &self,
        method: Method,
        url: &str,
        headers: BTreeMap<String, String>,
        body: String,
        until: Instant,
    ) -> Result<Value> {
        let call = WebCall::new(&self.granted, method, url, headers, body);
        let answer = call.and_then(|call| self.web.fetch(&call, until));
        if let Err(why) = &answer {
            self.log.problem(&format!("http: {why}"));
        }
        Ok(serde_json::to_value(answer?)?)
    }
}

impl Host for Gate {
    fn begin(&mut self, message: &Message) {
        self.turn = match message {
            Message::Command { .. } | Message::Event(_) => Turn::Asked,
            Message::Start | Message::Saved { .. } => Turn::Happened,
            _ => Turn::Drawing,
        };
        self.opened = false;
        self.noticed = false;
        self.app.begin(message);
    }

    fn answer(&mut self, request: Request, until: Instant) -> Answer {
        if !self.allows(&request) {
            return Answer::Error(Error::new(ErrorKind::Denied, ""));
        }
        let repeated = match request {
            Request::Open { .. } => std::mem::replace(&mut self.opened, true),
            Request::Notice { .. } => std::mem::replace(&mut self.noticed, true),
            _ => false,
        };
        if repeated {
            return Answer::Error(Error::new(ErrorKind::Limited, ""));
        }
        let result = match request {
            Request::StoreGet { key } => Ok(self.store.get(&key)),
            Request::StoreSet { key, value } => self.store.set(key, value).map(|()| Value::Null),
            Request::Log { text } => {
                self.log.write(&text);
                Ok(Value::Null)
            }
            Request::Http {
                method,
                url,
                headers,
                body,
            } => self.browse(method, &url, headers, body, until),
            Request::Now => now(),
            Request::Random { bytes } => random(bytes),
            other => return self.app.answer(other, until),
        };
        result.map_or_else(Answer::Error, Answer::Ok)
    }
}

fn now() -> Result<Value> {
    let now = Zoned::now();
    let mut time = Now::default();
    time.date = now.date().to_string();
    time.time = now.strftime("%H:%M:%S").to_string();
    time.zone = now.time_zone().iana_name().unwrap_or("UTC").to_owned();
    time.offset_minutes = now.offset().seconds() / 60;
    time.unix_ms = now.timestamp().as_millisecond();
    Ok(serde_json::to_value(time)?)
}

fn random(bytes: u32) -> Result<Value> {
    if bytes > RANDOM {
        return Err(Error::new(ErrorKind::TooLarge, ""));
    }
    let mut drawn = vec![0_u8; bytes as usize];
    getrandom::fill(&mut drawn).map_err(|error| Error::from(error.to_string()))?;
    Ok(drawn.into())
}

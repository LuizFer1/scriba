//! O que o Scriba diz ao plugin, e o que ele responde.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Content;

/// Uma chamada: a mensagem e o que o plugin precisa saber para respondê-la.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Call {
    pub message: Message,
    pub context: Context,
}

impl Call {
    pub fn new(message: Message, context: Context) -> Self {
        Self { message, context }
    }
}

/// O Scriba só manda o que o manifesto declarou, e [`Message::Start`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Message {
    /// A memória é nova (o plugin ligou, ou falhou antes) ou o vault é outro.
    Start,
    Command {
        id: String,
    },
    Block(Block),
    Panel(Panel),
    Event(Event),
    Status,
    /// Uma nota foi gravada, por quem não é plugin.
    Saved {
        path: String,
    },
    /// De uma versão mais nova da API.
    #[serde(other)]
    Unknown,
}

/// Um bloco de código a desenhar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Block {
    pub language: String,
    pub body: String,
    /// O mesmo enquanto o bloco estiver na tela, para guardar o que é dele.
    pub key: String,
    /// A largura disponível, em pixels.
    pub width: f32,
}

/// Um painel ou uma aba a desenhar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Panel {
    /// O id do manifesto.
    pub id: String,
    pub width: f32,
}

/// A pessoa usou um botão ou mudou um campo. A resposta é o conteúdo novo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Event {
    pub source: Source,
    /// O id da parte.
    pub part: String,
    /// O texto do campo, se a caixa está marcada, ou nulo num botão.
    #[serde(default)]
    pub value: Value,
}

/// De que conteúdo veio um [`Event`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Source {
    Block(Block),
    Panel(Panel),
}

/// O que há em volta da chamada.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Context {
    /// A versão da API do Scriba.
    pub api: String,
    /// `pt-BR` ou `en`.
    pub language: String,
    /// O nome do vault aberto.
    pub vault: Option<String>,
    /// A nota em que está o bloco ou, no resto, a que está em foco. Só com a
    /// permissão de ler notas, e nunca uma de pasta excluída.
    pub note: Option<String>,
    /// As opções do manifesto, com o que a pessoa escolheu.
    pub options: BTreeMap<String, Value>,
    pub theme: Theme,
}

impl Context {
    /// O texto da opção `id`; vazio se não há.
    pub fn text(&self, id: &str) -> &str {
        self.options
            .get(id)
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    pub fn number(&self, id: &str) -> Option<f64> {
        self.options.get(id).and_then(Value::as_f64)
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.options.get(id).and_then(Value::as_bool) == Some(true)
    }
}

/// As cores em uso, para um SVG combinar com o resto. São `#rrggbb`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Theme {
    pub dark: bool,
    pub background: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub border: String,
}

/// A resposta de uma chamada. Cada mensagem usa o campo dela.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Reply {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<Content>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// O que deu errado, para mostrar à pessoa.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

// Para o Scriba e para os testes de um plugin; o resto se põe campo a campo.
impl Block {
    pub fn new(language: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            language: language.into(),
            body: body.into(),
            ..Self::default()
        }
    }
}

impl Panel {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ..Self::default()
        }
    }
}

impl Event {
    pub fn new(source: Source, part: impl Into<String>, value: impl Into<Value>) -> Self {
        Self {
            source,
            part: part.into(),
            value: value.into(),
        }
    }
}

//! O que um plugin mostra. O Scriba desenha cada parte com o tema em uso.

use serde::{Deserialize, Serialize};

/// Uma lista de partes, de cima para baixo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Content {
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Part {
    Text {
        text: String,
        #[serde(default)]
        style: TextStyle,
    },
    /// Sem imagens de fora nem blocos de plugins.
    Markdown {
        text: String,
    },
    /// Formas, caminhos, texto e grupos; o resto é recusado. `label` é o que o
    /// leitor de tela diz.
    Svg {
        svg: String,
        label: String,
    },
    List {
        items: Vec<Item>,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Button {
        id: String,
        label: String,
        #[serde(default)]
        main: bool,
    },
    Input {
        id: String,
        label: String,
        #[serde(default)]
        value: String,
        #[serde(default)]
        placeholder: String,
    },
    Checkbox {
        id: String,
        label: String,
        #[serde(default)]
        checked: bool,
    },
    Select {
        id: String,
        label: String,
        #[serde(default)]
        value: String,
        choices: Vec<Choice>,
    },
    /// Uma nota do vault, pelo caminho, ou um endereço `https://`. O endereço
    /// só abre com o clique, e o destino fica à vista.
    Link {
        label: String,
        target: String,
    },
    /// De uma versão mais nova da API: aparece como um aviso.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TextStyle {
    Heading,
    Muted,
    Error,
    #[default]
    #[serde(other)]
    Normal,
}

/// Uma linha de uma lista.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Item {
    pub text: String,
    /// À direita, mais apagado.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// A nota que o clique abre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// O que se escolhe num campo de escolha: `value` volta no evento, `label`
/// aparece.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Choice {
    pub value: String,
    pub label: String,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

impl From<Vec<Part>> for Content {
    fn from(parts: Vec<Part>) -> Self {
        Self { parts }
    }
}

impl Content {
    /// Um parágrafo só.
    pub fn text(text: impl Into<String>) -> Self {
        Self::default().with(Part::text(text))
    }

    pub fn markdown(text: impl Into<String>) -> Self {
        Self::default().with(Part::Markdown { text: text.into() })
    }

    pub fn svg(svg: impl Into<String>, label: impl Into<String>) -> Self {
        Self::default().with(Part::Svg {
            svg: svg.into(),
            label: label.into(),
        })
    }

    #[must_use]
    pub fn with(mut self, part: Part) -> Self {
        self.parts.push(part);
        self
    }
}

impl Part {
    pub fn text(text: impl Into<String>) -> Self {
        Self::styled(text, TextStyle::Normal)
    }

    pub fn styled(text: impl Into<String>, style: TextStyle) -> Self {
        Self::Text {
            text: text.into(),
            style,
        }
    }

    pub fn button(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Button {
            id: id.into(),
            label: label.into(),
            main: false,
        }
    }

    pub fn link(label: impl Into<String>, target: impl Into<String>) -> Self {
        Self::Link {
            label: label.into(),
            target: target.into(),
        }
    }
}

impl Item {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    #[must_use]
    pub fn note(mut self, path: impl Into<String>) -> Self {
        self.note = Some(path.into());
        self
    }
}

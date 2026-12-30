//! O conteúdo de um plugin num bloco ou num painel. O Scriba desenha cada parte
//! com o tema em uso; o plugin só diz o que ela é.

mod fields;
mod paint;
mod problem;
mod view;

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;
use scriba_community::svg::Refused;
use scriba_plugin_api::{Item, Part, TextStyle};
use scriba_shell::editor::MarkdownEditor;
use scriba_shell::workspace::note_view::still_text;
use serde_json::Value;

use fields::Field;
pub(crate) use paint::{Painted, Painter, Picture, Ready};
pub(crate) use problem::problem;
pub(crate) use view::refusal;

/// O que a pessoa fez no conteúdo.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Usou um botão ou mudou um campo.
    Used { part: String, value: Value },
    /// Quer abrir esta nota.
    Note(String),
}

/// Uma parte na tela.
enum Shown {
    Text(SharedString, TextStyle),
    Markdown(Entity<MarkdownEditor>),
    Picture(Picture),
    Refused(Refused),
    List(Arc<Vec<Item>>),
    Table(Arc<Vec<String>>, Arc<Vec<Vec<String>>>),
    /// Um botão, um campo, um link ou uma parte que este Scriba não conhece.
    Control(Part),
}

pub struct ContentView {
    parts: Vec<Shown>,
    cut: bool,
    /// O tamanho do texto, sem zoom; sem ele, o das notas.
    text_size: Option<f32>,
    /// Falso dentro de uma nota embutida, onde nada é clicável.
    interactive: bool,
    fields: HashMap<String, Field>,
    /// Os pixels de tela por pixel dos desenhos atuais.
    scale: f32,
    repaint: Option<Task<()>>,
}

impl EventEmitter<Act> for ContentView {}

impl ContentView {
    pub(crate) fn new(text_size: Option<f32>, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| this.drop_pictures(cx)).detach();
        Self {
            parts: Vec::new(),
            cut: false,
            text_size,
            interactive: true,
            fields: HashMap::new(),
            scale: 0.,
            repaint: None,
        }
    }

    pub(crate) fn set_interactive(&mut self, interactive: bool) {
        self.interactive = interactive;
    }

    /// Troca o conteúdo pelo novo, pintado em `scale`. O que a pessoa está
    /// digitando num campo que continua fica como está.
    pub(crate) fn set(&mut self, ready: Ready, scale: f32, cx: &mut Context<Self>) {
        self.drop_pictures(cx);
        self.repaint = None;
        self.scale = scale;
        self.cut = ready.cut;
        let mut texts = self.parts.drain(..).filter_map(|part| match part {
            Shown::Markdown(text) => Some(text),
            _ => None,
        });
        let size = self.text_size;
        let parts = ready.parts.into_iter().map(|part| match part {
            Painted::Picture(picture) => Shown::Picture(picture),
            Painted::Refused(why) => Shown::Refused(why),
            Painted::Plain(part) => match part {
                Part::Text { text, style } => Shown::Text(text.into(), style),
                Part::Markdown { text } => Shown::Markdown(match texts.next() {
                    Some(kept) => {
                        if kept.read(cx).text() != text {
                            kept.update(cx, |kept, cx| kept.set_text(&text, cx));
                        }
                        kept
                    }
                    None => still_text(&text, size, cx),
                }),
                Part::List { items } => Shown::List(Arc::new(items)),
                Part::Table { columns, rows } => Shown::Table(Arc::new(columns), Arc::new(rows)),
                part => Shown::Control(part),
            },
        });
        let parts: Vec<_> = parts.collect();
        drop(texts);
        self.parts = parts;
        self.receive_fields();
        cx.notify();
    }

    fn pictures(&self) -> impl Iterator<Item = &Picture> {
        self.parts.iter().filter_map(|part| match part {
            Shown::Picture(picture) => Some(picture),
            _ => None,
        })
    }

    /// Devolve a memória de vídeo.
    fn drop_pictures(&mut self, cx: &mut App) {
        for picture in self.pictures() {
            cx.drop_image(picture.image.clone(), None);
        }
    }

    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    /// Os bytes que os desenhos ocupam.
    pub(crate) fn bytes(&self) -> usize {
        let pixels = self.pictures().map(|picture| {
            let size = picture.image.size(0);
            size.width.0 as usize * size.height.0 as usize
        });
        pixels.sum::<usize>() * 4
    }

    /// Pinta de novo quando o zoom ou o monitor mudam; até lá as imagens de
    /// agora aparecem esticadas.
    fn follow_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        if self.scale == scale {
            return;
        }
        self.scale = scale;
        let pictures: Vec<_> = self.pictures().cloned().collect();
        if pictures.is_empty() {
            return;
        }
        let renderer = cx.svg_renderer();
        let painter = Painter { renderer, scale };
        let images = cx
            .background_executor()
            .spawn(async move { painter.repaint(&pictures) });
        self.repaint = Some(cx.spawn(async move |this, cx| {
            let images = images.await;
            this.update(cx, |this, cx| this.swap(images, cx)).ok();
        }));
    }

    fn swap(&mut self, images: Vec<Option<Arc<RenderImage>>>, cx: &mut Context<Self>) {
        let pictures = self.parts.iter_mut().filter_map(|part| match part {
            Shown::Picture(picture) => Some(picture),
            _ => None,
        });
        for (picture, image) in pictures.zip(images) {
            if let Some(image) = image {
                cx.drop_image(std::mem::replace(&mut picture.image, image), None);
            }
        }
        cx.notify();
    }

    /// O texto mostrado, parte por parte. Para os testes.
    pub fn texts(&self, cx: &App) -> Vec<String> {
        let shown = |part: &Shown| match part {
            Shown::Text(text, _) => text.to_string(),
            Shown::Markdown(text) => text.read(cx).text().to_owned(),
            Shown::Picture(picture) => picture.label.clone(),
            Shown::Refused(why) => refusal(why).to_string(),
            Shown::List(items) => {
                let items = items.iter().map(|item| item.text.as_str());
                items.collect::<Vec<_>>().join("\n")
            }
            Shown::Table(_, rows) => {
                let rows = rows.iter().map(|row| row.join("|"));
                rows.collect::<Vec<_>>().join("\n")
            }
            Shown::Control(part) => format!("{part:?}"),
        };
        self.parts.iter().map(shown).collect()
    }
}

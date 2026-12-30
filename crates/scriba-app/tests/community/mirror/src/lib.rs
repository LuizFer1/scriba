//! Mostra o conteúdo escrito em JSON no corpo do bloco, e conta o que recebeu.
//! Um comando faz os pedidos escritos no id dele e guarda as respostas.

use scriba_plugin_api::runtime::ask;
use scriba_plugin_api::{
    Answer, Block, Content, Context, Event, Panel, Part, Plugin, Request, Result, Source, notes,
    plugin, store,
};

#[derive(Default)]
struct Mirror {
    calls: usize,
}

plugin!(Mirror);

impl Mirror {
    fn show(&self, block: &Block) -> Result<Content> {
        match block.body.trim() {
            "pede" => {
                let list = ask(&Request::NotesList)?;
                Ok(Content::text(serde_json::to_string(&list)?))
            }
            "guardado" => {
                let kept = ["starts", "saved"].map(|key| store::get(key).unwrap_or_default());
                Ok(Content::text(serde_json::to_string(&kept)?))
            }
            "panic" => panic!("de propósito"),
            "erro" if self.calls == 1 => Err("sem dados".to_owned().into()),
            json if json.starts_with('{') => {
                Ok(serde_json::from_str(json).map_err(|error| error.to_string())?)
            }
            text => Ok(Content::text(format!("{text} #{}", self.calls))),
        }
    }
}

impl Plugin for Mirror {
    fn start(&mut self, _: &Context) -> Result<()> {
        let starts = store::get("starts")?.as_u64().unwrap_or(0);
        store::set("starts", starts + 1)
    }

    /// Anota a nota gravada e grava outra.
    fn saved(&mut self, path: &str, _: &Context) -> Result<()> {
        let mut saved = store::get("saved")?.as_array().cloned().unwrap_or_default();
        saved.push(path.into());
        store::set("saved", saved)?;
        notes::create(&format!("eco-{path}"), "eco").map(drop)
    }

    /// `id` é uma lista de pedidos, em JSON.
    fn command(&mut self, id: &str, _: &Context) -> Result<()> {
        let requests: Vec<Request> = serde_json::from_str(id)?;
        let answers: Result<Vec<Answer>> = requests.iter().map(ask).collect();
        store::set("answers", serde_json::to_value(answers?)?)
    }

    fn status(&mut self, _: &Context) -> Result<Option<String>> {
        Ok(Some(store::get("answers")?.to_string()))
    }

    fn block(&mut self, block: &Block, context: &Context) -> Result<Content> {
        self.calls += 1;
        if block.body.trim() == "opções" {
            return Ok(Content::text(serde_json::to_string(&context.options)?));
        }
        self.show(block)
    }

    /// O id, a nota em foco e quantas vezes desenhou; falha numa nota `panic`.
    fn panel(&mut self, panel: &Panel, context: &Context) -> Result<Content> {
        self.calls += 1;
        let note = context.note.as_deref().unwrap_or("nenhuma");
        assert_ne!(note, "panic.md");
        let text = format!("{} {note} #{}", panel.id, self.calls);
        Ok(Content::text(text).with(Part::button("usar", "Usar")))
    }

    /// O mesmo conteúdo, com o que a pessoa fez no fim.
    fn event(&mut self, event: &Event, _: &Context) -> Result<Content> {
        let shown = match &event.source {
            Source::Block(block) => self.show(block)?,
            Source::Panel(panel) => Content::text(&panel.id),
            _ => Content::default(),
        };
        let did = format!("{}={}", event.part, event.value);
        Ok(shown.with(Part::text(did)))
    }
}

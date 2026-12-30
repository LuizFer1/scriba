//! Mostra o conteúdo escrito em JSON no corpo do bloco, e conta o que recebeu.

use scriba_plugin_api::{Block, Content, Context, Event, Part, Plugin, Result, Source, plugin};

#[derive(Default)]
struct Mirror {
    calls: usize,
}

plugin!(Mirror);

impl Mirror {
    fn show(&self, block: &Block) -> Result<Content> {
        match block.body.trim() {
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
    fn block(&mut self, block: &Block, _: &Context) -> Result<Content> {
        self.calls += 1;
        self.show(block)
    }

    /// O mesmo conteúdo, com o que a pessoa fez no fim.
    fn event(&mut self, event: &Event, _: &Context) -> Result<Content> {
        let Source::Block(block) = &event.source else {
            return Ok(Content::default());
        };
        let did = format!("{}={}", event.part, event.value);
        Ok(self.show(block)?.with(Part::text(did)))
    }
}

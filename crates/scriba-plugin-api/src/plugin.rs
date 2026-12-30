//! O tipo que um plugin implementa.

use crate::{Block, Call, Content, Context, Event, Message, Panel, Reply, Result};

/// Um plugin. Ele nasce de novo, com `Default`, sempre que a memória é nova: o
/// que precisa durar vai para [`crate::store`].
///
/// Só implemente o que o manifesto declara. Um erro devolvido aparece para a
/// pessoa e no registro; só uma pane (`panic`) ou um limite estourado conta
/// como falha.
#[allow(unused_variables)]
pub trait Plugin: Default + 'static {
    /// A memória é nova ou o vault é outro.
    fn start(&mut self, context: &Context) -> Result<()> {
        Ok(())
    }

    fn command(&mut self, id: &str, context: &Context) -> Result<()> {
        Ok(())
    }

    fn block(&mut self, block: &Block, context: &Context) -> Result<Content> {
        Ok(Content::default())
    }

    fn panel(&mut self, panel: &Panel, context: &Context) -> Result<Content> {
        Ok(Content::default())
    }

    /// Um botão ou um campo do conteúdo; devolve o conteúdo novo.
    fn event(&mut self, event: &Event, context: &Context) -> Result<Content> {
        Ok(Content::default())
    }

    /// O texto do indicador na barra; `None` o esconde.
    fn status(&mut self, context: &Context) -> Result<Option<String>> {
        Ok(None)
    }

    /// Uma nota foi gravada, por quem não é plugin.
    fn saved(&mut self, path: &str, context: &Context) -> Result<()> {
        Ok(())
    }
}

/// Responde a uma chamada. É o que [`crate::plugin!`] usa; serve também a
/// testes, com [`crate::testing`].
pub fn answer(plugin: &mut impl Plugin, call: &Call) -> Reply {
    let context = &call.context;
    let mut reply = Reply::default();
    let result = match &call.message {
        Message::Start => plugin.start(context),
        Message::Command { id } => plugin.command(id, context),
        Message::Saved { path } => plugin.saved(path, context),
        Message::Status => plugin.status(context).map(|text| reply.status = text),
        Message::Block(block) => show(plugin.block(block, context), &mut reply),
        Message::Panel(panel) => show(plugin.panel(panel, context), &mut reply),
        Message::Event(event) => show(plugin.event(event, context), &mut reply),
        Message::Unknown => Ok(()),
    };
    reply.error = result.err().map(|error| error.to_string());
    reply
}

fn show(content: Result<Content>, reply: &mut Reply) -> Result<()> {
    content.map(|content| reply.content = Some(content))
}

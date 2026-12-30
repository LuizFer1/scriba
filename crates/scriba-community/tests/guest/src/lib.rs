//! O plugin que faz de tudo para derrubar o Scriba, um comando por abuso.

use std::hint::black_box;

use scriba_plugin_api::{Block, Content, Context, Plugin, Result, app, notes, plugin, store};

#[derive(Default)]
struct Abuse {
    started: usize,
    calls: usize,
}

plugin!(Abuse);

impl Plugin for Abuse {
    fn start(&mut self, _: &Context) -> Result<()> {
        self.started += 1;
        Ok(())
    }

    fn command(&mut self, id: &str, _: &Context) -> Result<()> {
        match id {
            "panic" => panic!("de propósito"),
            "loop" => loop {
                black_box(id);
            },
            "memory" => {
                let mut kept = Vec::new();
                loop {
                    kept.push(vec![1_u8; 1 << 20]);
                    black_box(&kept);
                }
            }
            "recursion" => {
                fn deeper(level: u64) -> u64 {
                    if black_box(level) == u64::MAX {
                        return 0;
                    }
                    black_box(deeper(level + 1)) + 1
                }
                black_box(deeper(0));
            }
            "fill" => {
                let mut large = vec![0_u8; 50 << 20];
                loop {
                    large.fill(black_box(7));
                    black_box(&large);
                }
            }
            "asks" => loop {
                notes::list().ok();
            },
            "count" => {
                let refused = (0..1_500).filter(|_| app::log("x").is_err()).count();
                return Err(refused.to_string().into());
            }
            "writes" => {
                let refused = (0..150)
                    .filter(|turn| store::set("turn", *turn).is_err())
                    .count();
                return Err(refused.to_string().into());
            }
            "read" => {
                notes::list()?;
                return Err(notes::read("a.md")?.into());
            }
            _ => {}
        }
        Ok(())
    }

    /// O corpo volta inteiro; sem corpo, quantas vezes ele nasceu e foi chamado.
    fn block(&mut self, block: &Block, _: &Context) -> Result<Content> {
        self.calls += 1;
        Ok(Content::text(if block.body.is_empty() {
            format!("{} {}", self.started, self.calls)
        } else {
            block.body.clone()
        }))
    }
}

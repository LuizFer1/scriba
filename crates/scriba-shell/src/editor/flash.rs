//! Destaque passageiro do trecho a que um link `[[nota#trecho]]` levou.

use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;

use gpui_kit::*;

use super::find::match_color;
use super::{MarkdownEditor, leaf_key, preview};

const FLASH_FOR: Duration = Duration::from_secs(1);

/// O trecho destacado e o timer que o apaga; soltar o timer o cancela.
pub(super) struct Flash {
    range: Range<usize>,
    _timer: Task<()>,
}

impl MarkdownEditor {
    /// Destaca `range` por cerca de um segundo, no lugar de outro destaque.
    pub fn flash(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH_FOR).await;
            this.update(cx, |this, cx| {
                this.flash = None;
                cx.notify();
            })
            .ok();
        });
        self.flash = Some(Flash {
            range,
            _timer: timer,
        });
        cx.notify();
    }

    pub fn flash_range(&self) -> Option<Range<usize>> {
        self.flash.as_ref().map(|flash| flash.range.clone())
    }

    pub(super) fn highlight_flash(
        &self,
        decorations: &mut HashMap<u64, Vec<(Range<usize>, Hsla)>>,
        window: &Window,
        cx: &App,
    ) {
        let Some(flash) = self.flash.as_ref() else {
            return;
        };
        let (range, color) = (&flash.range, match_color(cx));
        let source = self.text();
        let first = preview::unit_at(&self.units, range.start);
        let last = preview::unit_at(&self.units, range.end.saturating_sub(1).max(range.start));
        for ix in first..=last {
            let Some(unit) = self.units.get(ix) else {
                continue;
            };
            for part in self.parts(source, unit, self.is_revealed(ix, window)) {
                let shown = part.display.to_display(range.start.max(unit.range.start))
                    ..part.display.to_display(range.end.min(unit.range.end));
                if !shown.is_empty() {
                    decorations
                        .entry(leaf_key(ix, part.part))
                        .or_default()
                        .push((shown, color));
                }
            }
        }
    }
}

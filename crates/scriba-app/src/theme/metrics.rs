//! Medidas do casco e escala de espaçamento e cantos (em px lógicos, antes do zoom).

pub const RAIL_WIDTH: f32 = 48.;
pub const RAIL_ICON_SIZE: f32 = 20.;
pub const RAIL_BAR_WIDTH: f32 = 3.;
pub const RAIL_BAR_HEIGHT: f32 = 24.;
pub const RAIL_BAR_RADIUS: f32 = 2.;

pub const SIDEBAR_WIDTH: f32 = 280.;
pub const SIDEBAR_MIN: f32 = 220.;
pub const SIDEBAR_MAX: f32 = 400.;

pub const RIGHT_PANEL_WIDTH: f32 = 300.;
pub const RIGHT_PANEL_MIN: f32 = 240.;
pub const RIGHT_PANEL_MAX: f32 = 400.;

pub const TREE_ROW_HEIGHT: f32 = 30.;
pub const TASK_ROW_HEIGHT: f32 = 40.;
pub const HOUR_HEIGHT: f32 = 56.;

/// Coluna do bloco "nenhuma nota aberta".
pub const EMPTY_COLUMN_WIDTH: f32 = 520.;
/// Largura máxima da lista de tarefas, centrada no painel.
pub const LIST_MAX_WIDTH: f32 = 1120.;
/// Colunas fixas da linha de tarefa: nota e prazo.
pub const NOTE_COLUMN: f32 = 140.;
pub const DUE_COLUMN: f32 = 100.;
/// Caixa do ícone nos estados vazios dos painéis.
pub const EMPTY_ICON_BOX: f32 = 36.;
/// Título dos estados vazios: 15 px no rem padrão.
pub const EMPTY_TITLE_REM: f32 = 0.9375;

/// Altura da barra de status.
pub const STATUS_BAR_HEIGHT: f32 = 28.;

/// Largura da paleta; a janela estreita a limita por `max_w`.
pub const PALETTE_WIDTH: f32 = 680.;
/// Folga mínima entre a paleta e a borda da janela.
pub const PALETTE_MARGIN: f32 = 32.;
/// Texto do campo da paleta: 17 px. O Kit aplica 0,875 do tamanho ao texto.
pub const PALETTE_INPUT_SIZE: f32 = 17. / 0.875;
/// Largura máxima da tela de boas-vindas, com as duas colunas.
pub const WELCOME_WIDTH: f32 = 840.;

/// A coluna das configurações: rótulo e controle ficam dentro dela, junto ao menu.
pub const SETTINGS_COLUMN: f32 = 720.;

#[allow(dead_code)]
pub const SPACE_1: f32 = 4.;
#[allow(dead_code)]
pub const SPACE_2: f32 = 8.;
#[allow(dead_code)]
pub const SPACE_3: f32 = 12.;
#[allow(dead_code)]
pub const SPACE_4: f32 = 16.;
#[allow(dead_code)]
pub const SPACE_6: f32 = 24.;
#[allow(dead_code)]
pub const SPACE_8: f32 = 32.;
#[allow(dead_code)]
pub const SPACE_12: f32 = 48.;

#[allow(dead_code)]
pub const RADIUS_SM: f32 = 4.;
#[allow(dead_code)]
pub const RADIUS_MD: f32 = 6.;
#[allow(dead_code)]
pub const RADIUS_LG: f32 = 8.;
pub const RADIUS_XL: f32 = 12.;

/// Menor texto da interface: 12 px no rem padrão, acompanha o zoom.
pub trait TextCaption: gpui_kit::Styled + Sized {
    fn text_caption(self) -> Self {
        self.text_size(gpui_kit::rems(0.8))
    }
}

impl<T: gpui_kit::Styled> TextCaption for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{div, rems};

    #[test]
    fn caption_is_12px_at_default_rem() {
        assert_eq!(rems(0.8).to_pixels(gpui_kit::px(15.)), gpui_kit::px(12.));
        let _ = div().text_caption();
    }
}

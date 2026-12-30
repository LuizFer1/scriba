//! A janela, o editor e as configurações do Scriba. Não conhece nenhuma
//! feature: quem monta o aplicativo entrega a lista de plugins a [`app::init`].

pub mod app;
pub mod commands;
pub mod editor;
pub mod guests;
pub mod i18n;
pub mod keycaps;
pub mod plugins;
pub mod property_field;
pub mod settings;
pub mod settings_page;
pub mod single_instance;
pub mod svg;
#[cfg(feature = "test-support")]
pub mod testing;
pub mod theme;
pub mod ui;
pub mod update;
pub mod watch;
pub mod workspace;

/// O que as vistas das features usam do shell.
pub mod views {
    pub mod header;
    pub mod host;
    pub mod indicators;
    pub mod runtime;
    pub(crate) mod system;
    pub mod tray;
    pub mod vault_scan;

    pub use system::park_offscreen;
    pub use tray::tray_model;
}

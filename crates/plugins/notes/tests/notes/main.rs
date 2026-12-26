//! Os painéis de notas numa tela de mentira, cada um só com o seu plugin.

use std::path::{Path, PathBuf};

use gpui_kit::{App, Modifiers, TestAppContext, VisualTestContext};
use scriba_shell::app;
use scriba_shell::settings::Settings;
use scriba_shell::testing::{self, *};
use tempfile::TempDir;

mod mentions;
mod outgoing;

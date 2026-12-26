//! As escolhas salvas, no formato que o core da exportação entende.

use scriba_features::export::{ExportOptions, PageSetup, Paper};

use scriba_shell::settings::{ExportSettings, PaperChoice};

fn page_setup(settings: &ExportSettings) -> PageSetup {
    PageSetup {
        paper: match settings.paper {
            PaperChoice::A4 => Paper::A4,
            PaperChoice::Letter => Paper::Letter,
        },
        margin_mm: settings.margin_mm,
        page_numbers: settings.page_numbers,
    }
}

/// As opções do core para a nota `title`; o tema (`tokens`) vem de quem exporta.
pub(super) fn options(settings: &ExportSettings, title: &str) -> ExportOptions {
    ExportOptions {
        title: settings.title.then(|| title.to_owned()),
        include_frontmatter: settings.include_frontmatter,
        page: page_setup(settings),
        ..ExportOptions::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_take_the_title_and_the_page_setup_from_the_settings() {
        let settings = ExportSettings {
            margin_mm: 5,
            ..ExportSettings::default()
        };
        let options = options(&settings, "Nota");
        assert_eq!(options.title.as_deref(), Some("Nota"));
        assert_eq!(options.page.margin_mm, 5);
    }
}

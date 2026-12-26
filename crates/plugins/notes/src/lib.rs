//! Os painéis laterais de conhecimento, o bloco `query`, as diárias e a
//! exportação. Cada painel se registra por conta própria, pela mesma porta que
//! qualquer outra vista ([`scriba_shell::workspace::panels`]), e é um plugin
//! separado, como as diárias e a exportação.

pub mod backlinks;
pub mod daily;
pub mod export;
pub mod outgoing;
mod outline;
pub mod query_blocks;
mod search;
mod tags;

use gpui_kit::assets::IconName;
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{About, Brings, Group, Plugin, Profile, Registrar};

/// Os sete plugins dividem um crate e os textos dele.
const LOCALES: Locales = Locales {
    pt_br: include_str!("../locales/pt-BR.json"),
    en: include_str!("../locales/en.json"),
};

pub const SEARCH: Plugin = Plugin {
    id: "search",
    profile: Profile::Notes,
    locales: LOCALES,
    register: register_search,
    about: Some(About {
        icon: IconName::Search,
        group: Group::Notes,
        order: 0,
        brings: &[
            Brings {
                icon: IconName::PanelLeft,
                key: "plugin.search.panel",
                command: Some("view.search"),
            },
            Brings {
                icon: IconName::Code,
                key: "plugin.search.blocks",
                command: None,
            },
        ],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};
pub const TAGS: Plugin = Plugin {
    id: "tags",
    profile: Profile::Notes,
    locales: LOCALES,
    register: tags::register,
    about: Some(About {
        icon: IconName::Tag,
        group: Group::Notes,
        order: 1,
        brings: &[Brings {
            icon: IconName::PanelLeft,
            key: "plugin.tags.panel",
            command: Some("view.tags"),
        }],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};
pub const OUTLINE: Plugin = Plugin {
    id: "outline",
    profile: Profile::Notes,
    locales: LOCALES,
    register: outline::register,
    about: Some(About {
        icon: IconName::ListTree,
        group: Group::Notes,
        order: 3,
        brings: &[Brings {
            icon: IconName::PanelRight,
            key: "plugin.outline.panel",
            command: Some("view.outline"),
        }],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};
pub const BACKLINKS: Plugin = Plugin {
    id: "backlinks",
    profile: Profile::Notes,
    locales: LOCALES,
    register: backlinks::register,
    about: Some(About {
        icon: IconName::Link,
        group: Group::Notes,
        order: 2,
        brings: &[
            Brings {
                icon: IconName::PanelRight,
                key: "plugin.backlinks.panel",
                command: Some("view.backlinks"),
            },
            Brings {
                icon: IconName::Hash,
                key: "plugin.backlinks.status",
                command: None,
            },
        ],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};
pub const OUTGOING: Plugin = Plugin {
    id: "outgoing",
    profile: Profile::Notes,
    locales: LOCALES,
    register: outgoing::register,
    about: Some(About {
        icon: IconName::ExternalLink,
        group: Group::Notes,
        order: 4,
        brings: &[Brings {
            icon: IconName::PanelRight,
            key: "plugin.outgoing.panel",
            command: Some("view.outgoing"),
        }],
        with: &[],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

fn register_search(cx: &mut Registrar) {
    search::register(cx);
    query_blocks::register(cx);
}

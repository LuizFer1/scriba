# Scriba 0.2.3 — O contrato e os primeiros plugins: plano de implementação

> **Para quem executa:** use o workflow `scriba-versao`, `superpowers:subagent-driven-development` ou `superpowers:executing-plans`, uma tarefa por vez. Os passos usam caixas (`- [ ]`).

**Objetivo:** Busca, Tags, Backlinks, Estrutura, Links de saída e Bases viram plugins que ligam e desligam com a janela aberta. A janela, o editor e as configurações passam para o crate `scriba-shell`, que não conhece nenhum deles.

**Arquitetura:** cada contribuição (vista, comando, bloco, tipo de arquivo, item da barra) é registrada uma vez, ao iniciar, com o id do plugin que a trouxe. Quem lê os registros pula os donos desligados. Ligar e desligar só muda uma preferência e refaz o que a janela já tinha montado.

**Tecnologia:** Rust 1.100.1, edição 2024, GPUI Kit 0.13.0. Nenhuma dependência externa nova.

**De onde vem:** [plano de plugins](plano-plugins.md), §4 e §6 (0.2.3). Valem as regras R1 a R6 e os portões G1 a G9 e V1 a V7 do [plano 0.2](plano-v0.2.md), §5, e os portões GP1 a GP6 do plano de plugins, §5.

> **O que foi conferido.** Compilei e rodei uma sonda com o `Registrar` (Tarefa 1a) e com `keep_absent` (Tarefa 4). **O resto do código deste plano é assinatura e lista de lugares a mexer, e não foi compilado.** Se o compilador discordar de uma assinatura, vale o compilador, e a mudança é anotada no commit.

---

## 1. Regras desta versão

1. **Com tudo ligado, nada muda:** textos, atalhos, ordem dos comandos na paleta, ordem do trilho, das abas da direita e da barra de status, arquivos gravados.
2. **Testes existentes** só mudam importações, a preparação e o jeito de chegar a um objeto. Uma asserção que precise mudar é sinal de erro: pare e relate.
3. **Mudança de comportamento e mudança de lugar não andam no mesmo commit.** As Tarefas 6a a 10 não mudam comportamento.
4. **Os ids continuam `&'static str`.** O plano geral previa `SharedString` agora. Os ids da comunidade podem ser guardados uma vez e viver até o fim do processo, então a troca não paga o custo e sai.
5. **Nada do contrato antes do primeiro uso (R1).** `needs`, `uses`, `profile` e `deactivate` entram na 0.2.4 e na 0.2.5. Título, resumo e ícone entram com a página (Tarefa 12). Serviços, bandeja, leitores de notas, avisos e páginas de configurações ganham dono na 0.2.4, com o primeiro plugin que os usa.
6. **O que ainda não é plugin** (tarefas, tempo, calendário, grafo, timers, diárias, exportar, agentes) se registra pela mesma porta com o dono `BASE`, que está sempre ligado.
7. **Builds:** `nice -n 10 env CARGO_BUILD_JOBS=2 cargo …`, um cargo por vez. Depois de uma queda, procurar bytes NUL nos fontes.

**Comandos usados nas tarefas**

| Nome | Comando |
|---|---|
| `T-core` | `cargo test -p scriba-core` (inclui o teste de fronteiras) |
| `C-app` | `cargo check -p scriba-app --all-targets` |
| `T-app X` | `cargo test -p scriba-app --test X` |
| `T-shell` | `cargo test -p scriba-shell` (a partir da Tarefa 7b) |

Toda tarefa termina com `cargo fmt`, os comandos listados nela e um commit.

## 2. Ids

| Id | O que o plugin registra |
|---|---|
| `search` | vista `search`, comando `view.search`, bloco `query` |
| `tags` | vista `tags`, comando `view.tags` |
| `outline` | vista `outline`, comando `view.outline` |
| `backlinks` | vista `backlinks`, comando `view.backlinks`, item `backlinks` da barra de status |
| `outgoing` | vista `outgoing`, comando `view.outgoing` |
| `bases` | tipo de arquivo `base`, bloco `base`, comandos `base.new`, `base.toggle_source`, `base.focus_table` |

O comando `query.focus_results` fica na base: serve a qualquer bloco com resultados, também ao `tasks`.

## 3. Mapa das tarefas

| # | Tarefa | Tipo |
|---|---|---|
| 1a | Contrato e donos das vistas | comportamento |
| 1b | Donos dos comandos e a nova ordem de partida | comportamento |
| 2 | Donos de blocos e tipos de arquivo | comportamento |
| 3 | A base para de citar os painéis pelo nome | refatoração |
| 4 | As barras guardam o lugar do que está desligado | comportamento |
| 5a | Ligar e desligar com a janela aberta: vistas, comandos e barras | comportamento |
| 5b | Ligar e desligar com a janela aberta: blocos e arquivos | comportamento |
| 6a | Painéis de notas e agentes saem da pasta da base | só move |
| 6b | A partida recebe a lista de plugins | refatoração |
| 6c | Tipos locais para os hóspedes | refatoração |
| 7a | Testes dos textos leem os arquivos pelo caminho | só move |
| 7b | Crate `scriba-shell` | só move |
| 8a | Apoio comum dos testes no `scriba-shell` | só move |
| 8b | Testes do shell sem nenhum plugin | só move |
| 9 | Crate `scriba-plugin-notes` | só move |
| 10 | Crate `scriba-plugin-bases` | só move |
| 11a | Tabelas de textos que aceitam outros crates | comportamento igual |
| 11b | Cada crate traz os seus textos | comportamento igual |
| 12a | Como um plugin se apresenta | contrato |
| 12b | Página Plugins | tela, do canvas |
| 13a | Arquivo de um plugin desligado | tela, do canvas |
| 13b | Atalho de um plugin desligado | tela, do canvas |
| 14 | Fechamento | feita à parte |

---

## Parte 1 — Donos e chave

### Tarefa 1a: contrato e donos das vistas

Com `"plugins": {"search": false}` no `settings.json`, o Scriba abre sem o painel de busca. Muda o comportamento só para quem tem essa chave.

**Arquivos**
- Criar: `crates/scriba-app/src/plugins.rs`, `crates/scriba-app/tests/shell/plugins.rs`
- Mudar: `src/lib.rs`, `src/settings/{mod,tests}.rs`, `src/workspace/{panels,rail,sidebars,tabs,render,mod}.rs`, `src/settings_page.rs`, `src/views/mod.rs`, os `register` que registram vista, `tests/shell/{main,bars,commands}.rs`

- [ ] **Passo 1: a preferência.** Em `Settings`, junto de `keybindings`:

```rust
    /// Só o que o usuário escolheu: plugin e se está ligado. Ausente é ligado.
    #[serde(deserialize_with = "lenient_map")]
    pub plugins: BTreeMap<String, bool>,
```

- [ ] **Passo 2: o contrato**, em `src/plugins.rs`:

```rust
//! O contrato de plugin. Cada contribuição é registrada uma vez, ao iniciar,
//! com o id de quem a trouxe; quem lê os registros pula os desligados.

use std::ops::{Deref, DerefMut};

use gpui_kit::App;

use crate::app;

/// O dono do que não é plugin: está sempre ligado.
pub const BASE: &str = "base";

#[derive(Clone, Copy)]
pub struct Plugin {
    pub id: &'static str,
    pub register: fn(&mut Registrar),
}

/// Por onde um plugin entrega o que acrescenta. No resto, é o próprio `App`.
pub struct Registrar<'a> {
    owner: &'static str,
    cx: &'a mut App,
}

impl<'a> Registrar<'a> {
    pub fn new(owner: &'static str, cx: &'a mut App) -> Self {
        Self { owner, cx }
    }

    pub fn owner(&self) -> &'static str {
        self.owner
    }
}

impl Deref for Registrar<'_> {
    type Target = App;

    fn deref(&self) -> &App {
        self.cx
    }
}

impl DerefMut for Registrar<'_> {
    fn deref_mut(&mut self) -> &mut App {
        self.cx
    }
}

/// Se o que `owner` registrou vale agora.
pub fn is_on(cx: &App, owner: &str) -> bool {
    owner == BASE || app::settings(cx).plugins.get(owner).copied().unwrap_or(true)
}
```

- [ ] **Passo 3: vistas.** `ViewRegistry` guarda `Vec<(&'static str, ViewSpec)>` e deixa de ser `pub`. A leitura passa a ser só por funções de `panels.rs`:

```rust
/// Registra uma vista para todas as janelas; um id repetido é recusado.
pub fn register_view(cx: &mut Registrar, spec: ViewSpec) -> bool;
/// A vista `id`, se o plugin dela está ligado.
pub fn view(cx: &App, id: &str) -> Option<ViewSpec>;
/// As vistas ligadas de um lugar, na ordem de registro.
pub fn views(cx: &App, placement: Placement) -> Vec<ViewSpec>;
```

  Leitores a trocar: `rail.rs:25` (o `views` de lá some), `sidebars.rs:43,83,106`, `tabs.rs:74,85`, `render.rs:31` e, nos testes, `bars.rs:16-19,91` e `commands.rs:14`. O exemplo no comentário do topo de `panels.rs` acompanha.

- [ ] **Passo 4: a lista de plugins**, em `views/mod.rs`:

```rust
/// Na ordem em que se registram, que é a das vistas.
const PLUGINS: [Plugin; 7] = [
    Plugin { id: "search", register: register_search },
    Plugin { id: "tags", register: tags::register },
    Plugin { id: "outline", register: outline::register },
    Plugin { id: "backlinks", register: backlinks::register },
    Plugin { id: "outgoing", register: outgoing::register },
    Plugin { id: BASE, register: waiting },
    Plugin { id: "bases", register: base::register },
];
```

  - `register_search` chama `search::register` e `query_blocks::register`.
  - `waiting` traz tudo o que ainda não é plugin: as chamadas `register` de `task_panel` até `task_request` e `daily`, na ordem de hoje.
  - As funções que registram vista recebem `&mut Registrar`. As outras (`register_service`, `register_reader`, `register_tray_entry`…) continuam com `&mut App`: o `Registrar` vira `App` sozinho.
  - `views::register` fica: `runtime::init`, o laço sobre `PLUGINS`, `palette::bind_keys`, `tray::register`, o `cx.defer(register_commands)` de hoje (que sai na 1b) e `runtime::register`.
- [ ] **Passo 5: testes.** Primeiro os que falham, em `tests/shell/plugins.rs`:
  - `a_view_of_a_plugin_that_is_off_at_start_is_not_there`: com `search` desligado, `rail-search` não aparece e as outras vistas ficam na mesma ordem.
  - `an_unknown_plugin_in_the_settings_changes_nothing`: `{"nada": false}` abre igual.
  - Em `settings/tests.rs`: um valor de tipo errado em `plugins` não descarta o arquivo.

**Rodar:** `cargo test -p scriba-app --lib settings`, `T-app shell`, `T-app views`, `T-core`.
**Commit:** `Views know which plugin brought them`

### Tarefa 1b: donos dos comandos e a nova ordem de partida

Com um plugin desligado ao abrir, os comandos dele não existem e o atalho fica livre.

**Arquivos**
- Mudar: `src/commands/mod.rs`, `src/commands/shell/{mod,list}.rs`, `src/app.rs`, `src/views/mod.rs`, os `register_commands` de todas as features, `tests/shell/plugins.rs`

- [ ] **Passo 1: comandos.** `CommandRegistry` guarda o dono de cada comando e o conjunto dos desligados:

```rust
pub struct CommandRegistry<H> {
    /// Cada comando com o seu dono, na ordem da paleta.
    commands: Vec<(&'static str, Command<H>)>,
    /// Donos desligados: os comandos deles não existem para quem lê.
    off: BTreeSet<&'static str>,
}

pub fn register(&mut self, owner: &'static str, command: Command<H>) -> bool;
pub fn register_after(&mut self, owner: &'static str, anchor: &str, command: Command<H>) -> bool;
/// Reavalia quem está ligado.
pub fn refresh(&mut self, is_on: impl Fn(&str) -> bool);
```

  - `get` e `iter` pulam os desligados. A recusa de id repetido e a âncora enxergam todos.
  - Em `keymap`, a personalização de um comando desligado não vai para `rejected`, não gera atalho e não toma a tecla de ninguém. Ela continua no `settings.json`.
  - Em `commands/shell/mod.rs`, para as features: `register_command(cx: &mut Registrar, command: Command<Handler>) -> bool` e `register_command_after(cx: &mut Registrar, anchor: &str, command: Command<Handler>) -> bool`.

- [ ] **Passo 2: ordem de partida.** `commands::shell::init` se divide: `init(cx)` só cria o registro com os comandos da base; `start(cx)` chama `refresh`, monta os atalhos, cria o `MarkdownEditor` que já existe hoje, liga as teclas e avisa os recusados. `rebind` também chama `refresh`. Em `app::init`:

```rust
    workspace::register_views(&mut Registrar::new(BASE, cx));
    commands::shell::init(cx);
    crate::views::register(cx);
    settings_page::register(&mut Registrar::new(BASE, cx));
    settings_page::agents::register(cx);
    commands::shell::start(cx);
```

  O `cx.defer(register_commands)` e o `has_global::<Commands>` de `views/mod.rs` somem.

- [ ] **Passo 3: quem registra.**
  - Nos seis plugins, `register_commands` entra no próprio `register`. `waiting` chama os outros depois dos `register`, na ordem de hoje: `daily`, `export`, `task_panel`, `tracking`, `calendar`, `graph`, `report_view`, `timers_panel`, `alarm_notice`.
  - Âncoras: Estrutura passa de `view.outgoing` para `view.tags`. Como ela se registra antes de Backlinks, que também entra depois de `view.tags`, o resultado é o de hoje: `search, tags, backlinks, outgoing, outline`.
- [ ] **Passo 4: testes.** Primeiro os que falham, em `tests/shell/plugins.rs`:
  - `a_plugin_that_is_off_at_start_brings_nothing`: com `search` desligado, `rail-search` não aparece, `view.search` não está no registro, e a ordem dos outros comandos é a `ORDER` sem ele.
  - `the_shortcut_of_a_plugin_that_is_off_is_free_and_remembered`: com `keybindings = {"view.search": "ctrl-w"}` e `search` desligado, `tab.close` volta a ter `ctrl-w`, `keymap.rejected` está vazio e a personalização continua nas configurações.
  - Em `commands/mod.rs`, um teste de `refresh` com um dono desligado e religado: `iter` volta à mesma ordem.
  - `commands_keep_their_order` passa sem mudar a lista `ORDER`.

**Rodar:** `cargo test -p scriba-app --lib commands`, `T-app shell`, `T-app views`, `T-app hooks`, `T-core`.
**Commit:** `Commands know which plugin brought them`

### Tarefa 2: donos de blocos e tipos de arquivo

Com `bases` desligado, um `.base` continua na árvore e nos links, e abre como texto. Os blocos `base` e `query` de um plugin desligado aparecem como código, também ao exportar.

**Arquivos**
- Mudar: `src/workspace/{blocks,file_kinds,tabs,mod}.rs`, `src/views/{query_blocks,task_blocks}.rs`, `src/views/base/{blocks,kind}.rs`, `tests/shell/{plugins,file_kinds}.rs`

- [ ] **Passo 1: blocos.** `BlockRegistry(Vec<(&'static str, Build)>)`; `register_blocks(cx: &mut Registrar, build: Build)`; `hosts` só monta os ligados. Os exportadores saem de `self.blocks`, então um bloco desligado já vira código no HTML e no PDF (`export/html.rs::code_block`).
- [ ] **Passo 2: tipos de arquivo.** O global passa a ser um `Vec<(&'static str, FileKind)>` e `file_kinds(cx)` monta o `FileKinds` de agora, com cada tipo e se ele está ligado:

```rust
/// Os tipos registrados e se o plugin de cada um está ligado; barato de clonar
/// e de levar para um resolvedor.
#[derive(Clone, Default)]
pub struct FileKinds(Rc<[(FileKind, bool)]>);

/// O tipo registrado de `path`, mesmo com o plugin dele desligado.
pub fn of(&self, path: &VaultPath) -> Option<FileKind>;
/// O tipo que abre `path` numa vista própria agora.
pub fn opener(&self, path: &VaultPath) -> Option<FileKind>;
/// O ícone: o do tipo, o de nota, ou o de arquivo comum se o plugin está desligado.
pub fn icon(&self, path: &VaultPath) -> IconName;
/// Todas as extensões registradas: um arquivo não some da árvore porque o plugin foi desligado.
pub fn extensions(&self) -> Vec<&'static str>;
```

  - `push_note` (`tabs.rs:219-237`) decide o modo por `of` e cria a vista própria por `opener`.
  - `set_mode`, `linking.rs:237`, `opening.rs:43` e `embed_source` ficam com `of`. O embed de um `.base` continua a virar um bloco `base`, que sem o plugin aparece como código.
  - `icon` com o plugin desligado devolve `IconName::File`.
- [ ] **Passo 3: testes** em `tests/shell/plugins.rs`:
  - `a_base_file_opens_as_text_without_its_plugin`: está na árvore, abre em Fonte, `active_custom::<BaseView>()` é `None`, o ícone é `IconName::File`, e o arquivo fica igual byte a byte depois de fechar.
  - `blocks_of_a_plugin_that_is_off_are_code`: `block_host::<QueryBlocks>()` é `None` com `search` desligado, e o HTML exportado traz o texto da consulta num `<pre>`.
  - `file_kinds.rs` só muda a preparação: `register_file_kind(&mut Registrar::new(BASE, cx), XYZ)`.

**Rodar:** `T-app shell`, `T-app views`, `T-core`.
**Commit:** `Blocks and file kinds follow their plugin`

### Tarefa 3: a base para de citar os painéis pelo nome

**Arquivos**
- Criar: `src/workspace/status_items.rs`, `src/workspace/views/backlinks/status.rs`
- Mudar: `src/workspace/{status_bar,rail,sidebars,title_bar,mod}.rs`, `src/workspace/views/backlinks.rs`, `src/settings_page/bars.rs`

- [ ] **Passo 1: item da nota na barra de status**, em `status_items.rs`:

```rust
/// Um item da barra de status sobre a nota em foco. Entra à direita, depois dos da base.
#[derive(Clone, Copy)]
pub struct NoteStatus {
    /// O nome dele em `status_bar`, nas configurações.
    pub id: &'static str,
    pub title_key: &'static str,
    pub render: fn(&VaultPath, &PanelContext, &mut App) -> Option<AnyElement>,
}

pub fn register_note_status(cx: &mut Registrar, item: NoteStatus);
/// Os registrados por plugins ligados.
pub(super) fn note_status(cx: &App) -> Vec<NoteStatus>;
/// Todos os itens da barra: id e chave do nome.
pub(crate) fn status_items(cx: &App) -> Vec<(&'static str, &'static str)>;
```

  `STATUS_ITEMS` fica só com os seis da base e deixa de ser exportado. Quem o lia passa a usar `status_items(cx)`: `status_bar.rs` (duas vezes) e `settings_page/bars.rs` (duas vezes).
- [ ] **Passo 2:** a contagem de backlinks (hoje em `render_status`, com `backlinks_key`) vai para `views/backlinks/status.rs`, registrada por `backlinks::register`. O seletor `status-backlinks-N`, o ícone, o clique e os textos não mudam.
- [ ] **Passo 3: trilho.** Em `rail.rs`, o caso `spec.id == "search"` vira geral: se existe o comando `view.<id>`, o botão o roda; senão, `open_view`.
- [ ] **Passo 4: painel direito vazio.** `shows_right` passa a exigir ao menos uma vista à direita. Sem nenhuma, o botão da barra de título não aparece e `toggle_right_sidebar` não faz nada.
- [ ] **Passo 5: teste** `the_right_panel_shows_what_is_left`, em `tests/shell/plugins.rs`: com `outline`, `backlinks` e `outgoing` desligados, o painel direito abre em Timers, que ainda não desliga. O caso sem nenhuma vista à direita é testado na Tarefa 8b, com zero plugins.

**Rodar:** `T-app shell`, `T-core`.
**Commit:** `Status bar and rail stop naming the panels`

### Tarefa 4: as barras guardam o lugar do que está desligado

Hoje `Bar::change` regrava a lista só com o que está à vista. Com um plugin desligado, mover ou esconder qualquer item apagaria o lugar dele.

**Arquivos**
- Mudar: `src/settings/bars.rs`, `src/workspace/{bar_menu,rail,status_bar,status_items}.rs`, `src/settings_page/bars.rs`, `tests/shell/plugins.rs`

- [ ] **Passo 1:** a barra passa a conhecer os seus itens, e some o parâmetro `available` de `shown`, `change` e `bar_menu`:

```rust
/// Um item que pode aparecer na barra.
#[derive(Clone, Copy)]
pub struct BarItem {
    pub id: &'static str,
    pub title_key: &'static str,
    /// O plugin dele está ligado.
    pub on: bool,
}

impl Bar {
    /// Todos os registrados, também os de plugins desligados.
    fn registered(self, cx: &App) -> Vec<BarItem>;
    /// Os de plugins ligados: os que os menus e a página listam.
    pub fn items(self, cx: &App) -> Vec<BarItem>;
    pub fn shown(self, cx: &App) -> Vec<&'static str>;
    pub fn change(self, cx: &mut App, id: &str, edit: fn(&[&str], &str) -> Vec<String>);
}
```

  `registered` vem de `workspace::rail_items(cx)` e `workspace::status_items(cx)`, que passam a devolver `Vec<BarItem>`. Para isso, `panels.rs` ganha uma leitura que inclui os desligados.
- [ ] **Passo 2:** em `change`, a lista de partida é a gravada ou, sem ela, a que o **método** `Bar::arrange(None, registrados)` dá. A função livre `arrange` não serve: ela traz `reading_time`, desligado por padrão, que `keep_absent` guardaria como item ausente e que passaria a aparecer na barra. O resultado é `keep_absent(&saved, &shown, edit(&shown, id))`:

```rust
/// `edited` no lugar do que estava à vista em `saved`; o resto (o item de um
/// plugin desligado) fica onde estava.
fn keep_absent(saved: &[String], shown: &[&str], edited: Vec<String>) -> Vec<String> {
    let gone = |id: &String| shown.contains(&id.as_str()) && !edited.contains(id);
    let kept: Vec<&String> = saved.iter().filter(|id| !gone(id)).collect();
    let mut next = edited.iter().cloned();
    let mut list = Vec::new();
    for id in kept {
        if shown.contains(&id.as_str()) {
            list.extend(next.next());
        } else {
            list.push(id.clone());
        }
    }
    list.extend(next);
    list
}
```

- [ ] **Passo 3: testes.** Em `bars.rs`, com `saved = [a, X, b, c]` e `X` fora de vista: trocar `a` e `b` dá `[b, X, a, c]`; tirar `a` dá `[X, b, c]`; tirar `c` dá `[a, X, b]`; acrescentar `d` dá `[a, X, b, c, d]`. Em `plugins.rs`, `hiding_an_icon_keeps_the_place_of_a_plugin_that_is_off`: com `search` desligado e sem lista gravada, esconder `tasks` pelo menu grava uma lista que ainda traz `search` logo depois de `files`. E `hiding_a_status_item_does_not_bring_reading_time`: sem lista gravada, esconder `words` não faz `status-reading` aparecer.

**Rodar:** `cargo test -p scriba-app --lib bars`, `T-app shell`.
**Commit:** `Bars keep the place of plugins that are off`

### Tarefa 5a: ligar e desligar com a janela aberta: vistas, comandos e barras

**Arquivos**
- Criar: `src/workspace/plugins.rs`
- Mudar: `src/plugins.rs`, `src/workspace/{mod,session,sidebars}.rs`, `tests/shell/plugins.rs`

- [ ] **Passo 1: a chave**, em `src/plugins.rs`:

```rust
/// Liga ou desliga um plugin. As janelas se refazem quando veem a preferência mudar.
pub fn set_on(cx: &mut App, id: &str, on: bool) {
    app::update_settings(cx, |settings| {
        settings.plugins.insert(id.to_owned(), on);
    });
    shell::rebind(cx);
}
```

- [ ] **Passo 2: a janela percebe.** `Workspace` guarda `plugins: BTreeMap<String, bool>`, a cópia da preferência que ele já aplicou. `settings_changed` compara com a atual e, se mudou, guarda a nova e chama `plugins_changed`.
- [ ] **Passo 3: `plugins_changed`**, em `workspace/plugins.rs`, uma função por parte. Nesta tarefa, as vistas: fecha as abas `Content::View(id)` cuja vista saiu (`drop_tabs`); tira de `views` e `view_focus` as que saíram, o que solta as entidades e as assinaturas delas; `left_view` que saiu vira `"files"`; `right_view` que saiu vira a primeira vista da direita, ou `None`. No fim, `after_tab_change`. O foco só muda se estava numa vista que saiu.
- [ ] **Passo 4: testes**, em `tests/shell/plugins.rs`:
  - `turning_the_open_right_panel_off_shows_the_next_one`.
  - `turning_search_off_and_on_frees_and_returns_its_panel`: com o painel de busca aberto, a barra vai para os arquivos, `rail-search` e o atalho somem, e religar os traz de volta na mesma ordem.
  - `the_note_keeps_the_focus_when_another_view_leaves`.
  - Se o arquivo de testes passar de 600 linhas, dividi-lo em módulos do mesmo binário (R3).

**Rodar:** `T-app shell`, `T-core`.
**Commit:** `Panels turn on and off with the window open`

### Tarefa 5b: ligar e desligar com a janela aberta: blocos e arquivos

**Arquivos**
- Mudar: `src/workspace/{plugins,mod,block_focus,tabs}.rs`, `src/editor/{config,resources}.rs`, `tests/shell/plugins.rs`

- [ ] **Passo 1: blocos.** `self.blocks = blocks::hosts(&contexto, cx)`. O `BlockContext` sai de uma função usada também em `new`. Para cada nota aberta, o editor esquece os desenhos (`MarkdownEditor::clear_code_renderers`, novo), cada hóspede se instala de novo e `refresh_code_views` redesenha. O `BlockFocus` esquece os itens guardados.
- [ ] **Passo 2: arquivos.** Nas abas de um tipo registrado, se `opener` e `custom` discordam, cria ou solta a vista própria. O `NoteView` e o `Document` da aba não são trocados: texto por salvar continua por salvar.
- [ ] **Passo 3: testes do GP3**, em `tests/shell/plugins.rs`. Um vault com `nota.md` (com um bloco `query` e um `base`), `outra.md` que cita `nota.md`, e `x.base`; `nota.md` e `x.base` abertas; os seis plugins numa tabela com as vistas, os comandos e os itens de cada um.
  - `each_plugin_leaves_and_comes_back`: para cada um, guarda comandos, atalhos, vistas e itens de status; desliga e confere que saíram só os dele, na mesma ordem; religa e confere que tudo é igual ao começo; todos os arquivos do vault ficam iguais byte a byte.
  - `turning_search_off_turns_its_blocks_into_code`: o bloco `query` vira código e o `base` continua tabela; religar redesenha o `query`.
  - `turning_bases_off_keeps_unsaved_text`: `x.base` com texto alterado e salvamento manual; desligar mostra o texto alterado, a aba continua por salvar; religar mostra a tabela.
  - `a_window_opened_with_a_plugin_off_can_turn_it_on`: abre com `bases` desligado e `x.base` aberta; ligar mostra a tabela.

**Rodar:** `T-app shell`, `T-app views`, `T-app editor`, `T-core`.
**Commit:** `Plugins turn on and off with the window open`

---

## Parte 2 — Crates

As Tarefas 6a a 6c preparam a mudança de crate sem sair do `scriba-app`.

### Tarefa 6a: painéis de notas e agentes saem da pasta da base

**Arquivos**
- Mover: `src/workspace/views/{search/,tags.rs,outline.rs,backlinks.rs,backlinks/,outgoing.rs}` e `src/views/query_blocks.rs` para `src/views/notes/`; `src/workspace/views/mod.rs` para `src/workspace/panel_parts.rs`; `src/settings_page/agents.rs` para `src/views/agents.rs`
- Mudar: `src/views/mod.rs`, `src/settings_page.rs`, `src/app.rs`, as importações, `crates/scriba-core/src/boundaries_tests.rs`

- [ ] **Passo 1: peças comuns.** O que hoje está em `workspace/views/mod.rs` (cabeçalho, campo, rótulo, estado vazio, linha, prévia, botões de comando) vira `workspace::panel_parts`, com tudo `pub`: os cinco painéis vão usar de outro crate.
- [ ] **Passo 2: agentes** se registram no fim de `waiting`.
- [ ] **Passo 3: fronteiras.** Dono novo dos caminhos movidos. A pasta `src/workspace/views` não existe mais, e só caminhos, importações e visibilidade mudam.

**Rodar:** `T-core`, `C-app`, `T-app shell`, `T-app views`.
**Commit:** `Note panels leave the base folder`

### Tarefa 6b: a partida recebe a lista de plugins

**Arquivos**
- Mudar: `src/{app,lib,main,cli}.rs`, `src/single_instance.rs`, `src/views/mod.rs`, `src/settings_page/keyboard.rs`, `crates/scriba-core/src/boundaries_tests.rs`, `examples/`, `tests/`

- [ ] **Passo 1: `app.rs` sem plugins.**
  - `init(cx, settings, dir, plugins: &[Plugin])` faz o laço sobre a lista, no lugar de `views::register`; `runtime::init`, `palette::bind_keys`, `tray::register` e `runtime::register` são chamados por ele.
  - `run(launch, plugins: &'static [Plugin]) -> Result<(), TooLarge>`, com `pub struct TooLarge;` em `single_instance.rs`. O `main.rs` o converte em `CliError::TooLarge`. Assim `app.rs` deixa de usar `cli`.
  - Em `lib.rs`, `pub fn init(cx: &mut App, settings: Settings, dir: Option<PathBuf>)` chama `app::init` com `views::PLUGINS`. Testes e exemplos trocam `app::init(` por `scriba_app::init(`; o teste em `settings_page/keyboard.rs` usa `app::init` com `&[]`.
- [ ] **Passo 2: fronteiras.** `app.rs` passa a ser `base`, e a exceção para ele em `violations` é apagada.

**Rodar:** `T-core`, `C-app`, `cargo test -p scriba-app --lib`, `T-app shell`, `T-app update`, `T-app hooks`.
**Commit:** `App start receives the plugin list`

### Tarefa 6c: tipos locais para os hóspedes

**Arquivos**
- Mudar: `src/views/base/{blocks,kind}.rs`, `src/views/notes/query_blocks.rs`, `src/views/task_blocks.rs`, `crates/scriba-core/src/boundaries_tests.rs`

- [ ] **Passo 1: tipos locais para os `impl`.** Fora do crate de um trait não se escreve `impl BlockHost for Entity<X>`: `Entity` também é de fora. Cada um ganha um tipo próprio, `struct Host(Entity<QueryBlocks>);`, e o `impl` passa para ele. São quatro: `views/base/blocks.rs`, `views/base/kind.rs`, `views/notes/query_blocks.rs` e `views/task_blocks.rs`.
  `entity()` e `view()` continuam a devolver a entidade de dentro, para `block_host::<T>()` e `active_custom::<T>()` acharem o tipo.
- [ ] **Passo 2: fronteiras.** Regra nova ao lado da de `impl Workspace {`: nenhum arquivo de feature tem ` for Entity<`. Ela falha antes do passo 1 e passa depois.

**Rodar:** `T-core`, `T-app shell`, `T-app views`.
**Commit:** `Block and file hosts are local types`

### Tarefa 7a: testes dos textos leem os arquivos pelo caminho

**Arquivos**
- Criar: `crates/scriba-app/tests/locales.rs`
- Mudar: `src/i18n/mod.rs`

- [ ] **Passo 1:** os três testes de `i18n/mod.rs` que leem as tabelas e os fontes (`both_languages_have_the_same_keys`, `no_text_is_empty_and_placeholders_match`, `every_key_used_in_the_sources_exists`) vão para `tests/locales.rs`, que lê os JSON e os fontes pelo caminho. A lista de crates é uma constante; por ora, só o `scriba-app`.
- [ ] **Passo 2:** pôr de propósito uma chave inexistente num fonte, ver o teste falhar e desfazer.

**Rodar:** `T-app locales`, `cargo test -p scriba-app --lib i18n`.
**Commit:** `Locale tests read the files by path`

### Tarefa 7b: crate `scriba-shell`

**Arquivos**
- Criar: `crates/scriba-shell/{Cargo.toml,src/lib.rs}`
- Mover para `crates/scriba-shell/`: `locales/` e, de `src/`, `app.rs`, `commands/`, `editor/`, `i18n/`, `keycaps.rs`, `plugins.rs`, `property_field.rs`, `settings/`, `settings_page/`, `settings_page.rs`, `single_instance.rs`, `theme/`, `ui/`, `update.rs`, `workspace/`, `views/{header,host,indicators,runtime,system,tray,vault_scan}.rs`
- Mudar: `Cargo.toml`, `crates/scriba-app/{Cargo.toml,src/lib.rs,src/views/mod.rs}`, `crates/scriba-core/src/boundaries_tests.rs`, `.claude/workflows/scriba-versao.js`

- [ ] **Passo 1:** `git mv` de tudo, sem editar conteúdo além do necessário para compilar. Os caminhos de `include_str!` e `include_bytes!` continuam valendo, porque a profundidade é a mesma.
- [ ] **Passo 2: dependências.** `scriba-shell` depende de `scriba-core` e do que os arquivos movidos usam. O `scriba-app` fica só com o que ainda usa. Nenhum crate externo novo no `Cargo.lock`, que entra no commit: os pacotes compilam com `--locked`. O crate novo usa `version.workspace = true`, porque `update.rs` lê `CARGO_PKG_VERSION`, e leva os recursos do `windows-sys` que os arquivos movidos usam. Vale também para os crates das Tarefas 9 e 10.
- [ ] **Passo 3: caminhos.** `scriba-app/src/lib.rs` reexporta os módulos (`pub use scriba_shell::{app, commands, editor, i18n, keycaps, plugins, property_field, settings, settings_page, single_instance, theme, ui, update, workspace};`) e `views/mod.rs` reexporta `header, host, indicators, runtime, tray, vault_scan`, `park_offscreen` e `tray_model`. As features que esperam não mudam uma linha.
- [ ] **Passo 4: visibilidade.** Um `pub(crate)` ou `pub(super)` só vira `pub` onde o compilador reclamar. Nada de trocar em massa.
- [ ] **Passo 5: fronteiras.** `violations` roda sobre `scriba-app/src`; os donos `base` que saíram somem da tabela. Teste novo `the_shell_depends_on_no_feature` (GP1): lê `crates/scriba-shell/Cargo.toml` e recusa `scriba-features`, `scriba-mcp`, `scriba-app` e qualquer `scriba-plugin-`.
- [ ] **Passo 6:** `tests/locales.rs` ganha o `scriba-shell` na lista de crates.
- [ ] **Passo 7:** no workflow, a R4 passa a dizer "interface em scriba-shell, no crate do plugin ou em scriba-app".

**Rodar:** `T-core`, `T-shell`, `cargo test -p scriba-app`. Conferir com `git diff -M --stat HEAD~1` que quase tudo é renomeação.
**Commit:** `Window, editor and settings become scriba-shell`

### Tarefa 8a: apoio comum dos testes no `scriba-shell`

**Arquivos**
- Criar: `crates/scriba-shell/src/testing.rs`
- Mudar: `crates/scriba-shell/{Cargo.toml,src/lib.rs}`, `crates/scriba-app/{Cargo.toml,tests/shell/main.rs}`

- [ ] **Passo 1: apoio.** O recurso `test-support` do `scriba-shell` liga `gpui-kit/test-support` e o módulo `testing`, com as funções gerais de hoje em `tests/shell/main.rs` (`settle`, `keys`, `type_text`, `vault`, `open_note`, `tabs`, `active`, `content`, `on_shell`…). `open` e `launch_with` recebem quem inicia o aplicativo: `init: fn(&mut App, Settings, Option<PathBuf>)`. O `scriba-app` passa `scriba_app::init`.
- [ ] **Passo 2:** o próprio `scriba-shell` se lista em `[dev-dependencies]` com o recurso ligado, para os testes de integração o verem. Não use `required-features`: o `cargo test --workspace` pularia os testes calado.
- [ ] **Passo 3:** `cargo tree -p scriba-app -e normal,features` não mostra `test-support` no build normal.

**Rodar:** `T-app shell`, `cargo check -p scriba-shell --all-targets`.
**Commit:** `Shell offers the shared test helpers`

### Tarefa 8b: testes do shell sem nenhum plugin

**Arquivos**
- Criar: `crates/scriba-shell/tests/shell/{main,zero_plugins}.rs`
- Mover para `crates/scriba-shell/tests/`: `editor/`, `update.rs` e os arquivos de `tests/shell/` que passam com zero plugins
- Mudar: `crates/scriba-app/tests/shell/main.rs`

- [ ] **Passo 1: quem se muda.** Um arquivo de `tests/shell/` vai para o `scriba-shell` se passa lá com `&[]` e **sem mudar asserção**. Os que falham ficam no `scriba-app`. O número total de testes do workspace não pode cair: anote antes e depois no commit.
- [ ] **Passo 2: GP2**, em `zero_plugins.rs`: abre um vault, edita, renomeia e grava uma nota; o trilho tem só arquivos e configurações; o painel direito não aparece, o botão dele não está na barra de título e `view.toggle_right_sidebar` não muda nada; um bloco `query` é código; a paleta abre.

**Rodar:** `T-shell`, `T-app shell`.
**Commit:** `Shell tests run without any plugin`

### Tarefa 9: crate `scriba-plugin-notes`

**Arquivos**
- Criar: `crates/plugins/notes/{Cargo.toml,src/lib.rs}`
- Mover: `crates/scriba-app/src/views/notes/*` para `crates/plugins/notes/src/`; `crates/scriba-app/tests/shell/{mentions,outgoing}.rs` para `crates/plugins/notes/tests/notes/`
- Mudar: `Cargo.toml`, `crates/scriba-app/{Cargo.toml,src/views/mod.rs}`, `crates/scriba-core/src/boundaries_tests.rs`, `crates/scriba-app/tests/locales.rs`

- [ ] **Passo 1:** `lib.rs` declara `search`, `tags`, `outline`, `backlinks`, `outgoing` e `query_blocks`, e exporta um `Plugin` por módulo: `pub const SEARCH: Plugin`, `TAGS`, `OUTLINE`, `BACKLINKS`, `OUTGOING`. `views::PLUGINS` os usa na mesma ordem de hoje.
- [ ] **Passo 2:** depende só de `scriba-shell`, `scriba-core` e dos externos que já usava. Os `crate::workspace::…` viram `scriba_shell::workspace::…`.
- [ ] **Passo 3: fronteiras.** `violations` passa a rodar também sobre `crates/plugins/notes/src`, com os donos de lá: os cinco dividem um crate, e o compilador não impede um de importar o outro. `query_blocks` é de `search`.
- [ ] **Passo 4:** os testes movidos abrem a janela só com o plugin que testam.

**Rodar:** `cargo test -p scriba-plugin-notes`, `T-core`, `cargo test -p scriba-app`.
**Commit:** `Search, tags, outline, backlinks and outgoing links get their crate`

### Tarefa 10: crate `scriba-plugin-bases`

**Arquivos**
- Criar: `crates/plugins/bases/{Cargo.toml,src/lib.rs}`
- Mover: `crates/scriba-app/src/views/base/*` para `crates/plugins/bases/src/` (o `mod.rs` vira a base do `lib.rs`); `crates/scriba-app/tests/shell/bases.rs` para `crates/plugins/bases/tests/`
- Mudar: `Cargo.toml`, `crates/scriba-app/{Cargo.toml,src/cli.rs,src/views/mod.rs}`, `crates/scriba-core/src/boundaries_tests.rs`, `crates/scriba-app/tests/{locales.rs,views/}`

- [ ] **Passo 1:** depende de `scriba-shell`, `scriba-core` e `scriba-features`. Exporta `pub const PLUGIN: Plugin`, `BaseView`, `BaseBlocks` e `EXTENSION`.
- [ ] **Passo 2:** `cli.rs` usa `scriba_plugin_bases::EXTENSION`. `tests/views/bases.rs` fica no `scriba-app`, porque usa a preparação de lá, e só troca importações.

**Rodar:** `cargo test -p scriba-plugin-bases`, `T-core`, `cargo test -p scriba-app`.
**Commit:** `Bases gets its crate`

### Tarefa 11a: tabelas de textos que aceitam outros crates

**Arquivos**
- Mudar: `crates/scriba-shell/src/i18n/mod.rs`

- [ ] **Passo 1: tabelas em execução**, em `i18n/mod.rs`:

```rust
/// Os textos de um crate: um JSON plano por idioma.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Locales {
    pub pt_br: &'static str,
    pub en: &'static str,
}

/// Junta os textos de um crate aos que já existem. Repetir não muda nada.
pub fn add(locales: Locales);
```

  As tabelas ficam num `RwLock` que já nasce com as do shell e guarda `SharedString`, para `t` só clonar. Um cadeado envenenado é usado assim mesmo (`PoisonError::into_inner`), sem `unwrap`.
- [ ] **Passo 2: testes** em `i18n/mod.rs`: uma chave acrescentada aparece nos dois idiomas; repetir `add` não muda nada; as do shell continuam lá; uma chave ausente ainda mostra a si mesma.

**Rodar:** `cargo test -p scriba-shell --lib i18n`, `T-app locales`.
**Commit:** `Text tables accept other crates`

### Tarefa 11b: cada crate traz os seus textos

**Arquivos**
- Criar: `locales/{pt-BR,en}.json` em `crates/scriba-app`, `crates/plugins/notes` e `crates/plugins/bases`
- Mudar: `crates/scriba-shell/{src/plugins.rs,src/app.rs,locales/*.json}`, `crates/scriba-app/{src/main.rs,src/lib.rs,src/cli_tests.rs,src/views/mod.rs,tests/locales.rs}`, os `Plugin` de `notes` e `bases`

- [ ] **Passo 1:** `Plugin` ganha `pub locales: Locales`, e o laço de `app::init` chama `i18n::add` antes de `register`. Os cinco de `notes` dividem o mesmo par, e o dono `BASE` de `waiting` traz os do `scriba-app`.
- [ ] **Passo 2:** o `main.rs` chama `i18n::add` com os textos do `scriba-app` antes de ler os argumentos: a linha de comando e o MCP os usam sem abrir janela. O mesmo na preparação de testes e exemplos que usam textos antes de `init`; `cli_tests.rs`, por exemplo, afirma que a mensagem de `CliError::TooLarge` não começa com `cli.`.
- [ ] **Passo 3: dividir o JSON** com um script, que não entra no repositório. Uma chave vai para o plugin se só ele a usa, contando as montadas em execução: `right_panel.tab.<id>`, `settings.keyboard.area.<área>`, `status.item.<id>` e os pares `.one` e `.other`. Vai para o `scriba-app` se só ele a usa. O resto fica no shell. A ordem das chaves em cada arquivo é a de hoje.
- [ ] **Passo 4: `tests/locales.rs`** passa a conferir, para cada crate: as mesmas chaves e os mesmos `{nomes}` nos dois idiomas; toda chave escrita nos fontes existe no JSON do próprio crate ou no do shell; nenhuma chave se repete entre crates. E, no total, a soma das chaves é a de antes da divisão (1.209 por idioma).

**Rodar:** `T-shell`, `cargo test -p scriba-plugin-notes`, `cargo test -p scriba-plugin-bases`, `cargo test -p scriba-app`.
**Commit:** `Each crate brings its own texts`

---

## Parte 3 — Telas

O usuário mandou seguir com o canvas como está desenhado: https://claude.ai/artifact/UbMCgrd1egzxzHdsXSLUs2, artboards `Main` e `Plugins-estados`. Os textos e as medidas abaixo são os de lá. As cores saem do tema: `#111113` é `sidebar`, `#222226` é `accent`, `#8e8e96` é `muted_foreground`, `#b6b6bd` é `secondary_foreground`. Medidas novas viram constantes em `theme/metrics.rs`.

O canvas mostra os 14 plugins. Nesta versão a página lista só os seis que já existem, e a contagem diz "6 de 6 ligados". Não entram, porque nada os usa ainda: os grupos "Tarefas e tempo" e "Para fora do Scriba", a etiqueta "precisa de", o bloco "Com outros plugins" e as três perguntas (0.2.4), e a marca "Novo" (0.2.6).

### Tarefa 12a: como um plugin se apresenta

**Arquivos**
- Mudar: `crates/scriba-shell/src/{plugins,app}.rs`, os `Plugin` de `crates/plugins/{notes,bases}` e de `scriba-app`, os `locales/*.json` de `notes` e `bases`, `crates/scriba-app/tests/{locales,shell/plugins}.rs`

- [ ] **Passo 1: o contrato**, em `plugins.rs`. `Plugin` ganha `pub about: Option<About>`; `None` é o que ainda não é plugin (o dono `BASE`).

```rust
/// Como a página Plugins apresenta um plugin. Os textos saem do id:
/// `plugin.<id>.title`, `.summary`, `.about` e `.off`.
#[derive(Clone, Copy)]
pub struct About {
    pub icon: IconName,
    /// Posição na página; a ordem de registro é a das vistas.
    pub order: u8,
    pub brings: &'static [Brings],
}

/// Uma coisa que o plugin acrescenta.
#[derive(Clone, Copy)]
pub struct Brings {
    pub icon: IconName,
    /// Chave do texto em `locales/`.
    pub key: &'static str,
    /// O comando cujo atalho aparece ao lado, se houver um.
    pub command: Option<&'static str>,
}

/// Os plugins que ligam e desligam, na ordem da página.
pub fn listed(cx: &App) -> Vec<(&'static str, About)>;
/// O nome do plugin no idioma em uso.
pub fn title(id: &str) -> SharedString;
```

  `app::init` guarda a lista num global privado de `plugins.rs`, de onde `listed` lê.
- [ ] **Passo 2: os seis**, com estes ícones e esta ordem:

| Id | Ícone | O que traz (ícone, chave, comando) |
|---|---|---|
| `search` | `Search` | `PanelLeft`, `plugin.search.panel`, `view.search`; `Code`, `plugin.search.blocks` |
| `tags` | `Tag` | `PanelLeft`, `plugin.tags.panel`, `view.tags` |
| `backlinks` | `Link` | `PanelRight`, `plugin.backlinks.panel`, `view.backlinks`; `Hash`, `plugin.backlinks.status` |
| `outline` | `ListTree` | `PanelRight`, `plugin.outline.panel`, `view.outline` |
| `outgoing` | `ExternalLink` | `PanelRight`, `plugin.outgoing.panel`, `view.outgoing` |
| `bases` | `Table2` | `Table2`, `plugin.bases.files`; `Code`, `plugin.bases.blocks`; `Terminal`, `plugin.bases.new`, `base.new` |

  Se `IconName` não tiver um deles, use o que a vista do plugin já usa.
- [ ] **Passo 3: textos.** Português, com o inglês equivalente em `en.json`:

| Chave | Texto |
|---|---|
| `plugin.search.title` | Busca |
| `plugin.search.summary` | Painel de busca no texto das notas e blocos query |
| `plugin.search.about` | Procura no texto de todas as notas do vault. Aceita frase exata, `tag:`, `path:` e `-palavra`. |
| `plugin.search.panel` | Painel Busca |
| `plugin.search.blocks` | Blocos `query` nas notas |
| `plugin.search.off` | O painel, o comando e o atalho somem na hora, e os blocos `query` aparecem como código. Abrir uma nota pelo nome continua funcionando. Nada é apagado das suas notas. |
| `plugin.tags.title` | Tags |
| `plugin.tags.summary` | Árvore com as tags do vault |
| `plugin.tags.about` | As tags do vault em árvore, com um campo para filtrar pelo nome. Abrir uma tag mostra as notas que a têm. |
| `plugin.tags.panel` | Painel Tags |
| `plugin.tags.off` | O painel e o comando somem na hora. As tags continuam nas suas notas. |
| `plugin.backlinks.title` | Backlinks |
| `plugin.backlinks.summary` | Quem cita a nota aberta, com e sem link |
| `plugin.backlinks.about` | As notas que apontam para a nota aberta, as que citam o nome dela sem link e os links do vault que não levam a lugar nenhum. |
| `plugin.backlinks.panel` | Painel Backlinks |
| `plugin.backlinks.status` | Contagem na barra de status |
| `plugin.backlinks.off` | O painel, o comando e a contagem somem na hora. Os links continuam funcionando, e renomear uma nota continua atualizando quem aponta para ela. |
| `plugin.outline.title` | Estrutura |
| `plugin.outline.summary` | Os títulos da nota aberta, para pular entre eles |
| `plugin.outline.about` | Os títulos da nota aberta, na ordem do texto. Clicar em um leva até ele. |
| `plugin.outline.panel` | Painel Estrutura |
| `plugin.outline.off` | O painel e o comando somem na hora. Os títulos da nota não mudam. |
| `plugin.outgoing.title` | Links de saída |
| `plugin.outgoing.summary` | Para onde a nota aberta aponta |
| `plugin.outgoing.about` | Os links da nota aberta, separados entre os que têm destino e os que não têm, e as notas citadas pelo nome sem link. |
| `plugin.outgoing.panel` | Painel Links de saída |
| `plugin.outgoing.off` | O painel e o comando somem na hora. Os links dentro da nota continuam abrindo as notas. |
| `plugin.bases.title` | Bases |
| `plugin.bases.summary` | Notas em tabela, com arquivos .base e blocos base |
| `plugin.bases.about` | Mostra notas em tabela, com filtros, edição de célula e resumos. |
| `plugin.bases.files` | Arquivos `.base` |
| `plugin.bases.blocks` | Blocos `base` nas notas |
| `plugin.bases.new` | Comando Nova base |
| `plugin.bases.off` | Os comandos somem na hora e os blocos `base` aparecem como código. Um arquivo `.base` continua na árvore e pode ser lido como texto. Nenhum arquivo é alterado. |

- [ ] **Passo 4: teste** `every_plugin_has_its_texts`, no `scriba-app`: para cada item de `listed`, as quatro chaves do id e as de `brings` existem nos dois idiomas e não são vazias. `the_catalogue_lists_the_six` confere ids e ordem. As chaves montadas em execução entram na lista de exceções de `tests/locales.rs` do mesmo jeito que as de hoje.

**Rodar:** `T-app locales`, `T-app shell`, `cargo test -p scriba-shell --lib plugins`.
**Commit:** `Plugins say what they bring`

### Tarefa 12b: página Plugins

**Arquivos**
- Criar: `crates/scriba-shell/src/settings_page/plugins.rs`
- Mudar: `crates/scriba-shell/src/settings_page.rs`, `settings_page/{model,shell,parts}.rs`, `theme/metrics.rs`, `locales/*.json` do shell; `crates/scriba-app/tests/shell/`

- [ ] **Passo 1: a página no menu.** Primeira do grupo Aplicativo: `Group::App` com ordem 0; Atualizações passa para 5. Título `settings.plugins` ("Plugins"), ícone `Blocks`.
- [ ] **Passo 2: o que falta no modelo.**
  - `Page::header(build)`: conteúdo na mesma linha do título, à direita dele, com 16 px de espaço e ocupando o resto da largura.
  - `Section` ganha a margem de cima (`top`), 24 px como hoje; nesta página, 16 px.
  - `parts::rich(text, cx)`: um texto em que os trechos entre crases saem em fonte mono, com fundo `accent` e cor `foreground`, por `TextRun`. Teste do corte em trechos, com crase sem par virando texto comum.
- [ ] **Passo 3: o estado**, como `KeyboardEditor`: `PluginsPage { filter: Entity<InputState>, selected: &'static str }`, criada em `SettingsView::new`. A primeira da lista começa escolhida.
- [ ] **Passo 4: a coluna da esquerda** (720 px).
  - Na linha do título: `settings.plugins.count` ("{on} de {total} ligados"), 13 px, `muted_foreground`; à direita, o campo "Filtrar plugins", 220 x 34 px, canto de 6 px.
  - Seção "Notas" (`settings.plugins.notes`) num cartão. Cada linha: 52 px de altura, 16 px dos lados, 14 px entre as partes; ícone de 18 px; nome 15/20 px; resumo 13/18 px em `muted_foreground`, numa linha só com reticências; o interruptor à direita.
  - Desligado: ícone em `muted_foreground` e nome em `secondary_foreground`. Ligado: `secondary_foreground` e `foreground`.
  - A linha escolhida tem o fundo `accent`. Clicar na linha escolhe; clicar no interruptor chama `plugins::set_on` e também escolhe.
  - O filtro procura em nome e resumo, sem acento nem maiúscula (`fold_text`). Sem resultado, o cartão mostra "Nenhum plugin com “{query}”.", 14 px, `secondary_foreground`, com 20 px em cima e embaixo e 16 px dos lados.
  - Cada linha é um `Row` com o nome e o resumo como palavras, para a busca das configurações achar.
- [ ] **Passo 5: a coluna da direita**, que começa a 50 px do topo da página (`PLUGINS_ASIDE_TOP`).
  - Um cartão com o cabeçalho (20 px de margem, 14 px entre as partes): quadro de 40 px com canto de 8 px, fundo `accent` e ícone de 20 px; nome 17 px semibold; `plugin.<id>.about`, 14 px, entrelinha 1,5, `secondary_foreground`.
  - Uma linha por item de `brings`, com divisor em cima: 44 px de altura mínima, 16 px dos lados, 12 px entre as partes; ícone de 16 px em `muted_foreground`; texto 14 px; à direita, o atalho do comando como teclas. Um plugin desligado não tem atalho, então nada aparece.
  - Só com o plugin ligado: "Se você desligar" (`settings.plugins.off`), 24 px acima e 8 px abaixo, 14 px semibold; e `plugin.<id>.off`, 14 px, entrelinha 1,55, `secondary_foreground`.
- [ ] **Passo 6: testes.**
  - `the_switch_turns_a_plugin_off_and_on`: pela página aberta, clicar no interruptor de Busca tira `rail-search`, a contagem vira "5 de 6 ligados", e clicar de novo devolve.
  - `the_filter_keeps_what_matches`: "saida" deixa só Links de saída; "kanban" mostra a linha sem resultado.
  - `the_settings_search_finds_a_plugin`: "backlinks" no campo do menu mostra a página Plugins.
  - Os testes que escolhem uma página pelo número da ordem do menu mudam só esse número.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`.
**Commit:** `Plugins page in the settings`

### Tarefa 13a: arquivo de um plugin desligado

**Arquivos**
- Criar: `crates/scriba-shell/src/workspace/disabled_file.rs`
- Mudar: `crates/scriba-shell/src/workspace/{file_kinds,tabs,plugins,mod}.rs`, `locales/*.json` do shell e de `bases`, `crates/scriba-app/tests/shell/plugins.rs`

- [ ] **Passo 1: a vista.** `DisabledFile` implementa `FileView` e ocupa o lugar da vista do tipo quando o plugin dono está desligado. Guarda o `NoteView`, o id do plugin e se o texto está à vista; `toggle_source` alterna. `file_kinds.rs` ganha como saber o dono: `pub fn owner_off(&self, path: &VaultPath) -> Option<&'static str>`.
- [ ] **Passo 2: onde entra.** Uma função só decide a vista própria de um caminho: a do tipo, se ligado; `DisabledFile`, se o dono está desligado; nenhuma para nota. `push_note` e a parte de arquivos de `plugins_changed` (Tarefa 5b) a usam. O `NoteView` e o `Document` da aba não mudam: texto por salvar continua por salvar.
- [ ] **Passo 3: o desenho.** Na coluna da nota, no alto: `plugin.<id>.file_title`, 17 px semibold; `plugin.<id>.file_text`, 14 px, entrelinha 1,55, `secondary_foreground`; 10 px entre um e outro; e, 16 px abaixo, dois botões de 32 px com 8 px entre eles: o cheio `plugin.turn_on` ("Ligar {name}") e o de contorno `plugin.show_text` ("Ver como texto"). Para `bases`: "Este arquivo é uma base" e "O plugin Bases mostra as notas em tabela e está desligado."
  - "Ligar Bases" chama `plugins::set_on`, e a tabela aparece no lugar do aviso.
  - O foco do teclado cai no botão de ligar, e Tab chega ao outro.
- [ ] **Passo 4: testes.** Os três que diziam "abre como texto" (Tarefas 2 e 5b) mudam: agora abre o aviso. É a única asserção antiga que muda nesta versão, porque este é o comportamento novo.
  - `a_base_file_opens_a_notice_without_its_plugin`: na árvore, com ícone de arquivo comum; o aviso está à vista; "Ver como texto" mostra o texto; fechar a aba deixa o arquivo igual byte a byte.
  - `turning_bases_off_keeps_unsaved_text`: com texto alterado, desligar mostra o aviso, "Ver como texto" mostra o texto alterado, e a aba continua por salvar.
  - `the_notice_turns_the_plugin_on`: o botão liga Bases e a tabela aparece na mesma aba.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`.
**Commit:** `A file whose plugin is off says so`

### Tarefa 13b: atalho de um plugin desligado

**Arquivos**
- Mudar: `crates/scriba-shell/src/commands/mod.rs`, `settings_page/{keyboard,keyboard_view}.rs`, `locales/*.json` do shell, `crates/scriba-app/tests/shell/plugins.rs`

- [ ] **Passo 1: ler os desligados.** `CommandRegistry::iter_all()` devolve cada comando com o dono e se ele está ligado, na ordem da paleta. `iter` e `get` não mudam.
- [ ] **Passo 2: a lista.** `shortcuts(cx)` usa `iter_all`. Um comando desligado traz o nome do plugin e as teclas guardadas: a personalização do usuário, ou os padrões. Ele não aparece no filtro "Sem atalho", porque não dá para lhe dar um.
- [ ] **Passo 3: a linha apagada.** Altura e margens das outras. O nome em `muted_foreground`; à direita, com 12 px entre eles, `settings.keyboard.off` ("{plugin} está desligado"), 13 px, `muted_foreground`, e as teclas. Sem botões, sem destaque sob o mouse e sem o id.
- [ ] **Passo 4: tecla repetida ao religar** (achado da revisão da 1b). Com o plugin desligado, a tecla dele fica livre e pode ir para outro comando. Ao religar, os dois a teriam. A página Atalhos já marca duas teclas iguais; confira que marca também este caso, e que vale o comando que ganhou a tecla por último, não o do plugin que voltou.
- [ ] **Passo 5: testes.**
  - `a_shortcut_taken_while_the_plugin_was_off_is_flagged`: `view.search` com `ctrl-k`, Busca desligada, `ctrl-k` dado a outro comando, Busca religada: a página marca o conflito e a tecla continua no outro.
  - `the_shortcut_of_a_plugin_that_is_off_is_listed_dimmed`: com Busca desligada e `view.search` personalizado, a linha mostra a tecla guardada e nenhum `keyboard-change-view.search`; religar devolve os botões e a tecla.
  - Em `keyboard_view.rs`, o filtro "Sem atalho" pula o desligado.
  - `commands_keep_their_order` passa sem mudar.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`.
**Commit:** `Shortcuts of a plugin that is off stay listed`

---

## Tarefa 14: fechamento

- [ ] **Código:** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`.
- [ ] **GP1:** `cargo tree -p scriba-shell -e normal` não mostra `scriba-features`, `scriba-mcp` nem `scriba-plugin-`. **GP2** e **GP3:** testes das Tarefas 5b e 8b. **GP4:** não se aplica, porque nenhum dos seis usa outro.
- [ ] **Telas (GP6):** um agente que não escreveu o código compara com a 0.2.2, com tudo ligado, as mesmas cenas do fechamento da 0.2.2, nos dois temas. As telas novas são comparadas com o canvas.
- [ ] **Desempenho (GP5):** abrir, buscar e digitar no vault de 10 mil notas, em release, com os seis ligados e com os seis desligados, contra os números da 0.2.2.
- [ ] **Revisão (G7):** `/code-review` sobre `git diff dd67a88..`.
- [ ] **Documentos:** Spec (crates novos, contrato, `plugins` no `settings.json`), README se houver tela nova, e o que mudou em relação ao plano geral.
- [ ] **Versão:** `0.2.3` em `[workspace.package]`, `cargo update --workspace`, commit `Version 0.2.3`, branch local `release/0.2.3`.
- [ ] **Push, CI verde em Windows e Ubuntu, tag `v0.2.3`.** O usuário autorizou o release de cada versão em 2026-12-25.

## 4. Riscos

| Risco | O que fazer |
|---|---|
| Algo do plugin sobrevive ao desligamento (assinatura, foco, bloco desenhado) | O GP3 desliga e religa com uma nota que tem blocos, um `.base` e o painel abertos. Soltar a entidade solta as assinaturas dela |
| A Tarefa 7b move cerca de 36 mil linhas | Só `git mv` e visibilidade. O revisor confere com `git diff -M` que os arquivos são os mesmos |
| Testes somem na mudança de crate | Contagem antes e depois em cada commit das Tarefas 7a a 10 |
| Uma chave de texto montada em execução fica no crate errado | Aparece igual para quem usa, porque as tabelas se somam. O teste do shell com zero plugins e a comparação das telas pegam o resto |
| Mais crates, mais tempo de ligação dos testes | Medir `cargo test --workspace` antes e depois; se passar de 25% a mais, juntar os testes de integração de cada crate num binário só |

## 5. O que não entra

- Ferramentas do MCP que somem com o plugin: 0.2.4, junto com as de tarefas.
- Dono para serviços, bandeja, leitores, avisos e páginas de configurações: 0.2.4.
- `note.daily` na lista do modo avulso (`palette.rs`) e os grupos da página Atalhos, que citam áreas de plugins: 0.2.5, quando Diárias sair.
- Primeira abertura e migração de quem já usa: 0.2.5.

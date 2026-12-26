# Como criar um plugin oficial

Um plugin nativo é um crate em `crates/plugins/` que se apresenta ao `scriba-shell` por uma constante `Plugin`. O exemplo é o Grafo, em `crates/plugins/graph/`.

## 1. O crate e as dependências

`crates/plugins/graph/Cargo.toml`:

```toml
[dependencies]
scriba-core.workspace = true
scriba-features.workspace = true
scriba-plugin-tasks.workspace = true
scriba-shell.workspace = true
gpui-kit.workspace = true
```

- Lógica sem GPUI vai para `scriba-core` ou `scriba-features` (o Grafo usa `scriba_features::graph`).
- Um plugin pode depender de outro (o Grafo usa o de Tarefas), mas não de `scriba-app`. Dependência externa (o trecho omite `serde`, `serde_json` e `image`) pede justificativa e licença compatível com Apache-2.0.
- O shell não depende de nenhum plugin: `the_shell_depends_on_no_feature`, em `crates/scriba-core/src/boundaries_tests.rs`, confere.

Para um crate novo:

1. Ponha-o em `members` e em `[workspace.dependencies]` no `Cargo.toml` da raiz.
2. Ponha-o nas dependências de `crates/scriba-app/Cargo.toml`.
3. Acrescente a constante a `PLUGINS`, em `crates/scriba-app/src/views/mod.rs`, e acerte o tamanho do vetor. A ordem é a do registro e das vistas.

## 2. `Plugin`, campo a campo

`crates/plugins/graph/src/lib.rs`:

```rust
pub const PLUGIN: Plugin = Plugin {
    id: "graph",
    profile: Profile::Full,
    locales: LOCALES,
    register,
    about: Some(About {
        icon: IconName::Network,
        group: Group::Notes,
        order: 6,
        brings: &[Brings {
            icon: IconName::Network,
            key: "plugin.graph.view",
            command: Some("graph.open"),
        }],
        with: &[With {
            id: "tasks",
            key: "plugin.graph.with.tasks",
        }],
    }),
    needs: &[],
    ask: None,
};
```

Os tipos estão em `crates/scriba-shell/src/plugins.rs`.

| Campo | O que é |
|---|---|
| `id` | Chave em `plugins` no `settings.json` e prefixo dos textos da página |
| `profile` | `Profile::Notes` vem ligado em "Só notas"; `Profile::Full`, só na escolha completa |
| `locales` | As tabelas do crate |
| `register` | Chamada uma vez ao iniciar, esteja o plugin ligado ou não |
| `about` | O que a página Plugins mostra; `None` fica fora dela |
| `needs` | Plugins sem os quais este não funciona |
| `ask` | Pergunta antes de desligar, se há algo em curso (o de Tempo por tarefa usa `tracking::ask_before_off`) |

Em `About`: `icon`, `group` (`Notes`, `Time` ou `Outside`), `order` dentro do grupo, `brings` (o que acrescenta; `command` mostra o atalho ao lado) e `with` (relações).

## 3. O que dá para registrar

`register` recebe um `Registrar`, que se comporta como o `App` e guarda o dono. O que passa pelas funções `register_*` sai e volta com o plugin.

`crates/plugins/graph/src/lib.rs`:

```rust
fn register(cx: &mut Registrar) {
    graph::register(cx);
    // Depois de "abrir calendário", que já tem de estar registrado.
    graph::register_commands(cx);
}
```

A vista, em `crates/plugins/graph/src/graph/mod.rs`:

```rust
    register_view(
        cx,
        ViewSpec {
            id: GRAPH_VIEW,
            title_key: "graph.title",
            icon: IconName::Network,
            placement: Placement::Main,
            rail: false,
            build: |context, window, cx| cx.new(|cx| GraphView::new(context, window, cx)).into(),
        },
    );
```

O comando e o atalho padrão, no mesmo arquivo:

```rust
    register_command_after(
        cx,
        "calendar.open",
        // `Command` sozinho é o do layout, abaixo.
        scriba_shell::commands::Command::new(
            "graph.open",
            "graph.cmd.open",
            &["ctrl-shift-g"],
            |workspace, window, cx| workspace.open_view(GRAPH_VIEW, window, cx),
        ),
    );
```

Um comando pede mais lugares na interface pelos campos de `Command` (`crates/scriba-shell/src/commands/mod.rs`): `standalone`, `on_empty_pane`, `in_note_menu` e `group`. O shell não cita ids de plugin (`the_shell_names_no_plugin_command`).

| Registro | Onde está, em `crates/scriba-shell/src/` |
|---|---|
| `register_view` | `workspace/panels.rs` |
| `register_command`, `register_command_after` | `commands/shell/mod.rs` |
| `register_blocks` | `workspace/blocks.rs` |
| `register_file_kind` | `workspace/file_kinds.rs` |
| `register_overlay` | `workspace/overlay.rs` |
| `register_note_status` | `workspace/status_items.rs` |
| `register_task_request`, `register_default_note` | `workspace/external.rs` |
| `register_status_item`, `register_view_status`, `register_tray_entry` | `views/host.rs` |
| `register_service` | `views/runtime.rs` |
| `register_reader` | `views/vault_scan.rs` |
| `register_settings_page`, `register_vault_row`, `register_vault_section` | `settings_page/registry.rs` |
| `register_inline_fields` | `editor/inline_fields.rs` |

## 4. Textos

Cada crate tem `locales/pt-BR.json` e `locales/en.json`, com as mesmas chaves, embutidos com `include_str!` na constante `LOCALES` de `crates/plugins/graph/src/lib.rs`.

A página monta, a partir do `id`, `plugin.<id>.title`, `.summary`, `.about` e `.off`. As de `brings` e `with` são as chaves escritas na constante. Uma chave não pode estar em dois crates. Em `crates/scriba-app/tests/locales.rs`, ponha o crate em `CRATES` e acerte `TOTAL_KEYS`.

## 5. `needs` e `with`

`needs` é dependência dura: ligar o plugin liga o que ele precisa, e desligar esse outro o desliga junto. Sem ciclos (`needs_name_real_plugins_and_have_no_cycle`, em `crates/scriba-app/tests/shell/plugins.rs`). Tempo por tarefa, em `crates/plugins/tracking/src/lib.rs`, tem `needs: &["tasks"]`.

`with` é o "usa, se ligado": o cartão explica a relação e o código confere em uso. O Grafo não precisa de Tarefas; só perde o modo. Em `crates/plugins/graph/src/graph/mod.rs`:

```rust
/// Sem o plugin Tarefas não há modo Tarefas.
fn has_task_mode(cx: &App) -> bool {
    is_on(cx, "tasks")
}
```

A frase aparece nos dois lados, cada uma do seu ponto de vista. Em `crates/plugins/tasks/src/lib.rs`:

```rust
            With {
                id: "graph",
                key: "plugin.tasks.with.graph",
            },
```

## 6. O que acontece ao desligar

Os registros ficam, e quem os lê pula os de dono desligado: vistas, comandos, atalhos e indicadores somem na hora. A janela fecha as abas e os painéis do plugin e refaz blocos e vistas de arquivo (`crates/scriba-shell/src/workspace/plugins.rs`). Nenhum arquivo do vault muda, e as opções ficam guardadas.

O que o próprio plugin montou e continua vivo precisa reagir. Em `crates/plugins/graph/src/graph/build.rs`:

```rust
            // O modo Tarefas e a aba dele vão e voltam com o plugin.
            cx.observe_global::<AppState>(|this, cx| {
                if !has_task_mode(cx) {
                    this.set_mode(Mode::Notes, cx);
                }
                cx.notify();
            }),
```

## 7. Testes

**GP3**: desligar e religar com a janela aberta. Acrescente uma linha a `PLUGINS` em `crates/scriba-app/tests/shell/plugins.rs`, com as vistas, os comandos e os itens da barra de status; o teste é `each_plugin_leaves_and_comes_back`. A linha do Grafo:

```rust
    ("graph", &["graph"], &["graph.open"], &[]),
```

**GP4**: cada `with` de "usa, se ligado" tem um teste com o outro plugin desligado. Em `crates/scriba-app/tests/views/plugins.rs`, `the_graph_without_tasks_has_no_task_mode`:

```rust
    turn(&mut h, "tasks", false);
    assert_eq!(mode(&mut h), GraphMode::Notes);
    assert_eq!(h.nodes(), ["a"]);
    assert!(h.cx.debug_bounds("graph-tasks").is_none());
```

Um plugin novo também muda listas fixas dos testes:

- `ORDER`, em `crates/scriba-app/tests/shell/commands.rs`, se trouxer comando.
- `RAIL`, em `crates/scriba-app/tests/shell/plugins.rs`, se ganhar botão no trilho.
- `ROWS`, `LABELS` e as contagens, em `plugins_page.rs`, `first_run.rs` e `settings_search.rs`, na mesma pasta.

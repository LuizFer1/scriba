# Scriba 0.2.2 — Cortar os nós: plano de implementação

> **Para quem executa:** use `superpowers:subagent-driven-development`, `superpowers:executing-plans` ou o workflow `scriba-versao` (depois da Tarefa 1), uma tarefa por vez. Os passos usam caixas (`- [ ]`).

**Objetivo:** a base do Scriba deixa de conhecer tarefas, tempo, calendário, grafo, bases, exportação e os outros recursos que vão virar plugin. Nada muda para quem usa.

**Arquitetura:** a lógica das features sai do `scriba-core` para o crate novo `scriba-features`. Na interface, cada chamada da base a uma feature vira um registro: a feature se inscreve ao iniciar e a base só percorre a lista. Um teste lê os fontes e impede que uma dependência cortada volte.

**Tecnologia:** Rust 1.100.1, edição 2024, GPUI Kit 0.13.0. Nenhuma dependência nova.

**De onde vem:** [plano de plugins](plano-plugins.md), §4 e §6 (0.2.2). As regras R1 a R6 e os portões G1 a G9 e V1 a V7 são os do [plano 0.2](plano-v0.2.md), §5.

> **O que foi conferido.** O teste da Tarefa 3 (Apêndice A) foi compilado sozinho, passou no `clippy` e rodou sobre o código de hoje: é dele a contagem de 112 dependências. **Todo o resto do código deste plano é assinatura e lista de lugares a mexer, e não foi compilado.** Se o compilador discordar de uma assinatura, vale o compilador, e a mudança é anotada no commit.

---

## 1. Regras desta versão

1. **Comportamento igual.** Textos, atalhos, ordem dos comandos na paleta, ordem dos itens da barra de status e arquivos gravados não mudam.
2. **Testes existentes:** só mudam importações, a preparação e o jeito de chegar a um objeto (`Services`, `query_blocks()`, `TrayCommand`). Uma asserção que precise mudar é sinal de erro no corte: pare e relate.
3. **Um corte, um commit.** Cada commit compila e passa nos testes da sua tarefa.
4. **Só muda de arquivo o que está no módulo errado.** `views/host.rs`, `views/header.rs`, `views/system.rs` e `views/vault_scan.rs` já são da base e ficam onde estão até a 0.2.3, quando o `scriba-shell` nasce.
5. **Registros simples.** `&'static str` e `fn`, como o `ViewSpec` atual. A troca para `SharedString` e `Rc<dyn Fn>` é da 0.2.3, junto com o contrato (§4.2 do plano geral).
6. **Visibilidade já final.** Um item da base que uma feature usa vira `pub` agora, para a 0.2.3 ser só mudança de lugar. Cada tarefa lista os seus.
7. **Arquivos novos para os registros.** `tabs.rs` (631 linhas) e `file_tree.rs` (710) já passaram do alerta de 600 e não podem crescer.
8. **Builds:** `CARGO_BUILD_JOBS=2`, um cargo por vez, prioridade baixa. Depois de uma queda, procurar bytes NUL nos fontes.

**Comandos usados nas tarefas**

| Nome | Comando |
|---|---|
| `T-core` | `CARGO_BUILD_JOBS=2 cargo test -p scriba-core` |
| `T-features` | `CARGO_BUILD_JOBS=2 cargo test -p scriba-features` (a partir da Tarefa 8) |
| `C-app` | `CARGO_BUILD_JOBS=2 cargo check -p scriba-app --all-targets` |
| `T-app X` | `CARGO_BUILD_JOBS=2 cargo test -p scriba-app --test X` (`shell`, `views` ou `editor`) |

`T-core` inclui o teste de fronteiras. Toda tarefa termina com `cargo fmt`, os comandos listados nela e o commit.

## 2. Quem pode usar quem

A base não usa ninguém. Entre as features, só estas relações existem:

| Feature | Pode usar |
|---|---|
| `tasks` | `daily` |
| `tracking` | `tasks` |
| `graph` | `tasks` |
| `calendar` | `tasks`, `tracking` |
| `timers` | `tasks`, `tracking`, `calendar` |
| `search`, `tags`, `backlinks`, `outline`, `outgoing`, `daily`, `export`, `bases`, `agents` | – |

`calendar` usa `tracking` porque o painel do dia lista as sessões de tempo. O plano geral não dizia isso e foi corrigido.

`views/mod.rs`, `app.rs`, `cli.rs`, `lib.rs` e `main.rs` são a montagem (`app`): juntam tudo e podem usar todos, e ninguém importa nada deles.

## 3. Mapa das tarefas

A coluna **corta** conta quantas das 112 linhas de hoje somem da lista de pendências do teste de fronteiras. **Restam** é o que sobra dessas 112. O arquivo tem esse tamanho exato até a Tarefa 10 e no fim da 22; entre as duas ele tem também as linhas de passagem, listadas depois da tabela.

| # | Tarefa | Corta | Restam |
|---|---|---|---|
| 0 | Executável de referência da 0.2.1 | – | – |
| 1 | Workflow aceita outro plano | – | – |
| 2 | Dividir `event_dialog/form.rs` | – | – |
| 3 | Teste de fronteiras | – | 112 |
| 4 | Workflow: conferência seca | – | 112 |
| 5 | Datas e ids na base | 1 | 111 |
| 6 | Campo genérico na linha | 2 | 109 |
| 7 | Índice, valor digitado e resultado de bloco | 1 | 108 |
| 8 | Crate `scriba-features` | 1 (duas viram uma) | 107 |
| 9 | Peças comuns em `ui/` | 28 | 79 |
| 10 | Nota de evento é do Calendário | 1 | 78 |
| 11 | Leitura das notas com leitores registrados | 1 | 77 |
| 12 | Um serviço por feature | 21 | 56 |
| 13 | Ações da linha de tarefa | 1 | 55 |
| 14 | Bandeja e barra de status | 14 | 41 |
| 15 | Aviso sobre a janela | 2 | 39 |
| 16 | Registro de blocos | 14 | 25 |
| 17 | Registro de tipos de arquivo | 1 | 24 |
| 18 | Painéis laterais | 8 | 16 |
| 19 | Diárias e modelos | 3 | 13 |
| 20 | Páginas de configurações | 3 | 10 |
| 21 | Exportar | 9 | 1 |
| 22 | Pedido de tarefa vindo de fora | 1 | 0 |
| 23 | Fechamento | – | 0 |

**Linhas de passagem.** `Services` e os métodos do `Workspace` escondem dependências do teste. Quando um corte os tira, a dependência aparece com nome, e fica na lista até a tarefa que a resolve. As previstas pela leitura do código (o nome exato sai do teste):

| Entra na | De | Para | Sai na |
|---|---|---|---|
| 11 | `workspace/export.rs` | `views/task_facts` | 21 |
| 12 | `views/task_panel/` | `views/tracking`, `views/timers` | 13 |
| 12 | `views/indicators.rs`, `views/tray.rs`, `workspace/status_bar.rs` | `views/tracking`, `views/timers`, `views/alarms`, `views/report_view`, `views/timers_panel` | 14 |
| 16 | `workspace/export.rs` | os hóspedes de blocos em `views/` | 21 |
| 19 | `workspace/external.rs` | `views/daily` | 22 |

---

## Parte 1 — Preparo e core

### Tarefa 0: executável de referência da 0.2.1

Sem um "antes" não há como afirmar que as telas ficaram iguais. Guardar o executável, e não as imagens, permite capturar o antes e o depois no mesmo dia, com as mesmas datas na tela.

**Arquivos:** `examples/views/main.rs`. O executável fica em `target-referencia/`, que o git ignora e o `cargo clean` não apaga.

Usar sempre a pasta `target/`, a padrão e a mais recente. Compilar em outra é começar do zero, o que esta máquina aguenta mal.

- [ ] **Passo 1:** conferir que o código é o da 0.2.1: `git diff --stat v0.2.1..HEAD -- crates Cargo.toml Cargo.lock` não mostra nada.
- [ ] **Passo 2:** duas cenas novas, `fields` e `fields-reading`. Nenhuma cena de hoje mostra as etiquetas de prazo dentro do editor, que é o desenho que a Tarefa 6 troca. As duas abrem `Casa.md`, que já tem uma tarefa vencida e uma concluída:

```rust
"fields" | "fields-reading" => {
    let reading = scene == "fields-reading";
    let _ = window.update(cx, |_, window, cx| {
        if let Ok(path) = VaultPath::new("Casa.md") {
            workspace.update(cx, |workspace, cx| {
                workspace.open_note(&path, false, window, cx);
                if reading {
                    workspace.set_mode(NoteMode::Reading, window, cx);
                }
            });
        }
    });
}
```

- [ ] **Passo 3:** `CARGO_BUILD_JOBS=2 cargo build -p scriba-app --example views` e commit `Demo scenes for task fields in the editor`.
- [ ] **Passo 4:** copiar `target/debug/examples/views.exe` para `target-referencia/views-0.2.1.exe`.
- [ ] **Passo 5:** abrir uma cena do executável copiado com `SCRIBA_NO_FOCUS=1` e `-NoNewWindow`, para saber que ele roda sozinho.

### Tarefa 1: o workflow aceita outro plano

**Arquivos:** `.claude/workflows/scriba-versao.js`

Hoje o arquivo do plano está escrito em cinco lugares (linhas 3, 34, 124, 148 e 223), e a fase Planejar sempre inventa as próprias tarefas.

- [ ] **Passo 1:** depois da linha 17, ler os argumentos novos, com o comportamento antigo como padrão:

```js
const planFile = (args && args.plan) || 'docs/plano-v0.2.md'
// Um plano que já traz as tarefas: Planejar só as transcreve.
const tasksFile = args && args.tasks
```

- [ ] **Passo 2:** trocar `docs/plano-v0.2.md` por `${planFile}` nas linhas 124, 148 e 223. As linhas 3 e 4 (`meta`) são literais: escrever "uma versão do plano do Scriba" e `args: { version, plan?, tasks?, skip?, planOnly? }`. Na linha 34, manter `docs/plano-v0.2.md §5.1`, onde as regras moram.
- [ ] **Passo 3:** citar `docs/obsidian-recomendacoes.md` (linhas 124 e 223) só quando `planFile` for o padrão.
- [ ] **Passo 4:** com `tasksFile`, o prompt de Planejar passa a ser:

```js
`Transcreva as tarefas de ${tasksFile} para o formato pedido, na mesma ordem, uma entrada por "### Tarefa N".
Pule as tarefas ${(args.skip || []).join(', ') || '(nenhuma)'}. Não junte, não divida, não invente e não edite nada.
Em goal, escreva "Siga a Tarefa N de ${tasksFile}" e o resumo dela; o implementador lê o arquivo.
behaviorChange é false em todas, salvo se a tarefa disser o contrário.`
```

- [ ] **Passo 5:** poder parar depois de Planejar, para a conferência da Tarefa 4. Logo depois do `log` com a lista de tarefas:

```js
if (args.planOnly) return { version, baseRev, plan }
```

- [ ] **Passo 6:** com `tasksFile`, os prompts de revisar e de revisão final citam também esse arquivo, para o revisor conhecer as linhas de passagem da §3.
- [ ] **Passo 7:** em `RULES`, R4 passa a dizer "lógica sem GPUI em `scriba-core` ou `scriba-features`, interface em `scriba-app`". Em `BUILD_RULES`, "prefira `cargo test -p scriba-core` ou `-p scriba-features`".
- [ ] **Passo 8:** trocar `Claude Sonnet 5.5` pelo modelo que estiver codificando, nas três ocorrências da linha `Co-Authored-By`.
- [ ] **Passo 9:** conferir: `grep -n 'plano-v0.2' .claude/workflows/scriba-versao.js` mostra só o valor padrão e a citação da §5.1.
- [ ] **Passo 10:** commit `Version workflow takes the plan file and a ready task list`.

### Tarefa 2: dividir `event_dialog/form.rs`

O arquivo tem 803 linhas, e o G6 recusa acima de 800. Vem antes por ser só mudança de lugar (R3).

**Arquivos:**
- Mover: `views/event_dialog/form.rs` para `views/event_dialog/form/mod.rs`
- Criar: `views/event_dialog/form/repeat.rs`, com um `impl` do formulário

- [ ] **Passo 1:** `git mv`, e levar para `repeat.rs` as funções `render_repeat`, `render_interval`, `render_reminders` e `render_series` (linhas 500 a 686), com `reminder_label` e `unit_label` (73 a 98), que só elas usam. Conferir com `grep` antes de levar as duas últimas.
- [ ] **Passo 2:** `wc -l` dos dois arquivos: nenhum acima de 650.
- [ ] **Passo 3:** `C-app` e `T-app views`.
- [ ] **Passo 4:** commit `Event form split in two files`.

### Tarefa 3: teste de fronteiras

Na 0.2.3 e na 0.2.4 os crates passam a garantir as fronteiras. Até lá, nada impediria uma dependência cortada de voltar. O teste mora no `scriba-core` porque é o crate que compila rápido.

**Arquivos:**
- Criar: `crates/scriba-core/src/boundaries_tests.rs` (Apêndice A) e `crates/scriba-core/src/boundaries_pending.txt`
- Modificar: `crates/scriba-core/src/lib.rs`

- [ ] **Passo 1:** copiar o Apêndice A, criar `boundaries_pending.txt` vazio e acrescentar ao `lib.rs`:

```rust
#[cfg(test)]
mod boundaries_tests;
```

- [ ] **Passo 2:** `CARGO_BUILD_JOBS=2 cargo test -p scriba-core boundaries`. Esperado: **falha** com "dependência nova" e a lista.
- [ ] **Passo 3:** gravar a lista em `boundaries_pending.txt`, uma por linha, sem aspas nem vírgulas. São 112 linhas se nada mudou desde o commit `bb78620`; a Tarefa 2 troca o caminho de algumas.
- [ ] **Passo 4:** rodar de novo. Esperado: passa.
- [ ] **Passo 5:** commit `Test that keeps the base from knowing the features`.

**Como usar nas tarefas seguintes.** Depois do corte, o teste falha com "apague da lista, já cortadas": apague exatamente essas linhas. Se falhar com "dependência nova", há dois casos. Se o mesmo commit tirou o que a escondia (`Services`, um método do `Workspace`, um arquivo que mudou de lugar), ela entra na lista e o commit diz em que tarefa sai. Se não, o corte criou uma dependência de verdade: refaça o corte. Arquivo criado ou movido entra em `OWNERS` no mesmo commit.

### Tarefa 4: conferência seca do workflow

Só se a execução for pelo `scriba-versao`.

- [ ] **Passo 1:** rodar só a fase Planejar:

```js
{ version: "0.2.2", plan: "docs/plano-plugins.md", tasks: "docs/plano-0.2.2.md",
  skip: ["0", "1", "2", "3", "4", "23"], planOnly: true }
```

- [ ] **Passo 2:** conferir que vieram as tarefas 5 a 22, na ordem, sem junção.
- [ ] **Passo 3:** a execução de verdade é a mesma chamada sem `planOnly`. A 23 fica fora porque pede um revisor de telas e o ok do usuário.

### Tarefa 5: datas e ids na base

**Arquivos:**
- Criar: `scriba-core/src/dates.rs`, `scriba-core/src/ids.rs`
- Modificar: `scriba-core/src/{lib.rs, frontmatter/types.rs, links/blocks.rs, time/mod.rs, time/events.rs, time/daily.rs, tasks/mod.rs, tasks/write.rs, tasks/graph.rs, bases/eval.rs}` e, no app, `workspace/attachments.rs`, `views/edit.rs`, `settings_page/vault.rs` e quem importa `When`

- [ ] **Passo 1:** `dates.rs` recebe `When` com o `impl` e o `Display` (`time/events.rs:55-108`) e `format_date` (`time/daily.rs:11-37`), com os testes que falam só deles. `When::datetime` passa a `pub`, porque `events.rs` continua a usá-lo.
- [ ] **Passo 2:** `ids.rs` recebe `ID_ALPHABET`, `id_from`, `unused_id` e `new_id` (`tasks/write.rs:370-403`), com os dois testes de id (linhas 637 e 643).
- [ ] **Passo 3:** não deixar `pub use` nos lugares antigos. Achar quem importa:

```bash
grep -rnE 'new_id|format_date|events::(When|\{[^}]*When)' --include=*.rs crates
```

- [ ] **Passo 4:** `T-core`, `C-app`.
- [ ] **Passo 5:** apagar 1 linha da lista (`workspace/attachments.rs -> scriba_core::time`) e commit `Dates and ids are part of the base`.

### Tarefa 6: campo genérico na linha

A base passa a reconhecer `[nome:: valor]` sem saber o que é um prazo. **Quem filtra os nomes conhecidos é quem chama**, passando a lista. Assim o teste `finds_dataview_fields_in_task_lines`, que exige que `[outro:: x]` não vire campo, mantém as asserções.

**Arquivos:**
- Modificar: `scriba-core/src/preview/{display.rs, tests.rs}`, `scriba-core/src/tasks/model.rs`, `editor/{mod.rs, config.rs, labels.rs, render/mod.rs}`, `workspace/note_view.rs`
- Criar: `editor/inline_fields.rs`, `views/task_panel/inline_fields.rs`
- Testes: `tests/editor/{media.rs, typing.rs}`, `examples/live_preview.rs`

- [ ] **Passo 1:** em `preview/tests.rs`, as chamadas a `inline_fields` passam os nomes escritos por extenso (`&["due", "priority", "dependsOn", "id"]`), e não `FieldKey::NAMES`, que sai deste crate na Tarefa 8. Teste novo: com a lista vazia, `- [ ] pagar [due:: 2026-12-15]` não tem campo e o `DisplayText` mostra o texto como escrito.
- [ ] **Passo 2:** no core:

```rust
pub struct InlineField {
    pub range: Range<usize>,
    /// O nome como escrito.
    pub name: String,
    pub value: String,
}

/// `names`: os campos que alguém sabe mostrar, sem diferenciar maiúsculas.
pub fn inline_fields(source: &str, unit: &Unit, names: &[&str]) -> Vec<InlineField>;
```

O comentário de `display.rs:47` cita `crate::tasks`: reescrever sem o caminho, senão o Passo 1 da Tarefa 8 acusa.

Em `tasks/model.rs`, `FieldKey` ganha `pub const NAMES: [&'static str; 11]` e `pub fn named(name: &str) -> Option<Self>`, sem diferenciar maiúsculas.

- [ ] **Passo 3:** no editor (`editor/inline_fields.rs`):

```rust
/// Como uma feature mostra os campos `[nome:: valor]` que entende.
#[derive(Clone, Copy)]
pub struct InlineFields {
    pub names: &'static [&'static str],
    pub chip: fn(&InlineField, &ChipContext) -> Chip,
}

pub struct ChipContext<'a> {
    /// A tarefa da linha está concluída.
    pub done: bool,
    /// `AAAA-MM-DD`; vazio se o app não disse.
    pub today: &'a str,
}

pub struct Chip {
    /// O texto da etiqueta, já com espaços que não quebram.
    pub text: String,
    /// Pinta a etiqueta como vencida.
    pub alert: bool,
}

impl MarkdownEditor {
    pub fn set_inline_fields(&mut self, fields: Option<InlineFields>, cx: &mut Context<Self>);
}

pub fn register_inline_fields(cx: &mut App, fields: InlineFields);
```

É um método à parte, como `set_code_renderer`, e não um campo de `EditorLabels`: aquele tipo deriva `PartialEq` e `Default`, e `set_labels` o compara. `set_inline_fields` chama `self.list.remeasure()` e `cx.notify()`.

- [ ] **Passo 4:** `editor/render/mod.rs:140-172` usa `self.inline_fields`; sem ele, a lista de campos é vazia. `EditorLabels` perde os 16 campos de `due` a `priority_highest`, o método `chip` e a função `or`.
- [ ] **Passo 5:** `views/task_panel/inline_fields.rs` recebe a lógica que estava em `chip`, com as mesmas chaves de tradução (`editor.due` etc.), e o vencido: `Due`, não concluída e `preview::is_past`. `views::register` a inscreve.
- [ ] **Passo 6:** `note_view.rs:159`, onde hoje está `set_labels`, chama também `set_inline_fields` com o que estiver registrado.
- [ ] **Passo 7:** em `tests/editor/media.rs` e `typing.rs`, a preparação passa a chamar `set_inline_fields`; o rótulo comprido de `media.rs` vem de um `InlineFields` do próprio teste. As asserções não mudam.
- [ ] **Passo 8:** `T-core`, `C-app`, `T-app editor`.
- [ ] **Passo 9:** apagar 2 linhas da lista e commit `Inline fields are shown by whoever knows them`.

### Tarefa 7: índice, valor digitado e resultado de bloco

**Arquivos:**
- Criar: `scriba-core/src/blocks.rs`, `scriba-core/src/bases/sources.rs`
- Apagar: `scriba-core/src/index/bases.rs`
- Modificar: `scriba-core/src/{lib.rs, index/mod.rs, bases/mod.rs, bases/cell.rs, export/results.rs, frontmatter/mod.rs, frontmatter/types.rs}`, `editor/properties/fields.rs`, `views/base/mod.rs`, `workspace/export.rs`

- [ ] **Passo 1:** `index::FileMeta` ganha `pub fn created(&self) -> Option<SystemTime>` e `pub fn len(&self) -> u64`. O `clippy` pede `is_empty` ao lado de `len`: chamar de `size` evita isso.
- [ ] **Passo 2:** `bases/sources.rs` recebe a conversão para hora local e:

```rust
/// Cada nota com o que uma linha de base precisa.
pub fn sources(data: &IndexData) -> impl Iterator<Item = (&str, &NoteData, FileMeta)>;
```

Os dois usos de `base_sources()` (`views/base/mod.rs:325` e `workspace/export.rs:55`) passam a `bases::sources(&data)`.

- [ ] **Passo 3:** `input_value` vai de `bases/cell.rs` para `frontmatter/types.rs`, exportada em `frontmatter/mod.rs`. `write_cell` a importa de lá.
- [ ] **Passo 4:** `BlockResult` e `TaskLine` vão de `export/results.rs` para `scriba_core::blocks`. O desenho em HTML fica em `export/results.rs`. Motivo: na Tarefa 16 o registro de blocos da base devolve esse tipo.
- [ ] **Passo 5:** `T-core`, `C-app`.
- [ ] **Passo 6:** apagar 1 linha da lista e commit `The index and frontmatter no longer know bases`.

### Tarefa 8: crate `scriba-features`

Mudança de lugar e reescrita das importações no **mesmo commit**, porque separadas não compilam.

**Arquivos:**
- Criar: `crates/scriba-features/{Cargo.toml, src/lib.rs}`
- Mover: `scriba-core/src/{tasks,time,graph,bases,export}` para `scriba-features/src/`
- Modificar: `Cargo.toml` da raiz, os `Cargo.toml` de `scriba-core`, `scriba-app` e `scriba-mcp`, `scriba-core/src/{lib.rs, frontmatter/mod.rs, frontmatter/types.rs, preview/mod.rs, preview/blocks.rs}`

- [ ] **Passo 1:** conferir que a base do core está limpa. Esperado: nenhuma linha.

```bash
grep -rnE 'crate::(tasks|time|graph|bases|export)' --include=*.rs crates/scriba-core/src \
  | grep -vE 'src/(tasks|time|graph|bases|export)/'
```

- [ ] **Passo 2:** o manifesto. `saphyr` e o recurso `html` do `pulldown-cmark` só são usados por `bases/parse.rs` e `export/html.rs`, então saem do `scriba-core`:

```toml
[package]
name = "scriba-features"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true
publish.workspace = true

[dependencies]
scriba-core.workspace = true
jiff.workspace = true
# O recurso html traz o pulldown-cmark-escape (MIT).
pulldown-cmark = { workspace = true, features = ["html"] }
saphyr.workspace = true

[dev-dependencies]
tempfile.workspace = true
```

Na raiz: `members` ganha `crates/scriba-features`, e `[workspace.dependencies]` ganha `scriba-features = { path = "crates/scriba-features" }`. `scriba-app` e `scriba-mcp` passam a depender dele.

- [ ] **Passo 3:** mover e reescrever:

```bash
mkdir -p crates/scriba-features/src
for m in tasks time graph bases export; do git mv crates/scriba-core/src/$m crates/scriba-features/src/$m; done
grep -rlE 'crate::' --include=*.rs crates/scriba-features/src \
  | xargs sed -i -E 's/\bcrate::(atomic|blocks|dates|frontmatter|ids|index|links|markup|preview|vault)\b/scriba_core::\1/g'
grep -rlE 'scriba_core::(tasks|time|graph|bases|export)\b' --include=*.rs crates/scriba-app crates/scriba-mcp \
  | xargs sed -i -E 's/\bscriba_core::(tasks|time|graph|bases|export)\b/scriba_features::\1/g'
```

`scriba-features/src/lib.rs` declara os cinco módulos, e o `lib.rs` do core os perde.

- [ ] **Passo 4:** o que era `pub(crate)` no core e as features usam vira `pub`: `frontmatter::parse_bool` e `preview::blocks::parser_options` (reexportada como `preview::parser_options`; o módulo `blocks` continua fechado). Se o compilador apontar outro, abrir só ele e anotar no commit.
- [ ] **Passo 5:** em `boundaries_tests.rs`, a parte que procura `scriba_core::` com nome de `LOGIC` sai, junto com a constante. Fica a que procura `scriba_features::`. As 7 linhas que ainda apontam para `scriba_core::` passam a `-> scriba_features` e viram 6, porque `views/vault_scan.rs` tinha duas. Regravar pela saída do teste e conferir no diff que só essas mudaram.
- [ ] **Passo 6:** `T-core`, `T-features`, `CARGO_BUILD_JOBS=2 cargo test -p scriba-mcp`, `C-app`.
- [ ] **Passo 7:** `git log --follow --oneline -3 crates/scriba-features/src/tasks/write.rs` mostra commits anteriores à mudança.
- [ ] **Passo 8:** commit `Feature logic moves to the scriba-features crate`, com o `Cargo.lock` junto: o `release.yml` compila com `--locked`.

---

## Parte 2 — Peças comuns e serviços

### Tarefa 9: peças comuns em `ui/`

**Arquivos:** criar `scriba-app/src/ui/{mod.rs, check.rs, field.rs, notice.rs, time.rs}`.

| Sai de | O quê | Vai para |
|---|---|---|
| `views/calendar/chip.rs:15` | `check_box` | `ui/check.rs` |
| `views/event_dialog/mod.rs:73,86,93` | `field_error`, `marked`, `invalid_border` | `ui/field.rs` |
| `views/mod.rs` | `notice`, `warn`, `done`, `notice_with` | `ui/notice.rs` |
| `views/mod.rs` | `clock`, `countdown_clock`, `short_duration` | `ui/time.rs` |
| `views/alarms.rs:95,100` | `when_label`, `when_at_label` | `ui/time.rs` |

Ficam onde estão: `clip` e `range_title` (o Calendário pode usar Tempo por tarefa) e `timers_panel::text_button` (só Timers o usa).

- [ ] **Passo 1:** mover, com `pub` nos itens, e trocar as importações.
- [ ] **Passo 2:** testes que importam `views::{clock, countdown_clock, short_duration}` passam a `scriba_app::ui::time`.
- [ ] **Passo 3:** `C-app`, `T-app views`, `T-core`.
- [ ] **Passo 4:** apagar 28 linhas da lista e commit `Shared interface pieces get their own module`.

### Tarefa 10: a nota de evento é do Calendário

`event_dialog` importa `create_event_note` e `file_name` de `alarms`, e `alarms` lê eventos: um círculo entre Calendário e Timers.

**Arquivos:** criar `views/event_dialog/create.rs`; modificar `views/alarms.rs`, `views/event_dialog/form/mod.rs`.

- [ ] **Passo 1:** mover as duas funções (`alarms.rs:288` e `:320`). `create_alarm` fica em Timers e as importa.
- [ ] **Passo 2:** `C-app`, `T-app views`, `T-core`.
- [ ] **Passo 3:** apagar 1 linha da lista e commit `Event notes are created by the calendar`.

### Tarefa 11: leitura das notas com leitores registrados

**Arquivos:**
- Modificar: `views/vault_scan.rs` e quem chama `tasks()`, `shown_tasks()`, `events()`, `ids()`
- Criar: `views/task_facts.rs` (dono `tasks`), `views/event_facts.rs` (dono `calendar`)
- Teste: `tests/views/main.rs` ou módulo novo `tests/views/scan.rs`

- [ ] **Passo 1:** teste novo: um `VaultScan` com dois leitores, um vault de três notas; depois da primeira leitura, `files_read()` é 3, não 6, e cada leitor recebeu os três textos. Mudar uma nota leva a 4.
- [ ] **Passo 2:** o tipo novo. Os leitores rodam fora da thread da interface, por isso `Send + Sync`:

```rust
/// O que um leitor tirou de uma nota.
type Fact = Box<dyn Any + Send>;

/// Um leitor registrado: recebe cada nota lida e guarda o que quiser dela.
#[derive(Clone)]
pub struct NoteReader {
    kind: TypeId,
    read: Arc<dyn Fn(&VaultPath, &str) -> Fact + Send + Sync>,
}

impl NoteReader {
    /// `T` identifica o leitor: dois leitores não podem devolver o mesmo tipo.
    pub fn new<T: Send + 'static>(read: fn(&VaultPath, &str) -> T) -> Self;
}

struct NoteData {
    meta: Meta,
    facts: HashMap<TypeId, Fact>,
}

impl VaultScan {
    pub fn new(readers: Vec<NoteReader>) -> Self;
    /// O que o leitor de `T` tirou de cada nota, por caminho.
    pub fn facts<T: 'static>(&self) -> impl Iterator<Item = (&VaultPath, &T)>;
    /// O mesmo, sem as notas das pastas excluídas.
    pub fn shown_facts<T: 'static>(&self) -> impl Iterator<Item = (&VaultPath, &T)>;
    /// Quantos arquivos já foram abertos. Para os testes.
    pub fn files_read(&self) -> u64;
}

/// Inscreve um leitor; só vale antes de o primeiro vault abrir.
pub fn register_reader(cx: &mut App, reader: NoteReader);
/// A leitura do aplicativo, a mesma para todas as vistas.
pub fn shared(cx: &App) -> Entity<VaultScan>;
```

- [ ] **Passo 3:** cuidados. `reset` recria o `VaultScan` com `..Self::default()` e precisa manter `readers`. `put` é síncrono e passa pelos mesmos leitores. `NoteData` deixa de ser `Clone`; se algo o clonar, o compilador avisa.
- [ ] **Passo 4:** as funções das features, com os nomes de hoje:

```rust
// views/task_facts.rs
pub struct NoteTasks(Vec<Task>);
pub fn reader() -> NoteReader;
pub fn tasks(scan: &VaultScan) -> impl Iterator<Item = &Task>;        // todas
pub fn shown_tasks(scan: &VaultScan) -> impl Iterator<Item = &Task>;  // fora das excluídas
pub fn ids(scan: &VaultScan) -> HashSet<String>;

// views/event_facts.rs
pub struct NoteEvent(Option<Event>);
pub fn reader() -> NoteReader;
pub fn events(scan: &VaultScan) -> impl Iterator<Item = (&VaultPath, &Event)>;
```

As pastas excluídas só escondem tarefas; eventos e ids seguem valendo, como hoje.

- [ ] **Passo 5:** `C-app`, `T-app views`, `T-app shell`, `T-core`.
- [ ] **Passo 6:** apagar 1 linha da lista, acrescentar a de passagem de `workspace/export.rs` (§3) e commit `Notes are read once and handed to registered readers`.

### Tarefa 12: um serviço por feature

O global `Services` some. Cada feature guarda o seu, e a base ganha o ciclo de vida que hoje está em `views/mod.rs`.

**Arquivos:**
- Criar: `views/runtime.rs` (base)
- Modificar: `views/mod.rs`, `views/{tracking.rs, timers.rs, alarms.rs, alarm_notice.rs, edit.rs, unfinished.rs, commands.rs}`, `views/{calendar,event_dialog,graph,task_panel,timers_panel,report_view}`, `workspace/{export.rs, query_blocks/tasks.rs, status_bar.rs}`
- Testes: `tests/views/main.rs:308`, `tests/shell/{external.rs, properties.rs, status.rs}`, `examples/views/main.rs`

- [ ] **Passo 1:** o contrato, em `views/runtime.rs`:

```rust
/// O que uma feature faz enquanto o aplicativo vive.
#[derive(Clone, Copy)]
pub struct Service {
    /// A janela principal ficou pronta.
    pub start: fn(&mut App),
    /// Outro vault. `None` sem vault ou no modo avulso, em que nada é gravado.
    pub vault_changed: fn(Option<&Path>, &mut App),
    /// A cada segundo enquanto algo corre; `true` a cada 30.
    pub tick: fn(&Zoned, bool, &mut App),
    pub running: fn(&App) -> bool,
    /// O computador voltou da suspensão; vem depois do `tick` de todos.
    pub woke: fn(&mut App),
    pub quit: fn(&mut App),
}

impl Service {
    /// Não faz nada: a base dos outros, com `..Service::IDLE`.
    pub const IDLE: Self;
}

pub fn register_service(cx: &mut App, service: Service);
/// Algo começou ou parou: liga o relógio e refaz a bandeja.
pub fn timing_changed(cx: &mut App);
/// A última nota em foco: abrir uma vista tira o foco dela.
pub fn last_note(cx: &App) -> Option<VaultPath>;
```

Vão para lá `Runtime`, `ensure_ticking`, `switch_vault`, `sync_excluded`, `sync_scan`, `should_close`, `connect` e `settings_changed`.

- [ ] **Passo 2: a ordem importa.** Registrar `alarms`, depois `timers`, depois `tracking`: é a ordem de `switch_vault` e de `tick` hoje. `timers.load` vira o `start` de Timers e continua antes do primeiro `vault_changed`. A pergunta da sessão inacabada fica no `vault_changed` de Tempo, com `cx.defer`. A gravação dos timers no batimento passa a vir antes do batimento do rastreio; os dois não dependem um do outro.

  Ao voltar da suspensão, `on_system_wake` fica em `runtime.rs`: chama `tick(agora, false)` de todos e depois `woke` de todos. Só `alarms` preenche `woke`, com `check`, como hoje.

  O observador da leitura das notas faz hoje duas coisas, que se separam: `alarms::register` observa `vault_scan::shared(cx)` e chama `refresh`; `runtime.rs` observa a mesma leitura e refaz a bandeja, que mostra o título da tarefa em curso. A bandeja não mostra alarmes, então a ordem entre os dois não importa.

- [ ] **Passo 3:** cada feature tem o seu acesso, no lugar de `cx.global::<Services>()`:

| Hoje | Passa a ser |
|---|---|
| `.scan` | `vault_scan::shared(cx)` |
| `.tracker` | `tracking::shared(cx)` |
| `.timers` | `timers::shared(cx)` |
| `.alarms` | `alarms::shared(cx)` |

- [ ] **Passo 4:** as funções soltas de `views/mod.rs` vão para o dono: `start_tracking`, `stop_tracking` e `task_title` para `tracking.rs`; `announce` para `timers.rs`. `register_commands` e `register_view_specs` se dividem num `pub fn register(cx)` por feature. `views/mod.rs` só chama os `register`, na ordem de hoje. Os comandos continuam adiados num único `cx.defer`, com um só `shell::rebind(cx)` no fim, depois de todas as features.
- [ ] **Passo 5: a ordem dos comandos.** A paleta e a página de atalhos listam pela ordem de registro. Os comandos de `views/commands.rs` intercalam features (`tasks.open`, `time.toggle`, `calendar.open`, `graph.open`...). Acrescentar ao `CommandRegistry`:

```rust
/// Registra depois de `anchor`; sem ele, no fim.
pub fn register_after(&mut self, anchor: &str, command: Command<H>) -> bool;
```

Antes de mexer, um teste em `tests/shell/commands.rs` grava a lista completa de ids na ordem de hoje. Ele acompanha as Tarefas 16 a 21, que também tiram comandos da base.

- [ ] **Passo 6:** as constantes `TASKS_VIEW`, `REPORT_VIEW`, `TIMERS_VIEW`, `CALENDAR_VIEW` e `GRAPH_VIEW` vão para a feature dona. `views/mod.rs` as reexporta para os testes; nenhum arquivo de `src/` usa a reexportação.
- [ ] **Passo 7:** `tests/views/main.rs` passa a ter um `struct Services` próprio, montado pelos quatro `shared(cx)`. Os outros testes não mudam de forma.
- [ ] **Passo 8:** `C-app`, `T-app views`, `T-app shell`, `T-core`.
- [ ] **Passo 9:** apagar 21 linhas da lista e acrescentar as de passagem (§3): as de `views/task_panel/`, que saem na Tarefa 13, e as de `indicators.rs`, `tray.rs` e `status_bar.rs`, que saem na 14. Commit `Each feature keeps its own service`.

### Tarefa 13: ações da linha de tarefa

Tarefas não pode conhecer Tempo nem Timers, que dependem dela.

**Arquivos:**
- Criar: `views/task_panel/extend.rs` (dono `tasks`), `views/tracking_task_action.rs` (dono `tracking`), `views/timers_panel/task_actions.rs`
- Modificar: `views/task_panel/{mod.rs, actions.rs, rows.rs, render.rs, dates.rs}`

- [ ] **Passo 1:** o registro:

```rust
/// O que outra feature põe na lista de tarefas.
#[derive(Clone, Copy)]
pub struct TaskAction {
    pub id: &'static str,
    /// Posição na linha; os botões da própria lista vêm depois.
    pub order: u8,
    pub place: Place,
    /// A tecla na lista, mostrada na dica e no rodapé.
    pub key: Option<&'static str>,
    pub look: fn(&Task, &App) -> Look,
    pub run: fn(&Target, &mut Window, &mut App),
    /// Redesenha a lista quando o estado da ação muda.
    pub watch: fn(&mut Context<TaskPanel>) -> Subscription,
}

pub enum Place {
    /// Na linha.
    Row,
    /// No editor de datas.
    Dates,
}

pub struct Look {
    pub icon: IconName,
    pub tooltip: &'static str,
    /// Em curso: a linha fica destacada, com as ações à vista.
    pub running: bool,
}

pub struct Target {
    pub workspace: WeakEntity<Workspace>,
    pub key: TaskKey,
    pub task: Task,
    /// O dia escolhido no editor de datas.
    pub date: Option<Date>,
}

/// O tempo gravado e o da sessão em curso, em segundos.
pub type TaskTime = fn(&Task, &App) -> (i64, i64);

pub fn register_task_action(cx: &mut App, action: TaskAction);
pub fn register_task_time(cx: &mut App, time: TaskTime);
```

- [ ] **Passo 2:** onde usar. Inscrições de `mod.rs:179-180`: um `watch` por ação. `rows.rs:79-88` (`tracking`, `total`, `session`): `Look::running` e `TaskTime`. `rows.rs:146-186` (iniciar, parar, foco): as ações `Row`. `render.rs:96` (tecla S): a ação com `key`. `dates.rs:189` e `actions.rs:102` (lembrar): a ação `Dates`.
- [ ] **Passo 3:** quem registra. Tempo: iniciar e parar, com `order` 0, tecla `S` e `TaskTime`. Timers: "focar" (`order` 10, ícone `Clock`, dica `pomodoro.link`) e "lembrar" (`Dates`, ícone `Bell`, dica `alarm.remind`).
- [ ] **Passo 4:** manter: a dica embaixo do botão, a caixa laranja de parar, a tecla na dica, os `debug_selector`, e escolher a tarefa da linha ao iniciar.
- [ ] **Passo 5:** `C-app`, `T-app views`, `T-core`.
- [ ] **Passo 6:** apagar a linha de `timers_panel` e as de passagem de `views/task_panel/`. Commit `Time and timers add their own actions to a task`.

### Tarefa 14: bandeja e barra de status

**Arquivos:** `views/{host.rs, system.rs, tray.rs, indicators.rs}`, `workspace/status_bar.rs`; criar `views/tracking_indicator.rs`, `views/timers_panel/indicators.rs`, `views/timers_panel/tray.rs`. Teste: `tests/views/tasks.rs:217`.

- [ ] **Passo 1:** a bandeja. `TrayCommand` some:

```rust
/// Um item que uma feature põe no menu da bandeja.
#[derive(Clone, Copy)]
pub struct TrayEntry {
    pub id: &'static str,
    /// "Abrir" é 0 e "Sair" é 100.
    pub order: u8,
    /// O rótulo de agora e se dá para clicar.
    pub label: fn(&App) -> (SharedString, bool),
    pub run: fn(&mut App),
    /// O que acrescentar à dica do ícone.
    pub tooltip: fn(&App) -> Option<SharedString>,
}

pub struct TrayItem {
    pub id: &'static str,
    pub label: String,
    pub enabled: bool,
}

/// A única ação da bandeja: leva o id do item, como `RunCommand`.
#[derive(Clone, PartialEq, Default, Debug, gpui_kit::Action)]
#[action(namespace = scriba_tray, no_json)]
pub struct RunTray {
    pub id: SharedString,
}
```

Timers registra `timer.toggle` (10), `pomodoro.status` (20, desligado, com a dica quando não está parado) e `pomodoro.toggle` (30). O texto continua em minutos, para o menu não ser refeito a cada segundo. No teste, `TrayCommand::ToggleTimer` vira `"timer.toggle"`.

- [ ] **Passo 2:** os indicadores. `StatusItem` ganha `order: u8`: cronômetro avulso 0, tarefa 10, pomodoro 20, contagem 30, alarmes 40. O cronômetro avulso sai de `status_bar.rs` e vira um item registrado por Timers. A ordem na tela é a de hoje.
- [ ] **Passo 3:** o texto da vista em foco não é um indicador. Ele tem registro próprio:

```rust
/// O que a barra diz à direita com a vista `id` em foco, no lugar da contagem de notas.
pub fn register_view_status(cx: &mut App, id: &'static str, render: fn(&AnyView, &App) -> Option<AnyElement>);
```

Tarefas registra as abertas (com o `downcast` para `TaskPanel` do lado dela) e Tempo, o caminho do registro. Os `debug_selector` `status-open-tasks-N` e `status-time-log` continuam.

- [ ] **Passo 4:** `views/indicators.rs` fica só com `indicator`, `time_text`, `indicator_button` e `chip`. `handle_response` e `show_alarms` vão para `alarm_notice.rs`: hoje toda notificação do sistema é de Timers.
- [ ] **Passo 5:** `C-app`, `T-app views`, `T-app shell`, `T-core`.
- [ ] **Passo 6:** apagar 14 linhas da lista, mais as de passagem da Tarefa 12, e commit `Tray and status bar take registered items`.

A contagem de backlinks fica na barra por enquanto: usa só o índice, que é da base. Ela sai na 0.2.3, com o plugin Backlinks.

### Tarefa 15: aviso sobre a janela

**Arquivos:** criar `workspace/overlay.rs`; modificar `workspace/{mod.rs:507-511, render.rs:254}`, `views/alarm_notice.rs`.

- [ ] **Passo 1:** `pub fn register_overlay(cx: &mut App, render: fn(&App) -> Option<AnyElement>)`, e `render.rs` percorre a lista.
- [ ] **Passo 2:** o caso especial de `alarm.close_notice` em `run_command` some sem mecanismo novo. `shell::run` chama o comando dentro do mesmo despacho, então o próprio comando devolve a tecla:

```rust
run: |_, window, cx| {
    // Sem aviso aberto, o Esc é de quem vier depois.
    if alarm_notice::is_open(cx) {
        alarm_notice::close_all(window, cx);
    } else {
        cx.propagate();
    }
},
```

- [ ] **Passo 3:** conferir nos testes de alarme que Esc sem aviso ainda chega ao editor. Se não houver teste para isso, escrever um antes de mexer.
- [ ] **Passo 4:** `C-app`, `T-app views`, `T-app shell`, `T-core`.
- [ ] **Passo 5:** apagar 2 linhas da lista e commit `Window overlays are registered`.

---

## Parte 3 — Registros da janela

### Tarefa 16: registro de blocos

`query`, `tasks` e `base` são três hóspedes do mesmo registro.

**Arquivos:**
- Criar: `workspace/blocks.rs` (registro), `workspace/block_focus.rs` (de `query_blocks/focus.rs`)
- Mover: `workspace/query_blocks.rs` para `views/query_blocks.rs` (dono `search`), `workspace/query_blocks/tasks.rs` para `views/task_blocks.rs` (dono `tasks`), `workspace/base_blocks.rs` para `views/base/blocks.rs`
- Modificar: `workspace/{mod.rs, tabs.rs, tab_events.rs}`
- Testes: `tests/shell/{query_blocks.rs, external.rs:156}`, `tests/views/bases.rs:535,542,623`

- [ ] **Passo 1:** o registro:

```rust
/// O que um hóspede recebe, um por janela.
#[derive(Clone)]
pub struct BlockContext {
    pub panel: PanelContext,
    /// O foco do teclado entre os itens dos blocos, comum a todos.
    pub focus: Entity<BlockFocus>,
}

/// Quem desenha blocos de código de certas linguagens numa janela.
pub trait BlockHost {
    /// Liga o desenho ao editor da aba `tab`.
    fn install(&self, tab: u64, editor: &Entity<MarkdownEditor>, cx: &mut App);
    /// As abas que ainda existem.
    fn keep_tabs(&self, _tabs: &[u64], _cx: &mut App) {}
    /// O texto da aba mudou.
    fn text_changed(&self, _tab: u64, _text: &str, _cx: &mut App) {}
    /// Para exportar: cada linguagem com quem calcula o resultado de agora.
    fn exporters<'a>(&self, cx: &'a App) -> Vec<(&'static str, BlockExporter<'a>)>;
    /// O estado, para os testes o acharem pelo tipo.
    fn entity(&self) -> AnyEntity;
}

pub type BlockExporter<'a> = Box<dyn Fn(&str) -> BlockResult + 'a>;

pub fn register_blocks(cx: &mut App, build: fn(&BlockContext, &mut App) -> Box<dyn BlockHost>);

impl Workspace {
    pub fn block_host<T: 'static>(&self) -> Option<Entity<T>>;
    pub fn block_exporters<'a>(&self, cx: &'a App) -> HashMap<&'static str, BlockExporter<'a>>;
}
```

`Workspace::new` monta a lista a partir do registro, que já existe: `app::init` chama `views::register` antes de abrir a janela. Os campos `query_blocks` e `base_blocks` viram `blocks: Vec<Box<dyn BlockHost>>`.

- [ ] **Passo 2:** `BlockFocus` leva `focus`, `focus_pending` e `focus_expiry`. Uma linha deixa de conhecer `TaskKey`:

```rust
#[derive(Clone, Default)]
pub struct RowActions {
    /// A nota e a linha que Enter abre.
    pub open: Option<(VaultPath, usize)>,
    /// O que Espaço faz.
    pub toggle: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}
```

Dois usos reais, Busca e Tarefas, justificam a peça comum (R1). Quando um cache recomeça, só os focos daquela linguagem saem.

- [ ] **Passo 3:** `TaskBlocks` passa a ter os seus próprios `CACHED`, `SHOWN` e `Entry`. Se a cópia passar de umas 20 linhas, um `BlockCache<T>` comum vai para `workspace/blocks.rs`.
- [ ] **Passo 4:** o comando `query.focus_results` e `Workspace::focus_query_results` ficam na base e falam com `BlockFocus`, porque valem para qualquer bloco.
- [ ] **Passo 5:** `exporters` já nasce aqui e passa a ser usado na Tarefa 21. Índice não pronto devolve `BlockResult::Unavailable(t("export.unavailable"))`, como hoje.
- [ ] **Passo 6:** nos testes, `shell.query_blocks()` vira `shell.block_host::<QueryBlocks>()`, `shown_tasks` passa para `TaskBlocks` e `base_blocks()` vira `block_host::<BaseBlocks>()`.
- [ ] **Passo 7:** `C-app`, `T-app shell`, `T-app views`, `T-core`.
- [ ] **Passo 8:** apagar 14 linhas da lista. As de `workspace/export.rs` mudam de destino (linhas de passagem, §3) até a Tarefa 21. Commit `Code blocks are drawn by registered hosts`.

### Tarefa 17: registro de tipos de arquivo

Não basta trocar `is_base()`: a aba de um `.base` também mostra outra vista, alterna para o texto, recebe o foco e força o modo Fonte.

**Arquivos:**
- Criar: `workspace/file_kinds.rs`, `views/base/kind.rs`
- Modificar: `workspace/{tabs.rs, tab_events.rs, render.rs, file_tree.rs, fs.rs, linking.rs, opening.rs, dialogs.rs, external.rs, mod.rs}`, `cli.rs`, `commands/shell/list.rs`, `scriba-core/src/vault/{path.rs, find.rs, tests.rs}`

- [ ] **Passo 1:** o registro:

```rust
/// Um tipo de arquivo, além da nota, que o Scriba sabe abrir.
#[derive(Clone, Copy)]
pub struct FileKind {
    pub extension: &'static str,
    pub icon: IconName,
    /// A vista que toma o lugar do editor na aba.
    pub open: fn(&Entity<NoteView>, &PanelContext, &mut Window, &mut App) -> Box<dyn FileView>,
    /// O Markdown que um embed do arquivo mostra.
    pub embed: fn(&str) -> String,
}

pub trait FileView {
    fn view(&self) -> AnyView;
    /// O texto está à vista, no lugar da vista própria.
    fn shows_text(&self, cx: &App) -> bool;
    fn toggle_source(&self, cx: &mut App);
    fn focus(&self, window: &mut Window, cx: &mut App);
}

/// Os tipos registrados, baratos de clonar e de levar para um resolvedor.
#[derive(Clone, Default)]
pub struct FileKinds(Rc<[FileKind]>);

impl FileKinds {
    pub fn of(&self, path: &VaultPath) -> Option<FileKind>;
    pub fn extensions(&self) -> Vec<&'static str>;
}

pub fn register_file_kind(cx: &mut App, kind: FileKind);
pub fn file_kinds(cx: &App) -> FileKinds;
```

- [ ] **Passo 2:** cada lugar de hoje:

| Lugar | Passa a |
|---|---|
| `tabs.rs:50` `base: Option<Entity<BaseView>>` | `custom: Option<Box<dyn FileView>>` |
| `tabs.rs:84` ícone da aba, `file_tree.rs:297` | `file_kinds(cx).of(path).map(\|kind\| kind.icon)` |
| `tabs.rs:245` e `:530` modo Fonte forçado | vale para todo arquivo com `FileKind` |
| `tabs.rs:262` montagem da vista | `(kind.open)(&view, &contexto, window, cx)` |
| `tabs.rs:156` `active_base()` | `active_custom::<T>() -> Option<Entity<T>>`, pelo `downcast` de `view()` |
| `tabs.rs:161` `toggle_base_source` | `toggle_file_source` |
| `tabs.rs:413`, `tab_events.rs:15`, `render.rs:98` | `focus`, `shows_text` e `view` do `FileView` |
| `fs.rs:119` árvore | `tree(sort, extensions)` |
| `fs.rs:270` renomear | `rename_target(path, name, is_dir, extensions)`, que mantém a extensão registrada |
| `fs.rs:227` `create_base` | `create_with_extension(folder, name, extension, content)` |
| `linking.rs:76` embed | `(kind.embed)(&content)`; a cerca de crases vai para `views/base/kind.rs` |
| `linking.rs:244`, `opening.rs:45` | nota ou `file_kinds(cx).of(path).is_some()` |
| `dialogs.rs:129` `new_base` | `views::base::create(workspace, window, cx)` |

`embed_source` roda dentro de um resolvedor, sem `cx`: recebe `&FileKinds`.

- [ ] **Passo 3:** no core, `VaultPath::is_base` sai e entra `has_extension(&self, extension: &str) -> bool`, sem diferenciar maiúsculas. `Vault::find_note(name, others: &[&str])` recebe as outras extensões que valem. `external.rs` passa as registradas. `cli.rs:186` roda antes do GPUI e passa `&[views::base::EXTENSION]`.
- [ ] **Passo 4:** os comandos `base.new`, `base.toggle_source` e `base.focus_table` saem de `list.rs` para `views::base::register`, com `register_after`. O teste de ordem da Tarefa 12 confere.
- [ ] **Passo 5:** ficam `pub` no `Workspace`: `fs`, `report`, `current_folder`, `expand`, `refresh_tree`, `focus_active`.
- [ ] **Passo 6:** testes: `active_base()` vira `active_custom::<BaseView>()`. Um teste novo, em `tests/shell/file_kinds.rs` (os módulos que já existem estão perto das 800 linhas), registra um tipo de mentira (`.xyz`) e confere ícone, abertura, renomear e embed, sem nada de Bases.
- [ ] **Passo 7:** conferir que não sobrou nada: `grep -rnE 'is_base|BaseView|"\.base"' crates/scriba-app/src/workspace crates/scriba-core/src` mostra só testes.
- [ ] **Passo 8:** `T-core`, `C-app`, `T-app shell`, `T-app views`.
- [ ] **Passo 9:** apagar 1 linha da lista e commit `File kinds other than notes are registered`.

### Tarefa 18: painéis laterais

O plano geral não listava este corte. O teste o encontrou: `sidebars.rs` faz `downcast` para três painéis que viram plugin na 0.2.3.

**Arquivos:** `workspace/{sidebars.rs:146-176, views/mod.rs, views/search/mod.rs}`, `views/mod.rs`, `commands/shell/list.rs`. Testes: `tests/shell/{mentions.rs, outgoing.rs}`.

- [ ] **Passo 1:** cada painel ganha o seu `register(cx)`, chamado por `views::register` **antes** das outras features, na ordem de hoje: `search`, `tags`, `outline`, `backlinks`, `outgoing`. `workspace/views/mod.rs` fica com as peças comuns (`field`, `empty_state`, `primary_command`, `run_command`).
- [ ] **Passo 2:** `open_search` vira `search::open(workspace, window, cx)`, e o comando `view.search` passa a ser registrado pela Busca. O mesmo para `view.tags`, `view.backlinks`, `view.outgoing` e `view.outline`, com `register_after`.
- [ ] **Passo 3:** `unlinked_mention_count` e `outgoing_counts` só servem aos testes. No lugar, `pub fn panel<T: 'static>(&self, id: &str) -> Option<Entity<T>>`, e os testes pedem o painel. Para isso `Backlinks` e `Outgoing` viram `pub`.
- [ ] **Passo 4:** `C-app`, `T-app shell`, `T-core`.
- [ ] **Passo 5:** apagar 8 linhas da lista e commit `Side panels register themselves`.

### Tarefa 19: Diárias e modelos

**Arquivos:**
- Mover: `workspace/daily.rs` para `views/daily/mod.rs`
- Criar: `workspace/clock.rs`, com `now()`, `until_tomorrow()` e o teste dela
- Modificar: `workspace/{mod.rs:238, attachments.rs:14, palette.rs, palette_view.rs, external.rs:231}`, `views/calendar/day_panel.rs:58`, `commands/shell/list.rs`, `settings_page/vault.rs:22`
- Testes: `tests/shell/{external.rs:390, vault.rs:77,96}`

- [ ] **Passo 1:** os métodos viram funções:

```rust
pub fn open_today(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>);
pub fn ensure_today(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) -> Option<(VaultPath, Option<usize>)>;
pub fn insert_template(workspace: &mut Workspace, template: &VaultPath, window: &mut Window, cx: &mut Context<Workspace>);
pub fn pick_template(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>);
```

- [ ] **Passo 2:** a paleta deixa de conhecer modelos. `Source::Templates` e `Entry::Template` viram uma escolha de arquivo qualquer:

```rust
pub struct FilePick {
    pub files: Vec<VaultPath>,
    pub placeholder: &'static str,
    pub empty: &'static str,
    pub run: fn(&mut Workspace, &VaultPath, &mut Window, &mut Context<Workspace>),
}

impl Workspace {
    pub fn pick_file(&mut self, pick: FilePick, window: &mut Window, cx: &mut Context<Self>);
}
```

- [ ] **Passo 3:** ficam `pub` no `Workspace`: `create_with`, `toast_error`, `reveal_in_active` e `active_note`. Se `OpenNote` precisar abrir junto, preferir um acesso pequeno, como `active_view()`, a expor o tipo inteiro.
- [ ] **Passo 4:** `note.daily` e `template.insert` saem de `list.rs`, com `register_after`.
- [ ] **Passo 5:** só o Calendário usa `daily_note_on`, e pela §2 ele não usa `daily`. O método some: `day_panel.rs` chama direto `scriba_features::time::daily_path` com a configuração do vault e confere se o arquivo existe, que é tudo o que o método fazia.
- [ ] **Passo 6:** `external.rs:231` ainda chama `ensure_today` até a Tarefa 22: entra na lista a linha `workspace/external.rs [base] -> views/daily`. Hoje ela existe escondida num método.
- [ ] **Passo 7:** `C-app`, `T-app shell`, `T-app views`, `T-core`.
- [ ] **Passo 8:** apagar 3 linhas da lista e commit `Daily notes and templates leave the workspace`.

### Tarefa 20: páginas de configurações

**Arquivos:**
- Mover: `settings_page/vault.rs` para `views/daily/settings.rs`
- Criar: `settings_page/registry.rs`
- Modificar: `settings_page.rs`, `settings_page/{files.rs, agents.rs, model.rs, parts.rs}`

- [ ] **Passo 1:** o registro:

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group { General, Vault, App }

#[derive(Clone, Copy)]
pub struct SettingsPage {
    pub group: Group,
    pub order: u8,
    pub build: fn(&Vault, &App) -> Page,
}

pub fn register_settings_page(cx: &mut App, page: SettingsPage);
/// Uma linha na seção do vault aberto, na página "Arquivos".
pub fn register_vault_row(cx: &mut App, row: fn(PathBuf) -> Row);
```

- [ ] **Passo 2:** `MENU` some: as contagens saem do grupo de cada página. Ordem final igual à de hoje: Aparência, Editor, Arquivos; Diárias (0), Arquivos e links (10); Atualizações, Teclado. O índice que `select(page)` recebe não muda, e `examples/views/main.rs:438` usa `select(5)`.
- [ ] **Passo 3:** `open_vault` vai de `agents.rs` para `files.rs`, porque só olha o vault. `access_row` passa a ser registrada por Agentes.
- [ ] **Passo 4:** ficam `pub(crate)`: `Page`, `Section`, `Row` e `keywords` de `model.rs`, as funções de `parts.rs` que Diárias usa, `VAULT_CONFIG`, e acessos de leitura para os três campos de `Vault`.
- [ ] **Passo 5:** a seção "Eventos" continua nessa página. Ela passa ao Calendário na 0.2.4, quando ele vira plugin.
- [ ] **Passo 6:** `C-app`, `T-app shell` (inclui `settings_search` e `agents`), `T-core`.
- [ ] **Passo 7:** apagar 3 linhas da lista e commit `Settings pages are registered`.

### Tarefa 21: Exportar

**Arquivos:**
- Mover: `workspace/export.rs` para `views/export/mod.rs`, `workspace/export_dialog.rs` para `views/export/dialog.rs`
- Criar: `views/export/options.rs`
- Modificar: `settings/export.rs`, `workspace/mod.rs:13,15`, `commands/shell/list.rs`
- Teste: `tests/shell/export.rs`

- [ ] **Passo 1:** `html_to(workspace: &Workspace, note: &VaultPath, dest: &Path, cx: &App) -> Result<(), FsError>` e `open_dialog(workspace, format, window, cx)` no lugar dos métodos.
- [ ] **Passo 2:** `NoteExportHost` perde `excluded`, `tasks` e `rows`, e ganha `exporters: HashMap<&'static str, BlockExporter<'a>>`, de `Workspace::block_exporters` (Tarefa 16). `block` vira `self.exporters.get(language).map(|run| run(body))`. As três formas de calcular vão para o hóspede de cada bloco: `task_groups` para `TaskBlocks`, a tabela com `cell_text` e `describe` para `BaseBlocks`.
- [ ] **Passo 3:** `page_setup` e `options` saem de `ExportSettings` para `views/export/options.rs`. O `struct` com os dados fica em `settings/`, para o `settings.json` não mudar.
- [ ] **Passo 4:** `note.export_html` e `note.export_pdf` saem de `list.rs`, com `register_after`.
- [ ] **Passo 5:** ficam `pub`: `embed_source`, `Workspace::read_note` e `Workspace::fs`.
- [ ] **Passo 6:** comparar byte a byte: exportar em HTML, antes e depois, uma nota do vault de demonstração com `query`, `tasks`, `base`, imagem e embed. `cmp` não mostra diferença.
- [ ] **Passo 7:** `C-app`, `T-app shell`, `T-core`.
- [ ] **Passo 8:** apagar 9 linhas da lista (e as de passagem das Tarefas 11 e 16) e commit `Export asks the registered blocks for their results`.

### Tarefa 22: pedido de tarefa vindo de fora

**Arquivos:** criar `views/task_request.rs` (dono `tasks`); modificar `workspace/{external.rs, external_dialog.rs}`. Teste: `tests/shell/external.rs`.

- [ ] **Passo 1:** o registro, em `external.rs`:

```rust
/// Uma tarefa pedida por `scriba task add` ou por `scriba://task`.
pub struct TaskToAdd {
    pub text: String,
    /// Sem nota, vai para a diária.
    pub note: Option<String>,
    pub due: Option<String>,
    pub from_link: bool,
}

pub fn register_task_request(
    cx: &mut App,
    handler: fn(&mut Workspace, TaskToAdd, &mut Window, &mut Context<Workspace>),
);
```

- [ ] **Passo 2:** `task_requested` e `add_task` viram funções em `views/task_request.rs`. Tarefas usa Diárias, como a §2 permite. `open` e `new` ficam na base.
- [ ] **Passo 3:** ficam `pub`: `confirm_external`, `Confirm`, `warn_not_found` e `edit_note`.
- [ ] **Passo 4:** sem ninguém registrado, nada é gravado. A mensagem "plugin Tarefas desligado" é da 0.2.4.
- [ ] **Passo 5:** `C-app`, `T-app shell`, `T-core`.
- [ ] **Passo 6:** apagar o que resta. **`boundaries_pending.txt` fica vazio**; o arquivo e a comparação saem do teste, que passa a exigir zero. Commit `The base no longer knows any feature`.

---

## Tarefa 23: fechamento

- [x] **Passo 1: código.** Um de cada vez: `cargo fmt --check`, `CARGO_BUILD_JOBS=2 cargo clippy --workspace --all-targets -- -D warnings`, `CARGO_BUILD_JOBS=2 cargo test --workspace`.
- [x] **Passo 2: fronteiras.**
  - O teste passa sem lista de pendências.
  - `cargo tree -p scriba-core` não mostra `saphyr` nem `scriba-features`.
  - `git diff bb78620.. -- '**/Cargo.toml' Cargo.toml` não traz crate externo novo.
- [x] **Passo 3: telas.** Um agente **que não escreveu o código** recompila o exemplo `views`, abre cada cena no executável de referência (Tarefa 0) e no novo, no mesmo dia, nos temas claro e escuro, e compara os pares. Janela fora da tela, sem foco, por `PrintWindow`. Cenas: `tasks`, `tasks-timer`, `report`, `report-sessions`, `timers`, `timers-quiet`, `timers-missed`, `timers-paused`, `timers-idle`, `pomodoro-end`, `calendar`, `week`, `event`, `event-new`, `alarm-dialog`, `alarm-edit`, `alarm-notice`, `unfinished`, `graph`, `graph-zoom`, `graph-local`, `graph-tasks`, `query-blocks`, `base`, `base-embed`, `fields`, `fields-reading`. Mais a paleta sem busca e as sete páginas de configurações.
  - Resultado: 126 pares comparados, sem diferença além de cronômetros e do número da versão. Fora das capturas, a revisão do código corrigiu dois erros visíveis em Diárias e modelos: um formato com códigos repetidos (`YYYY/MM/YYYY-MM-DD`) listava cada código duas vezes, e o seletor de modelo não achava a pasta escrita com outra caixa, espaços ou `\`.
- [x] **Passo 4: desempenho (G8).** Digitar numa nota de 1 MB, buscar e abrir um vault de 10 mil notas, em release, contra os números da 0.2.1. O ponto a olhar é a leitura das notas, que passou a guardar um `Box` por leitor.
- [x] **Passo 5: revisão.** `/code-review` sobre `git diff bb78620..` (G7).
- [x] **Passo 6: documentos.** Spec D41, D49 (R4), D50, D51 e D53: onde diz que essa lógica mora no `scriba-core`, passa a `scriba-features`. O README não muda, porque nada muda para quem usa.
- [x] **Passo 7: versão.** `0.2.2` em `[workspace.package]`, `cargo update --workspace`, commit `Version 0.2.2`.
- [ ] **Passo 8: push, CI verde em Windows e Ubuntu, tag `v0.2.2`.** Só depois do ok do usuário para esta versão.

## 4. Riscos

| Risco | O que fazer |
|---|---|
| A Tarefa 12 é a maior e mexe em quase todas as vistas | Se passar de uns 600 de diff, dividir: primeiro os `shared(cx)`, com `Services` ainda de pé; depois o `Service` e o relógio |
| Um registro montado tarde deixa a primeira janela sem um bloco ou painel | Todos se inscrevem em `views::register`, que roda antes de qualquer janela. Só os comandos são adiados, como hoje |
| Ordem de comandos ou indicadores muda sem ninguém notar | Teste com a lista completa de comandos (Tarefa 12) e `order` explícito nos indicadores |
| O teste de fronteiras lê texto, não o programa | Ele não vê método chamado em objeto. Por isso também recusa `impl Workspace` em arquivo de feature. O `scriba-shell`, na 0.2.3, é a garantia final |
| A máquina reinicia no meio de um commit | Um commit por corte; depois da queda, `git status` e busca por bytes NUL |

## 5. O que não entra

- Ligar e desligar, página de plugins e crate `scriba-shell`: 0.2.3.
- `app.rs` continua a chamar `views::register`. Ele se divide na 0.2.3, quando o executável passa a entregar a lista de plugins ao shell.
- Nome de plugin em atalhos, `SharedString` nos ids e idiomas por plugin: 0.2.3.
- Qualquer melhoria de tela.

---

## Apêndice A — `crates/scriba-core/src/boundaries_tests.rs`

Compilado sozinho com `rustc --test`, sem avisos no `clippy`. Na 0.2.1 acha 112 dependências.

```rust
//! A base não conhece as features, e as features não se importam em círculo.
//! Lê os fontes; na 0.2.3 e na 0.2.4 os crates passam a garantir o mesmo.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// De quem é cada caminho de `scriba-app/src`; vale o prefixo mais longo.
const OWNERS: &[(&str, &str)] = &[
    ("", "base"),
    ("app.rs", "app"),
    ("cli.rs", "app"),
    ("lib.rs", "app"),
    ("main.rs", "app"),
    ("mcp_host.rs", "agents"),
    ("settings_page/agents.rs", "agents"),
    ("settings_page/vault.rs", "daily"),
    ("workspace/base_blocks.rs", "bases"),
    ("workspace/daily.rs", "daily"),
    ("workspace/export.rs", "export"),
    ("workspace/export_dialog.rs", "export"),
    ("workspace/query_blocks.rs", "search"),
    ("workspace/query_blocks/", "search"),
    ("workspace/query_blocks/tasks.rs", "tasks"),
    ("workspace/views/backlinks.rs", "backlinks"),
    ("workspace/views/outgoing.rs", "outgoing"),
    ("workspace/views/outline.rs", "outline"),
    ("workspace/views/search/", "search"),
    ("workspace/views/tags.rs", "tags"),
    ("views/", "app"),
    ("views/alarm_notice.rs", "timers"),
    ("views/alarms.rs", "timers"),
    ("views/base/", "bases"),
    ("views/calendar/", "calendar"),
    ("views/calendar_model.rs", "calendar"),
    ("views/edit.rs", "tasks"),
    ("views/event_dialog/", "calendar"),
    ("views/graph/", "graph"),
    ("views/graph_model/", "graph"),
    ("views/graph_raster.rs", "graph"),
    ("views/header.rs", "base"),
    ("views/host.rs", "base"),
    ("views/indicators.rs", "base"),
    ("views/report_sessions.rs", "tracking"),
    ("views/report_view.rs", "tracking"),
    ("views/report_view/", "tracking"),
    ("views/system.rs", "base"),
    ("views/task_panel/", "tasks"),
    ("views/timers.rs", "timers"),
    ("views/timers_panel/", "timers"),
    ("views/tracking.rs", "tracking"),
    ("views/tray.rs", "base"),
    ("views/unfinished.rs", "tracking"),
    ("views/vault_scan.rs", "base"),
];

/// Quais outras features cada uma pode usar. `app` junta tudo.
const USES: &[(&str, &[&str])] = &[
    ("tasks", &["daily"]),
    ("tracking", &["tasks"]),
    ("graph", &["tasks"]),
    ("calendar", &["tasks", "tracking"]),
    ("timers", &["tasks", "tracking", "calendar"]),
];

/// Módulos com a lógica das features, que a base não pode importar.
const LOGIC: &[&str] = &["tasks", "time", "graph", "bases", "export"];

fn owner(path: &str) -> &'static str {
    OWNERS
        .iter()
        .filter(|(prefix, _)| path.starts_with(prefix))
        .max_by_key(|(prefix, _)| prefix.len())
        .map_or("base", |(_, owner)| owner)
}

fn allowed(from: &str, to: &str) -> bool {
    from == to
        || from == "app"
        || to == "base"
        || USES
            .iter()
            .any(|(feature, uses)| *feature == from && uses.contains(&to))
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// O texto sem comentários nem espaços, para `use a::{b, c}` ficar numa peça só.
/// Os testes do próprio arquivo ficam de fora.
fn squeezed(text: &str) -> String {
    let text: String = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default().trim())
        .collect();
    let end = text.find("#[cfg(test)]mod tests {").unwrap_or(text.len());
    text[..end].to_owned()
}

/// Os nomes logo depois de `at`: um só, ou cada um de `{a, b::c}`.
fn names(text: &str, at: usize) -> Vec<String> {
    let ident = |text: &str| -> String {
        let text = text.trim_start();
        text.chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    };
    let rest = &text[at..];
    let Some(inner) = rest.strip_prefix('{') else {
        return vec![ident(rest)];
    };
    let (mut depth, mut start, mut found) = (0, 0, Vec::new());
    for (ix, c) in inner.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => {
                found.push(ident(&inner[start..ix]));
                break;
            }
            '}' => depth -= 1,
            ',' if depth == 0 => {
                found.push(ident(&inner[start..ix]));
                start = ix + 1;
            }
            _ => {}
        }
    }
    found.retain(|name| !name.is_empty());
    found
}

/// Os caminhos de módulo (`views/edit`) que o arquivo cita.
fn cited(file: &str, text: &str, modules: &BTreeSet<String>) -> BTreeSet<String> {
    let mut module: Vec<&str> = file.trim_end_matches(".rs").split('/').collect();
    if module.last() == Some(&"mod") {
        module.pop();
    }
    let text = squeezed(text);
    let mut found = BTreeSet::new();
    let mut add = |base: &[&str], at: usize| {
        for name in names(&text, at) {
            let mut path = base.to_vec();
            path.push(&name);
            found.insert(path.join("/"));
        }
    };
    for area in ["views", "workspace", "settings_page"] {
        let key = format!("crate::{area}::");
        for (at, _) in text.match_indices(&key) {
            add(&[area], at + key.len());
        }
        let key = format!("crate::{area}::views::");
        for (at, _) in text.match_indices(&key) {
            add(&[area, "views"], at + key.len());
        }
    }
    let mut at = 0;
    while let Some(next) = text[at..].find("super::") {
        let first = at + next;
        let mut end = first;
        let mut base = module.clone();
        while text[end..].starts_with("super::") {
            base.pop();
            end += "super::".len();
        }
        add(&base, end);
        at = end;
    }
    // `filho::item`, e `irmao::item` depois de um `use super::irmao`.
    let known = |path: &str| {
        modules.contains(&format!("{path}.rs")) || modules.contains(&format!("{path}/mod.rs"))
    };
    let parent = &module[..module.len().saturating_sub(1)];
    for (at, _) in text.match_indices("::") {
        let head = &text[..at];
        let name = &head[head
            .rfind(|c: char| !c.is_alphanumeric() && c != '_')
            .map_or(0, |ix| ix + 1)..];
        if name.is_empty() || head[..head.len() - name.len()].ends_with("::") {
            continue;
        }
        for base in [&module[..], parent] {
            let mut base = base.to_vec();
            base.push(name);
            if base.len() > 1 && known(&base.join("/")) {
                add(&base, at + 2);
            }
        }
    }
    found
}

fn violations(root: &Path) -> BTreeSet<String> {
    let mut files = Vec::new();
    sources(root, &mut files);
    let modules: BTreeSet<String> = files
        .iter()
        .filter_map(|file| file.strip_prefix(root).ok())
        .map(|file| file.to_string_lossy().replace('\\', "/"))
        .collect();
    let mut found = BTreeSet::new();
    for file in &modules {
        if file.ends_with("tests.rs") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(file)) else {
            continue;
        };
        let from = owner(file);
        for path in cited(file, &text, &modules) {
            let (leaf, folder) = (format!("{path}.rs"), format!("{path}/mod.rs"));
            // Um nome que não é módulo é um item do módulo de cima.
            let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
            let above = [format!("{parent}.rs"), format!("{parent}/mod.rs")];
            let target = [leaf, folder]
                .into_iter()
                .chain(above)
                .find(|path| modules.contains(path));
            let Some(target) = target else {
                continue;
            };
            if !allowed(from, owner(&target)) {
                found.insert(format!("{file} [{from}] -> {path} [{}]", owner(&target)));
            }
        }
        let text = squeezed(&text);
        // Outro crate não pode acrescentar métodos ao `Workspace`.
        if !["base", "app"].contains(&from) && text.contains("impl Workspace {") {
            found.insert(format!("{file} [{from}] -> impl Workspace"));
        }
        if from == "base" {
            for (at, key) in text.match_indices("scriba_core::") {
                for name in names(&text, at + key.len()) {
                    if LOGIC.contains(&name.as_str()) {
                        found.insert(format!("{file} [base] -> scriba_core::{name}"));
                    }
                }
            }
            if text.contains("scriba_features::") {
                found.insert(format!("{file} [base] -> scriba_features"));
            }
        }
    }
    found
}

/// O que ainda falta cortar. A lista só diminui: cada corte apaga as suas linhas.
#[test]
fn base_does_not_know_the_features() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scriba-app/src");
    assert!(root.join("workspace/mod.rs").is_file(), "{root:?}");
    let found = violations(&root);
    let pending: BTreeSet<String> = include_str!("boundaries_pending.txt")
        .lines()
        .map(str::to_owned)
        .collect();
    let new: Vec<_> = found.difference(&pending).collect();
    let solved: Vec<_> = pending.difference(&found).collect();
    assert!(new.is_empty(), "dependência nova:\n{new:#?}");
    assert!(
        solved.is_empty(),
        "apague da lista, já cortadas:\n{solved:#?}"
    );
}
```

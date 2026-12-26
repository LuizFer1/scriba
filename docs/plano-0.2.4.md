# Scriba 0.2.4 — Tarefas, Grafo, Tempo, Calendário e Timers: plano de implementação

> **Para quem executa:** use o workflow `scriba-versao`, uma tarefa por vez. Os passos usam caixas (`- [ ]`).

**Objetivo:** os cinco viram plugins que ligam e desligam com a janela aberta, cada um no seu crate. Um Scriba sem eles não lê tarefas nem eventos e não mantém relógio.

**Arquitetura:** a mesma da 0.2.3. Cada contribuição é registrada uma vez, com o dono, e quem lê pula os donos desligados. Entram agora os donos do que vive no aplicativo inteiro: serviços, leitores de notas, bandeja, indicadores, avisos, campos na linha e pedidos de fora. Desligar um serviço é, para ele, o mesmo que fechar o Scriba; ligar é o mesmo que abrir.

**De onde vem:** [plano de plugins](plano-plugins.md), §4 e §6 (0.2.4). Valem as regras e os portões de lá e as regras 1 a 4 e 7 do [plano da 0.2.3](plano-0.2.3.md), §1.

> **O que foi conferido.** O plano foi escrito lendo o código da 0.2.2; os nomes que a 0.2.3 mudou seguem o plano dela. As assinaturas não foram compiladas: se o compilador ou o código discordar, vale o código, e a diferença é anotada no commit.

---

## 1. Regras desta versão

1. **Com tudo ligado, nada muda**, salvo a página Plugins, que passa a listar onze.
2. **Testes existentes** só mudam importações, a preparação e o jeito de chegar a um objeto. Uma asserção que precise mudar é sinal de erro: pare e relate.
3. **Mudança de comportamento e mudança de lugar não andam no mesmo commit.** As Tarefas 8a a 8e só movem.
4. **Nada é apagado.** Desligar um plugin não altera nota, registro de tempo nem estado gravado.
5. **Builds:** `nice -n 10 env CARGO_BUILD_JOBS=2 cargo …`, um cargo por vez.

**Comandos:** `T-core`, `T-shell`, `T-app X` como no plano da 0.2.3. `T-mcp` é `cargo test -p scriba-mcp`.

## 2. Ids e relações

| Id | O que registra | Precisa de | Usa, se ligado |
|---|---|---|---|
| `tasks` | vista, comandos `tasks.*`, bloco `tasks`, leitor de tarefas, campos na linha, estado da vista na barra, pedido `scriba task add` | – | – |
| `graph` | vista e comandos `graph.*` | – | `tasks` |
| `tracking` | vista `report`, comandos `time.*` e `report.*`, serviço, indicador, ação e tempo na lista de tarefas | `tasks` | – |
| `calendar` | vista e comandos `calendar.*`, leitor de eventos | – | `tasks`, `tracking` |
| `timers` | vista, comandos `pomodoro.*` e `alarm.*`, dois serviços, indicadores, bandeja, avisos, ações na lista de tarefas, leitor de eventos | – | `tasks`, `tracking`, `calendar` |

## 3. Decisões

1. **Ligado de verdade** é ligado pelo usuário e com tudo de que precisa também ligado. Um `settings.json` escrito à mão com `tracking` ligado e `tasks` desligado deixa os dois desligados, sem erro e sem mudar o arquivo.
2. **Tarefas desligado:** `- [ ]` continua clicável, os campos aparecem como texto e o bloco `tasks` aparece como código.
3. **Leitor de eventos:** registrado por `calendar` e por `timers`. Roda uma vez por nota se algum dos dois estiver ligado.
4. **Relógio:** só conta quem está ligado. Sem ninguém correndo, para, como hoje.
5. **Timers desligado** é como o Scriba fechado: o pomodoro pausa e a sessão vai para o registro, o estado é gravado, os avisos abertos somem. Ao religar, o que venceu aparece como perdido, igual a quando se abre o aplicativo.
6. **Tempo por tarefa com o cronômetro correndo** pergunta antes. O sim encerra a sessão e a grava.
7. **A nota padrão de um pedido de fora** (`scriba task add` sem nota) vem de quem a registrou. Hoje são as Diárias; na 0.2.5, com elas desligadas, o pedido exige a nota.

## 4. Mapa

| # | Tarefa | Tipo |
|---|---|---|
| 1 | Donos dos leitores de notas | comportamento |
| 2 | Donos do que vive no aplicativo | comportamento |
| 3 | Precisa de, usa e a pergunta antes de desligar | comportamento |
| 4a | Tarefas e Grafo ligam e desligam | comportamento |
| 4b | Tempo por tarefa liga e desliga | comportamento |
| 4c | Calendário e Timers ligam e desligam | comportamento |
| 5 | Pedidos de fora e MCP com Tarefas desligado | comportamento |
| 6 | Página Plugins com grupos e relações | tela, do canvas |
| 7 | Perguntas e aviso ao ligar | tela, do canvas |
| 8a | Crate `scriba-plugin-tasks` | só move |
| 8b | Crate `scriba-plugin-graph` | só move |
| 8c | Crate `scriba-plugin-tracking` | só move |
| 8d | Crate `scriba-plugin-calendar` | só move |
| 8e | Crate `scriba-plugin-timers` | só move |
| 9 | Fechamento | feita à parte |

---

## Parte 1 — Donos

### Tarefa 1: donos dos leitores de notas

**Arquivos**
- Mudar: `crates/scriba-shell/src/views/vault_scan.rs`, `views/runtime.rs`, `workspace/plugins.rs` ou onde `plugins_changed` estiver; em `scriba-app`, `views/{task_panel/mod,calendar/mod,alarms}.rs` e os testes de `vault_scan`

- [ ] **Passo 1:** `register_reader(cx: &mut Registrar, reader: NoteReader)` guarda o dono. Dois donos podem registrar o mesmo leitor (o mesmo `TypeId`): ele roda uma vez por nota.
- [ ] **Passo 2:** `VaultScan` guarda todos os leitores e quais estão ativos. `set_active(&mut self, on: impl Fn(&str) -> bool, cx)` recalcula os ativos; se o conjunto mudou, esquece as notas lidas, aumenta `generation` e `revision` e volta a `ready = false`. Quem chama relê com a lista do índice (`sync_scan`).
- [ ] **Passo 3:** sem leitor ativo, `sync` não abre arquivo nenhum: marca `ready` com a lista vazia. `files_read` não sobe.
- [ ] **Passo 4:** `runtime` chama `set_active` ao ligar a janela, antes da primeira leitura, e quando as preferências de plugin mudam.
- [ ] **Passo 5:** `alarms::register` também registra `event_facts::reader()`.
- [ ] **Passo 6: testes** em `vault_scan`: dois donos com o mesmo leitor leem uma vez; desligar um não relê; desligar os dois solta os fatos; sem leitores ativos `files_read` fica em zero; religar lê de novo.

**Rodar:** `cargo test -p scriba-shell --lib vault_scan`, `T-app views`, `T-app shell`.
**Commit:** `Note readers follow their plugin`

### Tarefa 2: donos do que vive no aplicativo

**Arquivos**
- Mudar: `crates/scriba-shell/src/views/{runtime,host,tray}.rs`, `workspace/{overlay,external}.rs`, `editor/inline_fields.rs`, `settings_page/registry.rs`, `workspace/note_view.rs`; em `scriba-app`, quem registra; testes de `views`

- [ ] **Passo 1:** passam a receber `&mut Registrar` e a guardar o dono: `register_service`, `register_status_item`, `register_view_status`, `register_tray_entry`, `register_overlay`, `register_inline_fields`, `register_task_request`, `register_settings_page` e `register_vault_row`. Quem lê cada lista pula os desligados. Um registro que hoje guarda um valor só continua a guardar um só, com o dono.
- [ ] **Passo 2: serviços.** `Service` ganha `off: fn(&mut App)`, que encerra o que corre antes de o serviço sair; em `IDLE` não faz nada. `runtime` guarda quais donos estavam ligados e, quando as preferências mudam:
  - saiu: `off`, depois `vault_changed(None)`, depois `quit`;
  - entrou: `start`, depois `vault_changed(raiz)`;
  - no fim, `timing_changed`. `tick`, `running`, `woke` e `quit` só chamam os ligados.
- [ ] **Passo 3: campos na linha.** Ao mudar, cada editor aberto recebe `set_inline_fields(registered_inline_fields(cx))` de novo.
- [ ] **Passo 4: testes**, em `scriba-shell`, com um plugin de mentira que registra um serviço que conta as chamadas: desligar chama `off`, `vault_changed(None)` e `quit` uma vez, nessa ordem; ligado de novo, `start` e `vault_changed`; `tick` não chega ao desligado; o relógio para quando o único que corria sai. O item da bandeja e o indicador somem e voltam na mesma posição.

**Rodar:** `T-shell`, `T-app views`, `T-app shell`.
**Commit:** `Services, tray and notices follow their plugin`

### Tarefa 3: precisa de, usa e a pergunta antes de desligar

**Arquivos**
- Mudar: `crates/scriba-shell/src/{plugins,app}.rs`, todos os `Plugin` existentes, `crates/scriba-app/tests/shell/plugins.rs`

- [ ] **Passo 1: o contrato.**

```rust
pub struct Plugin {
    // …
    /// Sem eles ligados, este não funciona.
    pub needs: &'static [&'static str],
    /// O que perguntar antes de desligar, se algo está em curso.
    pub ask: Option<fn(&App) -> Option<Question>>,
}

/// Uma pergunta antes de desligar um plugin.
pub struct Question {
    pub title: SharedString,
    pub text: SharedString,
    pub ok: SharedString,
}
```

- [ ] **Passo 2: ligado de verdade.** `is_on(cx, id)`: a escolha do usuário e `is_on` de cada `needs`. `chosen(cx, id)` devolve só a escolha.
- [ ] **Passo 3: ligar e desligar com os outros.**
  - `needed_by(cx, id) -> Vec<&'static str>`: os ligados que param sem ele.
  - `turn_on(cx, id) -> Vec<&'static str>`: liga também o que ele precisa e devolve o que ligou junto.
  - `turn_off(cx, id)`: desliga ele e os de `needed_by`, gravando uma vez só. `set_on` deixa de ser público.
  - `question(cx, id) -> Option<Question>`: a do próprio plugin ou a de quem vai junto.
- [ ] **Passo 4: testes** com plugins de mentira: cadeia de dois níveis; `settings.json` com o de cima ligado e o de baixo desligado; `turn_off` grava os dois; ligar o de cima liga o de baixo; um ciclo em `needs` é recusado por um teste que percorre a lista real.

**Rodar:** `T-shell`, `T-app shell`.
**Commit:** `Plugins can need one another`

---

## Parte 2 — Os cinco

### Tarefa 4a: Tarefas e Grafo ligam e desligam

- [ ] **Passo 1:** em `scriba-app/src/views/mod.rs`, `tasks` e `graph` saem de `waiting` e viram `Plugin`, na posição de hoje: a ordem do trilho, dos comandos e da barra não muda. Para a ordem, `waiting` pode ser cortado em mais de um trecho com o dono `BASE`.
- [ ] **Passo 2: Tarefas desligado.** O clique em `- [ ]` só troca o estado da caixa, sem `done::` nem próxima repetição: confira por onde passa o clique hoje (`edit.rs` ou o editor) e siga a decisão 2. Sem sugestões de campo ao digitar `[`.
- [ ] **Passo 3: Grafo sem Tarefas.** O modo Tarefas e a sua aba somem da barra do grafo; se era o modo em uso, volta para Notas. Religar devolve a aba.
- [ ] **Passo 4: testes.** `tasks` e `graph` entram na tabela de `each_plugin_leaves_and_comes_back` (GP3), com vistas, comandos, atalhos, blocos e barra de status. `the_graph_without_tasks_has_no_task_mode` (GP4). `a_checkbox_still_toggles_without_the_tasks_plugin`: o clique troca só o caractere, e o campo aparece como texto.

**Arquivos:** `crates/scriba-app/src/views/{mod,edit}.rs`, `views/{task_panel,graph,graph_model}/`, os `locales` de `scriba-app`, `crates/scriba-app/tests/{shell/plugins,views/}`.
**Rodar:** `T-app shell`, `T-app views`, `T-app editor` se existir no `scriba-app`.
**Commit:** `Tasks and graph turn on and off`

### Tarefa 4b: Tempo por tarefa liga e desliga

- [ ] **Passo 1:** `tracking` vira `Plugin` com `needs: &["tasks"]`. Leva `tracking::register`, `report_view::register`, os comandos `time.*` e `report.*`.
- [ ] **Passo 2:** `off` do serviço encerra a sessão em curso com `Tracker::stop`, que grava no registro. Uma sessão inacabada de outro dia não é tocada: volta a perguntar ao religar.
- [ ] **Passo 3:** `ask`: com o cronômetro correndo, "Parar o cronômetro e desligar?", "O cronômetro está em {task} há {time}. A sessão será encerrada e gravada no registro." e "Parar e desligar".
- [ ] **Passo 4:** `extend::register_task_action` e `register_task_time` recebem `&mut Registrar`; `registered` e `task_time` pulam os desligados. A tecla de uma ação desligada não faz nada, e o rodapé da lista não a mostra.
- [ ] **Passo 5: testes.** `tracking` na tabela do GP3. `turning_tracking_off_closes_the_session`: com o cronômetro correndo, o registro ganha a sessão e `running` some do disco. `the_task_list_without_tracking_has_no_timer`: sem botão, sem tecla S, sem coluna de tempo.

**Arquivos:** `crates/scriba-app/src/views/{mod,tracking,tracking_indicator,tracking_task_action,report_view,unfinished}.rs`, `views/task_panel/{extend,mod,rows,render}.rs`, `locales`, testes.
**Rodar:** `T-app shell`, `T-app views`.
**Commit:** `Time tracking turns on and off`

### Tarefa 4c: Calendário e Timers ligam e desligam

- [ ] **Passo 1:** `calendar` e `timers` viram `Plugin`. `timers` leva `alarms`, `alarm_notice`, `timers`, `timers_panel` e os comandos deles.
- [ ] **Passo 2: Calendário** sem Tarefas mostra só os eventos (o leitor já não traz tarefas) e não oferece a contagem de tarefas no painel do dia. Sem Tempo por tarefa, o painel do dia não tem a seção de sessões. Ele se refaz quando as preferências mudam.
- [ ] **Passo 3: Timers.** `off`: pausa o pomodoro (a sessão vai para o registro), grava o estado e fecha os avisos abertos; depois, `Timers` volta ao estado vazio sem gravar por cima. `start` relê o estado. `alarms` esquece a hora de acordar com `set_root(None)`.
- [ ] **Passo 4: Timers sem os outros.** Sem Tarefas, o painel não mostra a tarefa ligada ao pomodoro nem oferece ligar uma. Sem Tempo por tarefa, "Iniciar cronômetro" na bandeja é sempre o avulso. Sem Calendário, os alarmes continuam: criar, adiar e dispensar.
- [ ] **Passo 5: respostas do sistema.** `on_system_notification_response` e as ações da bandeja não fazem nada com o plugin desligado.
- [ ] **Passo 6: testes.** Os dois na tabela do GP3. GP4: Calendário sem Tarefas, Calendário sem Tempo por tarefa, Timers sem Calendário, Timers sem Tarefas. `an_alarm_missed_while_off_shows_when_it_comes_back`. `with_the_five_off_nothing_is_read_and_no_clock_runs`: `files_read` zero, sem `ticker`, a bandeja só com Abrir e Sair.

**Arquivos:** `crates/scriba-app/src/views/{mod,timers,alarms,alarm_notice}.rs`, `views/{calendar,timers_panel}/`, `crates/scriba-shell/src/views/runtime.rs` (acesso de teste), `locales`, testes.
**Rodar:** `T-app shell`, `T-app views`.
**Commit:** `Calendar and timers turn on and off`

### Tarefa 5: pedidos de fora e MCP com Tarefas desligado

**Arquivos**
- Mudar: `crates/scriba-shell/src/workspace/external.rs`, `crates/scriba-app/src/{cli,main,mcp_host}.rs`, `views/{task_request,daily/mod}.rs`, `crates/scriba-mcp/src/{lib,session}.rs`, `tools/{mod,tasks}.rs` e os testes, `locales`

- [ ] **Passo 1: nota padrão.** `external.rs` ganha `register_default_note(cx: &mut Registrar, find: fn(&mut Workspace, &mut Window, &mut Context<Workspace>) -> Option<VaultPath>)` e `default_note(...)`. `daily` a registra com `ensure_today`; `task_request` usa `default_note` e deixa de citar `daily`. Sem ninguém registrado, a tarefa sem nota mostra "Diga a nota: scriba task add TEXTO --note NOTA".
- [ ] **Passo 2: na janela.** Um pedido de tarefa com `tasks` desligado não grava nada e mostra um aviso com `external.task_off`: "O plugin Tarefas está desligado. Nada foi gravado."
- [ ] **Passo 3: na linha de comando.** `scriba task add` lê as configurações antes de mandar o pedido: desligado, escreve a mesma frase no erro padrão e sai com código 1, sem abrir janela.
- [ ] **Passo 4: no MCP.** `Host` ganha `fn plugin_on(&self, id: &str) -> bool` (padrão `true`). `AppHost` lê o `settings.json`, como já faz para o acesso. `list_tasks`, `add_task` e `set_task_status` são de `tasks`: com ele desligado não entram em `tools/list`, e uma chamada mesmo assim responde o erro "Plugin Tarefas desligado nas configurações do Scriba.", sem gravar.
- [ ] **Passo 5: testes** dos três caminhos, conferindo que nenhum arquivo do vault mudou; `daily_note` continua listada.

**Rodar:** `T-mcp`, `T-app shell`, `cargo test -p scriba-app --lib cli`.
**Commit:** `Outside requests answer when Tasks is off`

---

## Parte 3 — Telas

Canvas: https://claude.ai/artifact/UbMCgrd1egzxzHdsXSLUs2, artboards `Main` e `Plugins-estados`.

### Tarefa 6: página Plugins com grupos e relações

> **Como a 0.2.3 deixou a página:** `parts::rich` desenha os trechos entre crases como etiqueta de código; o divisor conta na altura de cada linha (52 na lista, 44 no cartão); sem espaço ao lado, a coluna da direita desce para baixo da lista. As linhas e os cartões novos seguem isso.

**Arquivos**
- Mudar: `crates/scriba-shell/src/{plugins,settings_page/plugins}.rs`, os `Plugin` dos onze, `locales`, testes

- [ ] **Passo 1:** `About` ganha `group: Group` (`Notes`, `Time`) e `with: &'static [With]`, com `With { id, key }`: o outro plugin e a frase da relação. Grafo entra em "Notas", antes de Bases; Tarefas, Calendário, Tempo por tarefa e Timers, em "Tarefas e tempo", nessa ordem.
- [ ] **Passo 2: o que cada um traz e os textos**, do canvas:

| Id | Ícone | Resumo |
|---|---|---|
| `graph` | `Network` | Mapa das ligações entre notas, tags e tarefas |
| `tasks` | `ListChecks` | Prazo, prioridade e recorrência em qualquer caixa |
| `calendar` | `CalendarDays` | Mês, semana e dia, com eventos em notas |
| `tracking` | `ChartColumn` | Cronômetro na tarefa e relatório de tempo |
| `timers` | `Timer` | Pomodoro, cronômetros e alarmes |

  - `tasks`: "Prazo, prioridade, recorrência e dependência em qualquer linha `- [ ]`, e um painel que reúne as tarefas do vault."; traz "Painel Tarefas" com o atalho, "Etiquetas de prazo e prioridade no editor", "Blocos `tasks` nas notas" e "Comando `scriba task add`". Ao desligar: "O painel, os comandos e os atalhos somem na hora. A caixa `- [ ]` continua clicável e os campos aparecem como texto. Nada é apagado das suas notas."
  - `graph`: "Um mapa das notas e das ligações entre elas, com tags e tarefas."; "Vista Grafo" com o atalho. Ao desligar: "A vista, os comandos e o atalho somem na hora. Os links das notas não mudam."
  - `calendar`: "Mês, semana e dia. Um evento é uma nota, e o calendário mostra também as tarefas com data."; "Vista Calendário", "Comando Novo evento". Ao desligar: "A vista e os comandos somem na hora. Os eventos continuam nas notas, e os alarmes deles continuam tocando se Timers estiver ligado."
  - `tracking`: "Conta o tempo de uma tarefa e mostra quanto foi gasto por dia, semana e mês."; "Cronômetro na lista de tarefas" com o atalho, "Vista Relatório", "Cronômetro na barra de status". Ao desligar: "O cronômetro, o relatório e os comandos somem na hora. As sessões gravadas continuam no vault."
  - `timers`: "Pomodoro, contagens, cronômetro avulso e alarmes, com aviso do sistema."; "Painel Timers", "Alarmes na barra de status", "Itens no menu da bandeja". Ao desligar: "O pomodoro para e a sessão é gravada. Nenhum alarme toca enquanto estiver desligado; ao religar, os que passaram aparecem como perdidos."
- [ ] **Passo 3: relações** ("Com outros plugins", abaixo do primeiro cartão): ícone, nome, frase e "ligado" ou "desligado".

| De | Outro | Frase |
|---|---|---|
| `tasks` | `tracking` | Precisa de Tarefas e desliga junto com ela |
| `tasks` | `calendar` | Mostra as tarefas com data |
| `tasks` | `graph` | Mostra as tarefas no mapa |
| `graph` | `tasks` | O modo Tarefas do mapa |
| `calendar` | `tasks` | As tarefas com data aparecem no dia |
| `calendar` | `tracking` | O painel do dia lista o tempo gravado |
| `tracking` | `tasks` | Sem Tarefas, ele não funciona |
| `timers` | `tasks` | O pomodoro pode ser ligado a uma tarefa |
| `timers` | `tracking` | O relatório mostra os focos do pomodoro |

- [ ] **Passo 4:** a linha de Tempo por tarefa mostra a etiqueta "precisa de Tarefas" antes do interruptor: 20 px de altura, 8 px dos lados, 12 px, fundo `accent`, `secondary_foreground`.
- [ ] **Passo 5: testes:** a lista tem onze, nos dois grupos e na ordem; a etiqueta só aparece em quem precisa; "ligado" muda quando o outro muda; `every_plugin_has_its_texts` cobre as relações.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`.
**Commit:** `Plugins page shows groups and relations`

### Tarefa 7: perguntas e aviso ao ligar

**Arquivos**
- Mudar: `crates/scriba-shell/src/{settings_page/plugins,workspace/dialogs}.rs`, `workspace/disabled_file.rs`, `locales`, testes

- [ ] **Passo 1: desligar.** O interruptor pergunta quando há `question` ou `needed_by`. Uma pergunta só:
  - Outro precisa dele: "Desligar Tarefas?", "Tempo por tarefa não funciona sem Tarefas e será desligado junto. Suas notas e os registros de tempo continuam no vault.", botões "Cancelar" e "Desligar os dois".
  - Cronômetro correndo: a pergunta de `tracking`. Se quem sai é Tarefas, ganha a frase "Tempo por tarefa será desligado junto."
  - Nenhum dos dois casos: desliga sem perguntar.
- [ ] **Passo 2: ligar.** Quem precisa de outro desligado liga os dois, sem perguntar, e mostra um aviso com o ícone `Blocks`: "Tempo por tarefa ligado" e "Ele precisa do plugin Tarefas, que foi ligado junto."
- [ ] **Passo 3: o desenho** é o do canvas: diálogo com canto de 10 px, fundo `popover`, 20 px de margem, título 17 px semibold, texto 14 px com entrelinha 1,55. Use o diálogo de confirmação que já existe, se ele tiver essas medidas.
- [ ] **Passo 4: testes** dos três caminhos de desligar, com Cancelar não mudando nada, e do aviso.

**Rodar:** `T-shell`, `T-app shell`.
**Commit:** `Turning a plugin off asks when others depend on it`

---

## Parte 4 — Crates

Cada uma é `git mv` mais importações e visibilidade, como as Tarefas 9 e 10 da 0.2.3. O crate leva a sua parte dos `locales`, a sua entrada em `USES` sai de `boundaries_tests.rs` (o compilador passa a garantir) e os testes de unidade vão com o código. Os testes de `scriba-app/tests/views` ficam onde estão. O número total de testes não cai.

### Tarefa 8a: crate `scriba-plugin-tasks`

- [ ] `views/{edit,task_facts,task_blocks,task_request}.rs` e `views/task_panel/` para `crates/plugins/tasks/src/`. Depende de `scriba-shell`, `scriba-features` e `scriba-core`.

**Arquivos:** `Cargo.toml`, `Cargo.lock`, `crates/plugins/tasks/`, `crates/scriba-app/`, `crates/scriba-core/src/boundaries_tests.rs`.
**Rodar:** `T-core`, `cargo test -p scriba-plugin-tasks`, `T-app views`, `T-app shell`, `T-app locales`.
**Commit:** `Tasks become a crate`

### Tarefa 8b: crate `scriba-plugin-graph`

- [ ] `views/graph/`, `views/graph_model/` e `views/graph_raster.rs` para `crates/plugins/graph/src/`. Depende também de `scriba-plugin-tasks`.

**Arquivos:** os mesmos, em `crates/plugins/graph/`.
**Rodar:** `T-core`, `cargo test -p scriba-plugin-graph`, `T-app views`, `T-app shell`, `T-app locales`.
**Commit:** `Graph becomes a crate`

### Tarefa 8c: crate `scriba-plugin-tracking`

- [ ] `views/{tracking,tracking_indicator,tracking_task_action,unfinished,report_sessions,report_view}.rs` e `views/report_view/` para `crates/plugins/tracking/src/`. Depende também de `scriba-plugin-tasks`.

**Arquivos:** os mesmos, em `crates/plugins/tracking/`.
**Rodar:** `T-core`, `cargo test -p scriba-plugin-tracking`, `T-app views`, `T-app shell`, `T-app locales`.
**Commit:** `Time tracking becomes a crate`

### Tarefa 8d: crate `scriba-plugin-calendar`

- [ ] `views/calendar/`, `views/calendar_model.rs`, `views/event_dialog/` e `views/event_facts.rs` para `crates/plugins/calendar/src/`. Depende também de `tasks` e `tracking`.

**Arquivos:** os mesmos, em `crates/plugins/calendar/`.
**Rodar:** `T-core`, `cargo test -p scriba-plugin-calendar`, `T-app views`, `T-app shell`, `T-app locales`.
**Commit:** `Calendar becomes a crate`

### Tarefa 8e: crate `scriba-plugin-timers`

- [ ] `views/{timers,alarms,alarm_notice}.rs` e `views/timers_panel/` para `crates/plugins/timers/src/`. Depende também de `tasks`, `tracking` e `calendar`.

**Arquivos:** os mesmos, em `crates/plugins/timers/`.
**Rodar:** `T-core`, `cargo test -p scriba-plugin-timers`, `T-app views`, `T-app shell`, `T-app locales`.
**Commit:** `Timers become a crate`

---

## Tarefa 9: fechamento

- [ ] **Código:** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`.
- [ ] **GP1 a GP4**, com os onze.
- [ ] **Telas (GP6):** um agente que não escreveu o código compara com a 0.2.3, com tudo ligado, nos dois temas, e as telas novas com o canvas.
- [ ] **Desempenho (GP5):** vault de 10 mil notas, em release, com os onze ligados e com os onze desligados.
- [ ] **Revisão (G7):** `/code-review` sobre o que mudou desde a 0.2.3.
- [ ] **Documentos:** Spec, README, `plano-plugins.md`.
- [ ] **Versão:** `0.2.4`, commit `Version 0.2.4`, push, CI verde, tag `v0.2.4`.

## 5. Riscos

| Risco | O que fazer |
|---|---|
| Desligar no meio de algo que corre perde tempo contado | `off` grava antes de soltar; teste com sessão de tarefa e com pomodoro |
| Relês de 10 mil notas a cada chave mexida | Só quando o conjunto de leitores muda, e fora da thread da interface |
| Uma vista aberta de um plugin usa outro que saiu | GP4 com a vista aberta, não só com a janela nova |
| O estado dos timers é regravado vazio | Voltar ao vazio não grava; teste lê o arquivo depois de desligar |

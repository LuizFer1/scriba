# Scriba 0.2.5 — Base limpa e primeira abertura: plano de implementação

> **Para quem executa:** use o workflow `scriba-versao`, uma tarefa por vez. Os passos usam caixas (`- [ ]`).

**Objetivo:** Diárias e modelos, Exportar e Agentes de IA viram plugins. Com isso, a base é só notas. Quem instala o Scriba pela primeira vez escolhe com o que começar.

**Arquitetura:** a mesma da 0.2.3 e da 0.2.4. Diárias e Exportar vão para o crate `scriba-plugin-notes`. Agentes fica no `scriba-app`, junto do `scriba mcp`, que roda sem janela.

**De onde vem:** [plano de plugins](plano-plugins.md), §4 e §6 (0.2.5). Valem as regras do [plano da 0.2.4](plano-0.2.4.md), §1.

> **O que foi conferido.** O plano foi escrito lendo o código da 0.2.2 e o canvas. As assinaturas não foram compiladas: se o código discordar, vale o código, e a diferença é anotada no commit.

---

## 1. Decisões

1. **Só pergunta a quem nunca abriu o Scriba.** Sem `settings.json`, as configurações nascem com `choose_plugins: true`. Um arquivo que já existe, mesmo ilegível, não pergunta nada: a chave ausente vale falso, e plugin ausente em `plugins` vale ligado. Por isso quem atualiza abre igual a antes, sem migração a rodar.
2. **A pergunta espera a vez.** Se a primeira abertura é para um arquivo ou um pedido (abrir um `.md` pelo sistema, `scriba open`), o Scriba atende o pedido com tudo ligado. A pergunta aparece na próxima abertura sem pedido e sem vault.
3. **Fechar sem escolher** não grava escolha: pergunta de novo na próxima vez.
4. **`scriba mcp` com Agentes desligado** escreve "O plugin Agentes de IA está desligado nas configurações do Scriba." no erro padrão e sai com código 1. Desligado com o servidor no ar, todo vault passa a responder como sem acesso.
5. **Nada é apagado.** O acesso já dado a cada vault e as opções de Diárias e de Exportar ficam guardados.

## 2. Mapa

| # | Tarefa | Tipo |
|---|---|---|
| 1 | A base para de citar comandos de plugins | refatoração |
| 2 | Diárias e modelos | comportamento |
| 3 | Exportar | comportamento |
| 4 | Agentes de IA | comportamento |
| 5a | Diárias e Exportar no crate `scriba-plugin-notes` | só move |
| 5b | O fim de `waiting` | só move |
| 6 | A página Plugins completa | tela, do canvas |
| 6b | Texto dos botões em 14 px | tela, do canvas |
| 7a | Primeira abertura: o que decide e o que grava | comportamento |
| 7b | Primeira abertura: a tela de escolha | tela, do canvas |
| 7c | Primeira abertura: um a um | tela, do canvas |
| 8 | Guia de plugins oficiais | documento |
| 9 | Fechamento | feita à parte |

---

### Tarefa 1: a base para de citar comandos de plugins

**Arquivos**
- Mudar: `crates/scriba-shell/src/commands/mod.rs`, `workspace/{palette,empty_pane,pane_header}.rs`, `settings_page/keyboard_view.rs`, os comandos de `daily` e `export` no `scriba-app`, testes

- [ ] **Passo 1: modo avulso.** `Command` ganha `standalone: bool`, falso em `note.daily` e `view.toggle_right_sidebar`. `STANDALONE_HIDDEN` some de `palette.rs`.
- [ ] **Passo 2: painel vazio.** `empty_pane.rs` só mostra a linha da nota do dia se o comando existe. A constante `DAILY` some: o comando que quer aparecer ali diz isso no registro (`on_empty_pane: bool`), e a ordem continua a de hoje.
- [ ] **Passo 3: menu da aba.** `pane_header.rs` deixa de listar os comandos de exportação pelo nome. Um comando pode dizer que entra no menu da nota (`in_note_menu: bool`), e o menu os põe onde estão hoje.
- [ ] **Passo 4: página Atalhos.** `group_of` usa um grupo dito pelo comando quando ele difere do da área: `view.search` e `note.daily` vão para Editor. A lista de áreas de plugins sai de `GROUPS` se der para derivar do registro; se não der, fica, com o motivo no commit.
- [ ] **Passo 5: teste** em `boundaries_tests.rs`: nenhum fonte do `scriba-shell` contém, fora de testes, um id de comando registrado por um plugin. A lista de ids sai dos fontes dos plugins.
- [ ] Com tudo ligado, a paleta, o painel vazio, o menu e a página Atalhos ficam iguais.

**Rodar:** `T-core`, `T-shell`, `T-app shell`.
**Commit:** `The shell stops naming plugin commands`

### Tarefa 2: Diárias e modelos

**Arquivos**
- Mudar: `crates/scriba-app/src/views/{mod,daily/mod}.rs`, quem oferece a nota do dia (`task_panel/empty.rs`, `calendar/day_panel.rs`, agora nos crates deles), `crates/scriba-mcp/src/tools/{mod,tasks}.rs`, testes

- [ ] **Passo 1:** `daily` vira `Plugin`: comandos `note.daily` e `template.insert`, página de configurações, nota padrão dos pedidos de fora.
- [ ] **Passo 2: sem Diárias.** O painel vazio e o de Tarefas não oferecem a nota do dia. O painel do dia do Calendário não mostra a seção da nota do dia. `scriba task add` sem `--note` mostra a frase da 0.2.4 e não grava. `daily_note` sai da lista do MCP, e `add_task` sem nota responde que falta dizer a nota.
- [ ] **Passo 3: testes.** GP3 na tabela de `each_plugin_leaves_and_comes_back`, com a página de configurações. GP4: Tarefas sem Diárias e Calendário sem Diárias.

**Rodar:** `T-app shell`, `T-app views`, `T-mcp`.
**Commit:** `Daily notes turn on and off`

### Tarefa 3: Exportar

**Arquivos**
- Mudar: `crates/scriba-app/src/views/{mod,export/mod}.rs`, testes

- [ ] **Passo 1:** `export` vira `Plugin`: os dois comandos, que saem da paleta, dos atalhos e do menu da nota.
- [ ] **Passo 2:** um diálogo de exportação aberto quando o plugin sai termina o que está fazendo. Nenhum arquivo fica pela metade.
- [ ] **Passo 3: testes.** GP3 na tabela, com o menu da nota.

**Rodar:** `T-app shell`.
**Commit:** `Export turns on and off`

### Tarefa 4: Agentes de IA

**Arquivos**
- Mudar: `crates/scriba-app/src/{main,mcp_host,views/agents,views/mod}.rs`, `locales`, testes

- [ ] **Passo 1:** `agents` vira `Plugin`: a linha "Acesso de agentes" em Arquivos.
- [ ] **Passo 2:** `mcp()` lê as configurações antes de servir (decisão 4). `AppHost::access` devolve `Off` com o plugin desligado. `plugin_on` já existe desde a 0.2.4.
- [ ] **Passo 3: testes.** O processo sai com código 1 e a frase no erro padrão, sem escrever na saída padrão, que é do protocolo. Com o servidor no ar, desligar faz `read_note` responder sem acesso. GP3 para a linha de configurações.

**Rodar:** `T-mcp`, `cargo test -p scriba-app`.
**Commit:** `Agents turn on and off`

### Tarefa 5a: Diárias e Exportar no crate `scriba-plugin-notes`

- [ ] `git mv` de `views/daily/` e `views/export/` para `crates/plugins/notes/src/`, com os textos deles. `scriba-plugin-notes` passa a depender de `scriba-features`. `cargo tree -p scriba-shell` continua sem nenhum plugin (GP1). O número total de testes não cai.

**Arquivos:** `Cargo.lock`, `crates/plugins/notes/`, `crates/scriba-app/`, `crates/scriba-core/src/boundaries_tests.rs`.
**Rodar:** `T-core`, `cargo test -p scriba-plugin-notes`, `T-app shell`, `T-app locales`.
**Commit:** `Daily notes and export move to the notes crate`

### Tarefa 5b: o fim de `waiting`

- [ ] `waiting` e o dono `BASE` em `scriba-app` somem, com tudo o que sobrou em `views/mod.rs` só para ele. `scriba-app` fica com `main.rs`, `cli.rs`, `mcp_host.rs`, `views/agents.rs`, a lista de plugins e `lib.rs`. Reexportações que ninguém usa mais somem (R1).
- [ ] `boundaries_tests.rs`: a tabela de donos encolhe para o que ainda não é garantido por crate.

**Arquivos:** `crates/scriba-app/src/`, `crates/scriba-core/src/boundaries_tests.rs`, testes.
**Rodar:** `T-core`, `cargo test -p scriba-app`.
**Commit:** `The executable only lists plugins`

### Tarefa 6: a página Plugins completa

Artboard `Main` do canvas: https://claude.ai/artifact/UbMCgrd1egzxzHdsXSLUs2.

- [ ] **Passo 1:** grupo "Para fora do Scriba", com Exportar e Agentes de IA. Diárias entra em "Notas", depois de Links de saída.
- [ ] **Passo 2: textos.**

| Id | Ícone | Resumo |
|---|---|---|
| `daily` | `NotebookText` | A nota do dia e os modelos de nota |
| `export` | `FileDown` | A nota em HTML ou PDF |
| `agents` | `Bot` | Servidor MCP, com acesso escolhido por vault |

  - `daily`: "Uma nota por dia, criada a partir de um modelo, e modelos para inserir em qualquer nota."; traz "Comando Nota de hoje" com o atalho, "Comando Inserir modelo", "Página Diárias e modelos nas configurações". Ao desligar: "Os comandos e a página somem na hora. As notas diárias e os modelos continuam no vault, e as opções ficam guardadas."
  - `export`: "Salva a nota aberta como HTML ou PDF, com imagens e blocos."; traz os dois comandos. Ao desligar: "Os comandos somem da paleta e do menu da nota. As opções ficam guardadas."
  - `agents`: "Deixa um agente de IA ler ou alterar notas pelo `scriba mcp`. O acesso é escolhido vault a vault e começa desligado."; traz "Servidor `scriba mcp`" e "Acesso de agentes, em Arquivos". Ao desligar: "O servidor para de atender. O acesso escolhido em cada vault fica guardado."
- [ ] **Passo 3: relações.** `tasks` e `daily`: "Uma tarefa sem nota vai para a nota do dia". `calendar` e `daily`: "O painel do dia mostra a nota do dia". `agents` e `tasks`: "As ferramentas de tarefa do MCP". `agents` e `daily`: "A ferramenta da nota do dia". A frase aparece nos dois lados, do ponto de vista de cada um.
- [ ] **Passo 4: testes:** 14 plugins, em três grupos, na ordem do canvas; "14 de 14 ligados".

**Arquivos:** `crates/scriba-shell/src/{plugins,settings_page/plugins}.rs`, os `Plugin`, `locales`, testes.
**Rodar:** `T-shell`, `T-app shell`, `T-app locales`.
**Commit:** `Plugins page lists the fourteen`

### Tarefa 6b: texto dos botões em 14 px

A revisão visual da 0.2.4 mediu o texto dos botões em cerca de 13 px; o canvas pede 14. O código já passa `TEXT_BODY` ao `Button`, mas o kit aplica o tamanho dele por dentro, no rótulo.

- [ ] **Passo 1:** uma peça comum em `views/header.rs` com o rótulo já em `TEXT_BODY`, usada por `sized`, `text_button`, `action_button`, `question_button` e pelos botões que repetem a mesma conta (`disabled_file.rs`). O nome lido pelo leitor de tela continua o do rótulo.
- [ ] **Passo 2:** a etiqueta "precisa de Tarefas" da página Plugins tem o mesmo fundo da linha selecionada e some nela. Na linha selecionada, ela usa o fundo do cartão.
- [ ] **Passo 3:** nenhum botão corta o texto nem quebra linha em pt-BR e em inglês, na janela mínima.

**Arquivos:** `crates/scriba-shell/src/{views/header,workspace/dialogs,workspace/disabled_file,settings_page/parts,settings_page/plugins}.rs` e quem repete a conta.
**Rodar:** `T-shell`, `T-app shell`, `T-app views`.
**Commit:** `Button text is 14 px, as drawn`

### Tarefa 7a: primeira abertura: o que decide e o que grava

**Arquivos**
- Mudar: `crates/scriba-shell/src/{plugins,app}.rs`, `settings/{mod,tests}.rs`, os 14 `Plugin`
- Criar: `crates/scriba-shell/src/settings/fixtures/settings-0.2.1.json`

- [ ] **Passo 1:** `Settings` ganha `choose_plugins: bool`, falso por padrão e omitido do arquivo quando falso. `Settings::load` devolve `true` só quando o arquivo **não existe**. `read` (o do MCP) não muda.
- [ ] **Passo 2:** `Plugin` ganha `profile: Profile` (`Notes` ou `Full`), da tabela do plano geral, §3. `Notes`: `search`, `tags`, `backlinks`, `outline`, `outgoing`, `daily`, `export`. Os outros são `Full`.
- [ ] **Passo 3:** `plugins::choose(cx, on: &BTreeMap<String, bool>)` grava ligado ou desligado para **cada** plugin, respeita `needs` e põe `choose_plugins` em falso, tudo numa gravação só. `plugins::profile(cx, full: bool)` devolve o mapa de cada escolha.
- [ ] **Passo 4: testes.**
  - Pasta vazia: pergunta. `settings.json` da 0.2.1 (o arquivo real, sem caminhos pessoais): não pergunta, tudo ligado, e gravar de novo mantém todas as chaves dele.
  - Arquivo ilegível: não pergunta.
  - "Só notas": sete ligados e sete desligados no arquivo.
  - Um pedido de abrir arquivo na primeira vez: `choose_plugins` continua verdadeiro depois de gravar.

**Rodar:** `T-shell`, `cargo test -p scriba-shell --lib settings`, `T-app shell`.
**Commit:** `A fresh install knows it has not chosen yet`

### Tarefa 7b: primeira abertura: a tela de escolha

Artboard `Primeira-abertura`.

**Arquivos**
- Criar: `crates/scriba-shell/src/workspace/first_run/{mod,choice}.rs`
- Mudar: `crates/scriba-shell/src/workspace/{render,mod,welcome}.rs`, `theme/metrics.rs`, `locales`, testes

- [ ] **Passo 1:** sem vault e com `choose_plugins`, a janela mostra esta tela no lugar da de boas-vindas, com a mesma barra de título e a mesma barra de baixo ("Scriba {versão}").
- [ ] **Passo 2: o desenho.** Coluna de 1040 px, centrada, a 96 px do topo.
  - Ícone de 56 px, 20 px, e: "Como você quer começar?", 28/34 px semibold; "Dá para ligar e desligar cada parte depois, em Configurações, Plugins.", 16 px, `secondary_foreground`; 4 px entre os dois.
  - 36 px abaixo, dois cartões lado a lado com 24 px entre eles: canto de 10 px, fundo `sidebar`, borda de 1 px (`input`); o escolhido tem borda de 2 px na cor de destaque, sem mudar de tamanho.
  - Em cada cartão, uma miniatura de 216 px de altura feita de retângulos e ícones, sem texto para leitor de tela, com as medidas do canvas (`mini`, `tk` e `right` em `Primeira-abertura`), e abaixo dela, com 18 px em cima, 20 px dos lados e embaixo: um botão de rádio de 18 px, 14 px, e: título 17/20 px semibold; frase 14 px, entrelinha 1,5, `secondary_foreground`; lista 13 px, entrelinha 1,55, `muted_foreground`; 6 px entre eles.
  - "Só notas": "Escrever, ligar e achar notas em Markdown." e "Busca, tags, backlinks, estrutura, links de saída, nota do dia e modelos, exportar".
  - "Notas, tarefas e tempo": "Tudo de “Só notas”, mais prazos, agenda e relógio." e "Tarefas, calendário e eventos, tempo por tarefa, timers, grafo, bases, agentes de IA". Vem escolhido.
  - 32 px abaixo, o botão cheio "Continuar", 40 px de altura, 20 px, e o link "Escolher um a um", 14 px.
- [ ] **Passo 3: teclado.** Setas trocam a escolha, Enter continua, Tab passa por cartões, botão e link.
- [ ] **Passo 4:** "Continuar" chama `plugins::choose` e mostra a tela de boas-vindas. Numa janela estreita, os cartões ficam um embaixo do outro e a tela rola.
- [ ] **Passo 5: testes:** aparece uma vez; Continuar com "Só notas" deixa o trilho só com arquivos, busca, tags e configurações depois de abrir um vault; as setas e o Enter.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`.
**Commit:** `The first opening asks how to start`

### Tarefa 7c: primeira abertura: um a um

Artboard `Primeira-abertura-um-a-um`.

**Arquivos**
- Criar: `crates/scriba-shell/src/workspace/first_run/one_by_one.rs`
- Mudar: `first_run/mod.rs`, `settings_page/plugins.rs` (a linha do plugin passa a ser uma peça comum), `locales`, testes

- [ ] **Passo 1: o desenho.** "Escolha um a um", 28/34 px semibold; "Escrever notas e ligar uma à outra já vem com o Scriba. O resto é com você.", 16 px; à direita, "{on} de {total} ligados", 14 px, `muted_foreground`. 16 px abaixo, duas colunas com 24 px entre elas: "Notas" à esquerda; "Tarefas e tempo" e "Para fora do Scriba" à direita. As linhas são as da página Plugins, com a etiqueta "precisa de Tarefas". 32 px abaixo, "Continuar" e "Voltar".
- [ ] **Passo 2:** começa com a escolha marcada na tela anterior. Mudar um interruptor só muda o rascunho; "Continuar" grava. Ligar Tempo por tarefa liga Tarefas, e desligar Tarefas desliga Tempo por tarefa, sem perguntar, porque nada está em uso.
- [ ] **Passo 3:** "Voltar" volta sem gravar.
- [ ] **Passo 4: testes** dos três passos.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`.
**Commit:** `The first opening can choose plugin by plugin`

### Tarefa 8: guia de plugins oficiais

- [ ] `docs/plugins-oficiais.md`: como criar um plugin nativo, do crate à página, com o Grafo como exemplo: o crate e as dependências permitidas; `Plugin` campo a campo; o que dá para registrar e onde; textos; `needs` e `with`; o que acontece ao desligar; os testes GP3 e GP4. Todo trecho de código vem do repositório, com o caminho do arquivo. Até 200 linhas.

**Arquivos:** `docs/plugins-oficiais.md`.
**Rodar:** nada compila; conferir que cada caminho e nome citado existe.
**Commit:** `Guide for official plugins`

---

## Tarefa 9: fechamento

- [ ] **Código:** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`.
- [ ] **GP1 a GP5**, com os 14.
- [ ] **Telas (GP6):** as de sempre contra a 0.2.4, com tudo ligado; a primeira abertura contra o canvas, nos dois temas e numa janela de 1100 x 720; e o Scriba em "Só notas".
- [ ] **Atualização:** abrir a 0.2.5 com a pasta de configuração copiada de uma 0.2.1: igual a antes.
- [ ] **Revisão (G7):** `/code-review` sobre o que mudou desde a 0.2.4.
- [ ] **Documentos (§8 do plano geral):** Spec e README, com capturas novas onde a tela mudou.
- [ ] **Versão:** `0.2.5`, push, CI verde, PR para a `main`, tag `v0.2.5` depois do merge.

## 3. Riscos

| Risco | O que fazer |
|---|---|
| Quem já usa vê a pergunta e perde plugins | A pergunta exige que o arquivo não exista; teste com o arquivo real da 0.2.1 |
| Outra parte grava o `settings.json` antes da pergunta | A chave `choose_plugins` vai junto, então a pergunta continua valendo |
| `scriba mcp` de quem já usa para de funcionar | Plugin ausente vale ligado |

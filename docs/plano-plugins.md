# Scriba — Plano de plugins: 0.2.2 a 1.0.0

> **Status:** aprovado pelo usuário em 2026-12-22, com a ordem das versões revista por ele. Da 0.2.2 à 0.2.12, tudo foi lançado. Falta a comunidade, que este plano chamava de 0.3.0 e o usuário renumerou para **1.0.0** em 2026-12-29.
> **Escrito em:** 2026-12-22, sobre a branch `v0.1-scaffold` no commit `f34a16c` (versão 0.2.1).
> **Escopo:** separar o Scriba em uma base de notas e plugins oficiais, criar quatro plugins novos (Mermaid, Notas de áudio, Git, Excalidraw) e abrir para plugins da comunidade.
> **Como foi feito:** leitura do código, do Spec e do plano anterior, e consulta aos crates candidatos no crates.io. Nada foi compilado nem medido. O que não pôde ser conferido está marcado como **a verificar**.

## 1. Visão geral

São quatro trabalhos com riscos diferentes, nesta ordem:

| Bloco | Versões | O que entrega | Risco |
|---|---|---|---|
| A. Modularizar | 0.2.2 a 0.2.5 | O que já existe vira plugin oficial, que liga e desliga | Médio: muito código muda de lugar |
| B. Plugins oficiais novos | 0.2.6, 0.2.7, 0.2.8 | Mermaid, Notas de áudio, Git | Baixo a médio |
| C. Excalidraw | 0.2.9, **baixa prioridade** | Quadro de desenho nativo | Alto: é um editor gráfico inteiro |
| D. Comunidade, por último | 1.0.0 | Plugins de terceiros em WASM isolado, com catálogo | Alto: tecnologia nova no projeto |

O bloco A vem primeiro porque os outros dependem dele. O Excalidraw só começa com o resto fechado, e outro plugin oficial pode passar na frente dele.

## 2. Decisões

### 2.1 Tomadas pelo usuário em 2026-12-22

| # | Decisão |
|---|---|
| PL1 | A base do Scriba é nota e edição de `.md`. Todo o resto é plugin. |
| PL2 | Plugins da comunidade rodam em **WASM isolado**, com permissões. Não há webview. |
| PL3 | O Excalidraw entra como **quadro nativo** em GPUI, que lê e grava o formato `.excalidraw`. |
| PL4 | Quem instala pela primeira vez **escolhe na primeira abertura** entre só notas e notas com tarefas, tempo e calendário. Quem já usa o Scriba continua com tudo ligado. |
| PL5 | Sincronização por Git entra como plugin oficial. Gráficos de dados na nota, LaTeX e Kanban ficam de fora por enquanto. |
| PL8 | Ligar e desligar um plugin vale na hora, sem reiniciar. |
| PL15 | Os plugins da comunidade saem na 1.0.0, que é a última versão deste plano (decidido em 2026-12-26, com o número 0.3.0; renumerada em 2026-12-29). O Excalidraw tem baixa prioridade. |
| PL16 | O Grafo é um plugin próprio. O relatório de tempo, com os gráficos, fica no plugin Tempo por tarefa. |

A PL2 e a PL3 mantêm a promessa do README de "sem navegador embutido".

### 2.2 Propostas deste plano

Apresentadas em 2026-12-22, sem objeção do usuário.

| # | Proposta | Motivo |
|---|---|---|
| PL6 | **Dois níveis de plugin.** Os oficiais são Rust nativo, compilados dentro do executável, com acesso à interface inteira. Os da comunidade são WASM, com uma interface menor. | Uma tela como o Calendário precisa do GPUI, e o GPUI não atravessa a fronteira do WASM |
| PL7 | Desligar um plugin oficial o tira da interface, mas não do executável. Nada do vault é apagado. | Um executável só mantém o instalador e o atualizador atuais |
| PL9 | Ligado ou desligado é uma escolha do aplicativo, não de cada vault. | Mais simples; dá para acrescentar por vault depois |
| PL10 | Um plugin oficial novo chega desligado a quem já usa o Scriba e aparece como "Novo" na página de plugins. | Uma atualização não muda a interface sem pedido |
| PL11 | O índice (links, tags, texto) fica na base. Os painéis que o mostram viram plugin. | Renomear uma nota atualiza os links e precisa do índice |
| PL12 | A caixa `- [ ]` simples fica na base. Prazo, prioridade, recorrência e os chips vão para o plugin Tarefas. | A caixa é Markdown; o resto é gestão de tarefas |
| PL13 | Os plugins da comunidade ficam na pasta de configuração do usuário, fora do vault. | Um vault sincronizado ou recebido de alguém não pode trazer código junto |
| PL14 | Cada versão sai como release estável, com CI verde, como na P1 do plano anterior. A 0.2.5, a 0.2.9 e a 1.0.0 saem por PR para a `main`. | Mantém o fluxo atual |

### 2.3 Caminhos descartados

- **Tudo em WASM, inclusive os oficiais.** Uma regra só para todos, mas obrigaria a reescrever cerca de 19 mil linhas de telas numa interface mais limitada.
- **Recursos do Cargo (`features`).** Separa na compilação, mas o usuário não consegue ligar nem desligar nada.
- **Bibliotecas dinâmicas (`.dll` e `.so`).** O Rust não tem ABI estável, e um plugin com defeito derrubaria o app.
- **Webview com JavaScript.** Descartado pela PL2. O `gpui-webview` 1.1.0 não funciona em Wayland e, no Windows, cobre os menus e diálogos do app.

## 3. O que fica na base e o que vira plugin

**Base, sempre ligada**

- Vault, árvore de arquivos, abas, painéis divididos e sessão.
- Editor `.md`: Live, Leitura, propriedades, callouts, dobras, imagens e embeds de nota.
- Links `[[...]]`, com autocompletar, prévia e atualização ao renomear.
- Índice, busca por nome, paleta de comandos e atalhos.
- Configurações, tema, idioma, atualização e a linha de comando `open` e `new`.
- O gerenciador de plugins.

**Plugins oficiais que já existem**

| Id | Plugin | O que leva | Precisa de | Usa, se ligado | Perfil |
|---|---|---|---|---|---|
| `search` | Busca | painel de busca, blocos `query` | – | – | notas |
| `tags` | Tags | árvore de tags | – | – | notas |
| `backlinks` | Backlinks | painel e contagem na barra de status | – | – | notas |
| `outline` | Estrutura | painel com os títulos | – | – | notas |
| `outgoing` | Links de saída | painel | – | – | notas |
| `daily` | Diárias e modelos | nota do dia, templates, página de configurações | – | – | notas |
| `export` | Exportar | HTML e PDF | – | blocos de outros plugins | notas |
| `graph` | Grafo | mapa de notas, tags e tarefas | – | `tasks` | completo |
| `bases` | Bases | arquivos `.base` e blocos `base` | – | – | completo |
| `tasks` | Tarefas | painel, chips, recorrência, blocos `tasks`, `scriba task add` | – | `daily` | completo |
| `calendar` | Calendário e eventos | mês, semana, dia, eventos | – | `tasks`, `tracking` | completo |
| `tracking` | Tempo por tarefa | cronômetro na tarefa, relatório com gráficos | `tasks` | – | completo |
| `timers` | Timers | pomodoro, cronômetros, alarmes | – | `calendar`, `tasks`, `tracking` | completo |
| `agents` | Agentes de IA | servidor MCP e acesso por vault | – | ferramentas de outros plugins | completo |

- **Precisa de:** ligar este plugin liga o outro, e desligar o outro pede confirmação e desliga este.
- **Usa, se ligado:** funciona sozinho e ganha algo quando o outro está ligado. O Calendário sem Tarefas mostra só os eventos, e sem Tempo por tarefa o painel do dia não lista sessões. `scriba task add` sem Diárias exige o nome da nota, porque hoje o padrão é a nota do dia.
- **Perfil:** em qual das duas escolhas da primeira abertura o plugin já vem ligado. "Completo" inclui os de "notas".
- `agents` ligado não dá acesso a nenhum vault. O acesso continua desligado por padrão e escolhido vault a vault (D53).

**Plugins oficiais novos:** `mermaid` (0.2.6), `audio` (0.2.7), `git` (0.2.8) e `draw` (0.2.9).

## 4. Arquitetura

### 4.1 Crates

```
crates/
  scriba-core/        base sem interface: vault, links, índice, preview, busca
  scriba-features/    lógica dos plugins, sem GPUI: tarefas, tempo, grafo, bases, exportação
  scriba-shell/       janela, editor, configurações e o contrato de plugin
  scriba-mcp/         protocolo e ferramentas, sem GPUI
  plugins/
    notes/            busca, tags, backlinks, estrutura, links de saída, diárias, exportar
    tasks/  tracking/  calendar/  timers/  graph/  bases/
    community/        executa os plugins WASM (1.0.0)
    mermaid/  audio/  git/  draw/        (0.2.6 em diante)
  scriba-app/         o executável: a lista de plugins, a linha de comando e o plugin agents
```

As dependências só andam num sentido:

```mermaid
flowchart TD
  app[scriba-app] --> plugins[plugins/*]
  app --> mcp[scriba-mcp]
  plugins --> shell[scriba-shell]
  plugins --> features[scriba-features]
  mcp --> features
  shell --> core[scriba-core]
  features --> core
```

- O `scriba-shell` não conhece nenhum plugin nem o `scriba-features`. Se alguém tentar, o compilador recusa. É isso que mantém a modularização de pé com o tempo.
- A lógica fica num crate sem GPUI para `cargo test -p scriba-features` continuar rápido e para o MCP não carregar a interface. Isso pesa nesta máquina, que reinicia sob builds grandes.
- Os sete plugins pequenos dividem um crate. Um crate para cada um só aumentaria o tempo de ligação dos testes.

Entre plugins, a ordem também é fixa e sem ciclos. `tracking`, `calendar` e `graph` podem usar `tasks`. `calendar` também pode usar `tracking`. `timers` pode usar `tasks`, `tracking` e `calendar`. `tasks` não conhece nenhum deles e só usa as notas diárias, pela lógica que está no `scriba-features`.

### 4.2 O contrato

```rust
pub struct Plugin {
    pub id: &'static str,
    pub title_key: &'static str,
    pub summary_key: &'static str,
    pub icon: IconName,
    pub needs: &'static [&'static str],
    pub uses: &'static [&'static str],
    /// Em qual escolha da primeira abertura já vem ligado; `New` chega desligado.
    pub profile: Profile,
    pub locales: Locales,
    pub register: fn(&mut Registrar),
    /// Só para quem tem algo a encerrar: um cronômetro correndo, uma gravação.
    pub deactivate: Option<fn(&mut App)>,
}
```

O `register` recebe um `Registrar`, por onde o plugin entrega tudo o que acrescenta. Cada item fica marcado com o dono, e quem lê os registros pula os donos desligados. Nada é apagado nem registrado de novo ao ligar e desligar, então a ordem dos comandos, do trilho e das abas não depende da ordem em que a pessoa mexeu nas chaves. O que a janela já montou (vistas, blocos, abas de arquivo) ela desfaz ou refaz quando vê a preferência mudar.

Consequências para o código:

- Um painel ou bloco desligado é solto da janela, e com ele as assinaturas que guardava. O que vive no aplicativo inteiro (serviços, relógio, avisos) para pelo `deactivate`, a partir da 0.2.4.
- O GPUI não desfaz um `cx.on_action` nem um atalho. Os atalhos usam a "geração" que já existe em `commands/shell`; as ações de timer e pomodoro passam a conferir se o plugin está ligado.

Os ids continuam `&'static str`. Os plugins da comunidade só são conhecidos em execução, mas o id deles pode ser guardado uma vez e viver até o fim do processo, o que dispensa trocar o tipo em todos os registros.

### 4.3 Pontos de extensão

| Ponto | Hoje | Quem usa |
|---|---|---|
| Vista (esquerda, direita, principal) | existe (`ViewSpec`) | quase todos |
| Comando e atalho | existe (`CommandRegistry`) | quase todos |
| Bloco de código | existe por editor (`CodeRenderer`); falta o registro geral e a versão para exportar | Tarefas, Busca, Bases, Mermaid, comunidade |
| Indicador na barra de status | existe (`StatusItem`), mas a barra também conhece `TaskPanel` e `Services` | Tarefas, Tempo, Timers, Backlinks, Áudio, Git |
| Item da bandeja | lista fixa (`TrayCommand`) | Tempo, Timers |
| Página de configurações | menu fixo (`MENU`) | Diárias, Timers, Git, Agentes |
| Tipo de arquivo (ícone, abrir, embutir) | `is_base()` escrito em 10 linhas de 5 arquivos do app e uma do core | Bases, Áudio, Excalidraw |
| Dados lidos das notas | `VaultScan` fixo em tarefas e eventos | Tarefas, Calendário, Timers |
| Ação na linha da tarefa | chamada direta a Timers e Tempo | Tempo, Timers |
| Campo na linha (`[due:: ...]`) | o preview conhece `FieldKey` | Tarefas |
| Aviso sobre a janela | `alarm_notice` fixo em `render.rs` | Timers |
| Pedido externo (`scriba task`, `scriba://task`) | `external.rs` chama `append_task` | Tarefas |

Os três últimos têm um usuário só, o que a R1 normalmente recusa. Entram porque sem eles a base continuaria conhecendo Tarefas e Alarmes.

**O MCP não é um ponto de extensão.** `scriba mcp` roda antes do GPUI, sem janela e sem `Registrar`. As ferramentas continuam no `scriba-mcp`, e o `Host` dele, que já lê o `settings.json`, passa a dizer quais plugins estão ligados. As ferramentas dos desligados não são listadas.

### 4.4 Configuração e dados

- `settings.json` ganha `"plugins": { "graph": false, ... }`, só com o que o usuário escolheu.
- Na primeira abertura depois da atualização, um `settings.json` sem essa chave recebe todos os plugins que já existiam como ligados (PL4).
- As opções de cada plugin ficam em `plugin_settings.<id>`. As chaves atuais, como `daily_folder` em `.scriba/config.json`, não mudam de lugar, para não quebrar vaults.
- Um arquivo cujo plugin está desligado continua na árvore e abre numa página que diz qual plugin o mostra, com o botão de ligar. Um bloco sem plugin aparece como código, como hoje.

### 4.5 Onde cada parte mora em cada versão

O `scriba-shell` só pode nascer quando nada nele depender de uma feature. Por isso todos os cortes ficam na 0.2.2, e o que ainda não virou plugin espera no `scriba-app`, já registrado pelo contrato, mas sem chave de ligar.

| Parte | 0.2.2 | 0.2.3 | 0.2.4 | 0.2.5 |
|---|---|---|---|---|
| Lógica das features | `scriba-features` | igual | igual | igual |
| Janela, editor, configurações | `scriba-app` | `scriba-shell` | igual | igual |
| Painéis laterais, Bases | `scriba-app` | **plugin** | igual | igual |
| Tarefas, Grafo, Tempo, Calendário, Timers | `scriba-app` | `scriba-app` | **plugin** | igual |
| Diárias, Exportar, Agentes | `scriba-app` | `scriba-app` | `scriba-app` | **plugin** |

O Grafo espera a 0.2.4 porque edita tarefas pelo módulo `edit`, que vai junto com Tarefas.

## 5. Portões

GP1 e GP2 valem a partir da 0.2.3.

Valem as regras R1 a R6, os portões G1 a G9 e V1 a V7 do [plano anterior](plano-v0.2.md) (§5), com o mesmo limite de um cargo por vez e 2 jobs. A mais:

| Portão | O que confere |
|---|---|
| GP1 | `cargo tree -p scriba-shell` não lista `scriba-features` nem crate de `plugins/`. Não compila nada |
| GP2 | Os testes do `scriba-shell` rodam com **zero** plugins: abrir vault, editar, renomear, salvar |
| GP3 | Cada plugin tem um teste que o desliga e religa com a janela aberta. Vistas, comandos, atalhos, indicadores e blocos somem e voltam, e os arquivos do vault ficam iguais byte a byte |
| GP4 | Cada relação "usa, se ligado" tem um teste com o outro plugin desligado |
| GP5 | Desempenho em release, contra as metas D40 e os números da 0.2.1, com tudo ligado e com tudo desligado |
| GP6 | Tela nova é desenhada no canvas e aprovada antes do código. Um agente que não escreveu o código compara a captura com o canvas |

## 6. Versões

### 0.2.2 — Cortar os nós

**Objetivo.** A base deixa de conhecer as features. Nada muda para quem usa.

**Detalhe.** As tarefas, na ordem, estão em [plano-0.2.2.md](plano-0.2.2.md). Um teste lê os fontes e conta as dependências a cortar: são 112 na 0.2.1.

**Preparação.** O workflow `scriba-versao` lê hoje só o `docs/plano-v0.2.md`; passa a receber o arquivo do plano como argumento.

**Cortes no core**

| Hoje | Passa a ser |
|---|---|
| `preview/display.rs`, `editor/render/mod.rs` e `editor/labels.rs` usam `tasks::FieldKey` | A base reconhece o campo genérico `[nome:: valor]`, e quem o entende registra a etiqueta |
| `links/blocks.rs` usa `tasks::new_id` | `new_id` vai para um módulo próprio da base |
| `frontmatter/types.rs` usa `time::events::When`, e `attachments.rs` usa `time::format_date` | Data e data com hora viram `scriba_core::dates` |
| `index/bases.rs` monta linhas de Bases | O índice expõe arquivos e metadados; o adaptador vai para o lado das Bases |

Fora das próprias features, são só esses os arquivos do core que dependem delas. Com isso, `tasks`, `time`, `graph`, `bases` e `export` (cerca de 12 mil linhas) vão para o `scriba-features` com `git mv`.

**Cortes na interface**

| Hoje | Passa a ser |
|---|---|
| Peças usadas por todos moram dentro de uma feature: `calendar::check_box`, `event_dialog::field_error`, `report_view::clip`, `timers_panel::text_button`, `alarms::when_label` | Módulo `ui/` comum |
| `Services` reúne leitura, rastreio, timers e alarmes | Cada feature guarda o seu serviço |
| `VaultScan` lê tarefas e eventos | A base lê cada nota **uma vez** e entrega o texto aos leitores registrados |
| `status_bar.rs` conhece `TaskPanel`, `Services` e três vistas | Tudo entra como indicador registrado |
| `TrayCommand` tem itens fixos de timer e pomodoro | Itens registrados |
| `task_panel` chama o rastreio e o diálogo de alarme | Ações de tarefa registradas por Tempo e Timers |
| `workspace/mod.rs` e `render.rs` tratam `alarm_notice` à parte | Aviso sobre a janela registrado |
| `workspace/tabs.rs` e `base_blocks.rs` usam `BaseView`; `is_base()` está em 10 linhas | Registro de tipos de arquivo |
| `query_blocks/` junta blocos `query` e `tasks`, e `export.rs` conhece os dois e as Bases | Registro de blocos, com desenho e exportação |
| `daily.rs`, `export.rs`, `export_dialog.rs`, `external.rs` e `external_dialog.rs` são métodos do `Workspace` | Funções que recebem o `Workspace`, porque outro crate não pode acrescentar métodos a ele. A parte de `open` e `new` do `external.rs` fica na base |
| `settings_page/vault.rs` usa `daily_path`, e `settings/export.rs` usa `ExportOptions` | Páginas e opções registradas por Diárias e Exportar |
| `editor/properties/fields.rs` usa `bases` | A função usada vai para o `frontmatter` |
| `sidebars.rs` faz `downcast` para os painéis de busca, backlinks e links de saída | Cada painel se registra sozinho |
| A página "Arquivos" das configurações chama a linha de acesso dos agentes | Linha registrada por Agentes |

**Testes.** Os atuais passam sem mudança de comportamento. Novos: campo genérico sem quem o entenda aparece como texto; o leitor de notas abre cada arquivo uma vez com dois leitores registrados.

**Pronto quando.** `scriba-core` compila sem as features, nenhuma feature importa outra em círculo, e capturas de todas as telas são iguais às da 0.2.1.

**Riscos.** É a versão com mais código movido. Os cortes entram um por commit, com os testes passando em cada um.

### 0.2.3 — O contrato e os primeiros plugins

**Objetivo.** Existe uma página de plugins, e os primeiros seis já ligam e desligam.

**Detalhe.** As tarefas, na ordem, estão em [plano-0.2.3.md](plano-0.2.3.md).

**Itens**

1. Crate `scriba-shell`, com o `Plugin`, o `Registrar` e a tabela de contribuições por dono (§4.2).
2. `scriba-app` vira o executável: monta a lista de plugins e a entrega ao shell.
3. Idiomas por plugin: cada um traz o seu JSON, e o arquivo único de 1.211 linhas é dividido.
4. Plugins extraídos: Bases, Busca, Tags, Backlinks, Estrutura, Links de saída.
5. Página **Plugins** nas configurações: lista com ícone, resumo, chave de ligar e o que cada um precisa ou usa.
6. `tests/shell` passa a rodar no `scriba-shell` sem plugins (GP2). Vão para o `scriba-app` os testes de Bases, exportação, blocos de consulta, MCP, tarefa por fora e nota diária, que hoje estão misturados ali.

**Decisões a fixar**

1. Desligar fecha as abas de vista do plugin. Uma aba de arquivo continua aberta como texto, e o que não foi salvo continua por salvar.
2. O atalho de um plugin desligado fica livre, e a personalização do usuário é guardada para quando ele voltar.
3. Itens de plugin desligado saem do trilho e da barra de status, e a ordem escolhida pelo usuário é mantida.

**Testes.** GP1 a GP4 para os seis plugins. Um `.base` com o plugin desligado abre a página de aviso e não é alterado.

**Pronto quando.** Desligar a Busca tira o painel, os comandos da paleta e os atalhos dela na hora, e os blocos `query` viram código. Religar traz tudo de volta.

**Riscos.** Ligar e desligar com a janela aberta (PL8) é onde mais coisa pode escapar. O GP3 existe para isso.

**O que mudou em relação a este plano.** As vistas, os comandos e os blocos têm dono; serviços, bandeja, avisos e páginas de configurações ganham o deles na 0.2.4, junto com os plugins que os usam. "Precisa de" e "usa", na página, também são da 0.2.4. O `settings.json` ganhou `yielded_shortcuts`, que guarda quem ficou com o atalho de um plugin desligado.

### 0.2.4 — Tarefas, calendário e tempo

**Objetivo.** O grupo mais entrelaçado vira cinco plugins separados.

**Ordem:** Tarefas, Grafo, Tempo por tarefa, Calendário e eventos, Timers. Cada um só começa com o anterior fechado.

**Decisões a fixar**

1. Tarefas desligado: `- [ ]` continua clicável, os campos aparecem como texto, e o bloco `tasks` aparece como código.
2. Alarmes vêm de notas de evento. Com o Calendário desligado, o Timers continua lendo os eventos, porque o leitor é registrado por qualquer um dos dois e roda uma vez só.
3. `scriba task add` e `scriba://task` respondem "plugin Tarefas desligado", sem gravar nada. As ferramentas de tarefa do MCP saem da lista e, se um agente as chamar mesmo assim, dão a mesma resposta.
4. Desligar Tempo por tarefa com um cronômetro correndo pergunta antes e encerra a sessão no registro (`deactivate`).
5. O relógio de um segundo corre só quando algum plugin ligado pede.

**Testes.** GP3 e GP4 para os cinco, mais as combinações Calendário sem Tarefas, Calendário sem Tempo por tarefa, Timers sem Calendário e Grafo sem Tarefas.

**Pronto quando.** Desligar o Grafo tira o botão do trilho e o Ctrl+Shift+G na hora. Com os cinco desligados, o Scriba não lê tarefas nem eventos, não cria bandeja por causa deles e não mantém relógio.

**O que mudou em relação a este plano.** Mais donos: além de serviços, leitores, bandeja e avisos, também os campos na linha, os pedidos de fora e a página de configurações. Um pomodoro ligado a uma tarefa guarda a ligação com Tarefas desligado, mas os focos feitos assim são gravados sem ela. A bandeja tem um item próprio para parar o cronômetro de uma tarefa, que continua lá com Timers desligado.

### 0.2.5 — Base limpa e primeira abertura

**Objetivo.** Fecha a modularização e a apresenta a quem chega.

**Itens**

1. Plugins extraídos: Diárias e modelos, Exportar, Agentes de IA.
2. Primeira abertura: a tela pergunta entre **Só notas** e **Notas, tarefas e tempo**, com o link "Escolher um a um". Aparece uma vez, só sem `settings.json`. A escolha grava ligado ou desligado para cada plugin, segundo o `profile` dele.
3. Migração de quem já usa (§4.4), testada com um `settings.json` real da 0.2.1.
4. Spec e README revistos (§8).
5. Guia `docs/plugins-oficiais.md`: como criar um plugin nativo, com o Grafo como exemplo.

**Decisão a fixar.** `scriba mcp` com o plugin Agentes desligado responde um erro claro na inicialização, em vez de fingir que não há vaults.

**Pronto quando.** Uma instalação nova com "Só notas" abre sem nenhum botão de tarefa, tempo ou calendário. Uma atualização a partir da 0.2.1 abre igual a antes.

**Release.** PR para a `main` e tag `v0.2.5`.

**O que mudou em relação a este plano.** O `settings.json` ganhou `choose_plugins`, que guarda a pergunta ainda sem resposta: outra parte do Scriba pode gravar o arquivo antes dela. Uma janela aberta para atender um pedido adia a pergunta, e ligar ou desligar um plugin em Configurações já a responde. Um servidor MCP no ar também passa a recusar tudo quando Agentes é desligado. O texto dos botões em 14 px, pedido na revisão visual da 0.2.4, também entrou aqui, e as Configurações ganharam um menu em faixa para quando os dois painéis laterais as deixam estreitas.

### 0.2.6 — Mermaid

**Objetivo.** Um bloco ` ```mermaid ` vira diagrama, no Live, na Leitura e na exportação.

**Como.** O crate `merman` (Rust puro, MIT ou Apache-2.0) gera SVG sem navegador, e o GPUI já desenha SVG com o `resvg`. O próprio README do `merman` diz que o Zed o usa.

**Protótipo antes (obrigatório)**

1. Quantos crates entram. O padrão puxa 125 pacotes; o conjunto mínimo, só com fluxograma, 41. A escolha dos tipos de diagrama sai dessa conta (G5).
2. O SVG gerado aparece certo no `resvg` do GPUI, com acentos e nos dois temas.
3. Não ligar `layout-elk` nem `layout-mermaid-legacy`, que trazem código EPL-2.0.

**Decisões a fixar**

1. O desenho roda fora da thread da interface e fica em cache por texto e tema.
2. Com erro no diagrama, o bloco mostra a mensagem e o código. O último desenho bom continua à vista durante a digitação.
3. O HTML exportado leva o SVG embutido, sem rede.

**Pronto quando.** Fluxograma, sequência, classes, estados, ER e Gantt de exemplo aparecem legíveis nos dois temas e no PDF.

**Plano B.** `mermaid-rs-renderer` (MIT, 23 tipos), se o `merman` não passar no protótipo.

**O que mudou em relação a este plano.** Entram 46 crates com todos os tipos de diagrama, e não 125: o recurso padrão do `merman` com `parity-svg` basta. Um plugin que chega numa atualização precisou de um jeito próprio de entrar (desligado, com "Novo"), que a 0.2.7, a 0.2.8 e a 0.2.9 reaproveitam. O editor ganhou o bloco que aparece embaixo do código em edição. A exportação passou a calcular os blocos demorados fora da thread da interface. Links e `click` são tirados do texto antes do desenho, porque com eles o `merman` troca de desenho e perde as cores do tema.

### 0.2.7 — Notas de áudio

**Objetivo.** Gravar pelo microfone para dentro da nota e ouvir ali mesmo.

**Como.** O crate `rodio` 0.23 grava e toca (usa o `cpal` por baixo). O `flacenc`, em Rust puro, compacta em FLAC.

**Decisões a fixar**

1. O comando `audio.record` começa. A barra de status mostra o tempo, com pausar e parar. Trocar de nota não interrompe.
2. Ao parar, o arquivo vai para a pasta de anexos do vault, e `![[Gravação 2026-12-22 14.30.flac]]` entra onde o cursor estava ao começar.
3. Mono, 16 kHz. Sem compactar são cerca de 1,9 MB por minuto; o ganho do FLAC é **a verificar**.
4. A gravação é escrita em disco enquanto acontece. Se o app cair, a próxima abertura oferece recuperar.
5. Um áudio embutido (`flac`, `wav`, `mp3`, `m4a`, `ogg`) mostra um tocador com posição, tempo e velocidade.
6. Sem microfone, ou com o acesso negado pelo Windows, um aviso diz o que fazer.

**Dependências.** No Linux, o `cpal` exige `libasound2-dev` para compilar (`packaging/linux/ci-deps.sh`). Como o plugin vai dentro do executável (PL7), o Scriba pode passar a exigir a `libasound` para abrir, mesmo com Áudio desligado: **a verificar**, e carregar sob demanda se for o caso. O decodificador `symphonia` é MPL-2.0: confirmar a compatibilidade antes de incluir (G5).

**Fora.** Transcrição. Pode vir depois, inclusive como plugin da comunidade.

**Pronto quando.** Uma gravação de 10 minutos entra na nota, toca no Scriba e abre no Obsidian.

**O que mudou em relação a este plano.** O microfone é lido pelo `cpal` direto, e o filtro que baixa a taxa e o esticador que muda a velocidade sem mudar o tom são próprios, porque os do `rodio` não servem. O FLAC de fala fica com metade do tamanho do WAV. A gravação entra perto do cursor, sem partir frase nem bloco. No Linux, a `libasound` passa a ser exigida; o instalador avisa. A lista de modelos de transcrição, para escolher depois, está em [transcricao.md](transcricao.md).

### 0.2.8 — Git

**Objetivo.** Guardar e sincronizar o vault num repositório do usuário.

**Como.** Usa o `git` já instalado, como o PDF usa o navegador já instalado. Não entra crate novo, e a autenticação é a que a pessoa já configurou.

**Decisões a fixar**

1. **Sincronizar agora:** grava as abas, faz commit, busca, junta e envia. A barra de status mostra o estado e quantas notas faltam enviar.
2. Sincronizar sozinho é opcional, com intervalo, e vem **desligado**.
3. Um painel lista as notas alteradas e permite ver a diferença e desfazer uma nota, com confirmação.
4. **Conflito:** a junção é cancelada e nada fica pela metade. O Scriba mostra as notas em conflito e oferece manter a daqui, manter a de lá ou guardar as duas, pela cópia de conflito que já existe.
5. Nunca força envio nem reescreve histórico.
6. Se o vault é uma pasta dentro de um repositório maior, só essa pasta entra no commit.
7. O `git` roda sem abrir janela de console e sem pedir senha num terminal invisível. Falta de credencial vira um aviso.
8. Um vault sem repositório pode criar um, com `.scriba/` incluído e o cache de fora.
9. Num vault que já é repositório, o Scriba não chama o `git` até a pessoa autorizar aquele vault: a configuração de um repositório pode mandar executar programas. A autorização fica no computador, fora do vault.

**Privacidade.** É a primeira feature que usa a rede com o conteúdo das notas. Só fala com o endereço que o usuário configurou no repositório.

**Testes.** Repositórios locais temporários como origem: enviar, receber, conflito, sem rede, sem `git`, repositório maior que o vault.

**Pronto quando.** Duas cópias do mesmo vault trocam notas, e um conflito na mesma linha não perde nenhum dos dois textos.

**O que mudou em relação a este plano.** A junção é feita fora do vault, com o `git merge-tree`, e só entra pronta: nenhuma nota chega a ter marcas de conflito, e o `git` precisa ser o 2.38 ou mais novo. Os arquivos de estado do Scriba (abas abertas, posição do grafo, relógio correndo) ficam fora do que é guardado, senão entrariam em conflito a cada vez; o registro de tempo dos dois lados é somado. Mudanças em trechos diferentes da mesma nota se juntam sem pergunta. Um repositório ou um link que chegue de outra pessoa junto com as notas para a junção, porque poderia executar programas ou gravar fora do vault. Um rascunho fechado sem salvar não existe em arquivo e não é sincronizado.

### 0.2.9 — Excalidraw nativo

**Prioridade baixa (PL15).** Fica descrito aqui para não se perder, e é revisto antes de começar.

**Objetivo.** Desenhar num quadro dentro do Scriba e abrir os desenhos que já existem.

**Protótipo antes (obrigatório).** Um quadro com 500 elementos, arrastando e dando zoom sem atraso perceptível. O Grafo já mostrou que muitas linhas pesam no GPUI e desenha as arestas em bitmap. O traço à mão usa o crate `roughr` (MIT). A licença das fontes do Excalidraw é **a verificar**.

#### Parte 1 — Ver

1. Abrir `.excalidraw`, que é JSON, e `.excalidraw.md`, do plugin do Obsidian, inclusive o conteúdo compactado (`lz-str`, MIT ou Apache-2.0).
2. `![[desenho.excalidraw]]` mostra o desenho na nota e na exportação.

#### Parte 2 — Desenhar

1. Seleção, retângulo, losango, elipse, linha, seta, traço livre, texto, imagem e borracha.
2. Cor, preenchimento, espessura, opacidade e estilo do traço.
3. Mover, redimensionar, girar, agrupar, ordenar camadas, copiar e colar, desfazer e refazer.
4. Zoom, deslocamento e atalhos iguais aos do Excalidraw.

#### Parte 3 — Ligar e exportar

1. Setas presas às formas, que acompanham quando elas se movem.
2. Link de um elemento para uma nota, contado nos backlinks.
3. Exportar PNG e SVG.

**Regra principal.** O que o quadro não conhece é mantido no arquivo e aparece com um marcador. Abrir e salvar sem mexer não altera nada.

**Fora.** Colaboração em tempo real, bibliotecas de formas e recursos de IA do Excalidraw.

**Pronto quando.** Um desenho feito no excalidraw.com abre no Scriba, é editado, salvo e reaberto lá sem perder elementos. O mesmo vale para um `.excalidraw.md` do Obsidian.

**Riscos.** É o maior item do plano. Se for preciso cortar, a Parte 1 sai sozinha como versão e já é útil.

**O que mudou em relação a este plano.** O traço à mão é um porte próprio do `rough.js`, e não o `roughr`: a mesma semente dá a mesma linha do Excalidraw. O desenho inteiro passa por SVG e vira imagem com o `resvg` que já vinha com o GPUI. Um `.excalidraw` puro não entra nos backlinks, porque o índice só lê notas; o clique no link funciona. Um SVG de fora, numa nota ou num desenho, passou a ser lido sem abrir arquivo nem endereço da rede, e com teto de tamanho. Um link de nota só abre endereços da web e de e-mail e arquivos do vault que não são programas; o resto é mostrado na pasta.

**Problemas conhecidos do Quadro.**

- Exportar um `.excalidraw` leva junto as imagens do vault que o desenho cita, com o que houver dentro delas, como o lugar de uma foto.
- Trocar no disco uma imagem citada, com o mesmo nome, só aparece quando o desenho é reaberto.
- Colar um SVG ou um JSON muito grande segura a tela enquanto ele é lido.
- Uma seta em cotovelo fica como veio: o Scriba não refaz a rota dela.
- As fontes do Excalidraw que não vêm no Scriba aparecem com uma fonte parecida do sistema. O arquivo continua com a original.
- O menu de um elemento, o fundo do diálogo de exportar e o controle de opacidade são os comuns do programa, e diferem um pouco do desenho aprovado.
- Gravar um desenho de 500 elementos segura a tela por cerca de 60 ms, 0,3 s depois do último gesto. Um arquivo de 6 MB, por cerca de 90 ms.
- Quando as imagens de um desenho passam de 512 MB, as que sobram aparecem como uma caixa cinza.
- Um SVG montado de propósito para gastar memória, com dezenas de camadas ou de máscaras uma dentro da outra, ainda fecha o Scriba, como antes da 0.2.9. Ele não lê arquivo nem rede. A saída é pintar SVG de fora em outro processo, com teto de memória.
- Busca, Tags, Backlinks e Links de saída mostram `desenho.excalidraw`, com o sufixo que a árvore e a paleta escondem.

**O que mudou em relação a este plano.** O traço é um porte próprio do `rough.js`, porque o `roughr` usa outro gerador de números e o desenho mudaria ao passar de um programa para o outro. Cada elemento vira uma imagem, e só o que está à vista a mantém. O desenho novo é uma nota `.excalidraw.md`; um `.excalidraw` puro não entra nos backlinks, porque o índice só lê notas. As fontes Excalifont e Virgil vão no executável (OFL-1.1). Desagrupar não tem atalho, porque Ctrl+Shift+G já abre o Grafo.

### 1.0.0 — Plugins da comunidade

**Detalhe.** O protótipo, a API e as tarefas estão em [plano-1.0.0.md](plano-1.0.0.md). Onde os dois divergem, vale o de lá.

**Objetivo.** Qualquer pessoa publica um plugin, e instalar um não põe o vault em risco.

#### Parte 1 — Protótipo do motor

Comparar dois motores antes de escrever o resto:

| | `wasmtime` com componentes | `wasmi` |
|---|---|---|
| Interface | Tipada, descrita em WIT | Feita à mão, sobre bytes |
| Peso | Maior, compila o plugin | Menor, interpreta |

Medir: aumento do executável (hoje 48,7 MB), tempo de abertura com zero e com cinco plugins, tempo para desenhar um bloco e se o build cabe nesta máquina com 2 jobs. A minha preferência é o `wasmtime`, porque a interface tipada dá erros claros a quem escreve plugins. O `wasmi` entra se o peso não couber.

#### Parte 2 — O que um plugin pode fazer

**Pode**

- Registrar comandos e atalhos.
- Desenhar blocos de código: devolve Markdown, SVG ou uma interface em dados.
- Abrir um painel lateral ou uma aba com interface em dados: texto, lista, tabela, botão, campo, caixa, seleção, SVG e link para nota. O Scriba desenha tudo com o tema em uso.
- Mostrar um indicador na barra de status.
- Reagir a uma nota salva.
- Guardar as próprias opções, com a página de configurações gerada a partir do manifesto.

**Não pode**

- Desenhar livremente na tela ou mudar o editor. Um quadro como o Excalidraw precisa ser um plugin oficial.
- Acessar arquivos fora do vault, variáveis de ambiente, processos ou outros plugins.

O pacote é um `.zip` com o manifesto, o WASM, os textos e a licença:

```json
{
  "id": "contador-de-leitura",
  "name": { "pt-BR": "Contador de leitura", "en": "Reading counter" },
  "version": "1.2.0",
  "api": "1.0",
  "author": "fulano",
  "repository": "https://github.com/fulano/contador-de-leitura",
  "permissions": ["notes:read"],
  "contributes": {
    "commands": [{ "id": "count", "title": { "pt-BR": "Contar", "en": "Count" } }],
    "blocks": ["leitura"]
  }
}
```

#### Parte 3 — Permissões e isolamento

| Permissão | O que libera |
|---|---|
| `notes:read` | Listar, ler e buscar notas do vault aberto |
| `notes:write` | Criar e alterar notas. Passa pelo mesmo caminho do editor, então o Ctrl+Z desfaz. Apagar vai para a lixeira |
| `network:<endereço>` | Acessar só aquele endereço |

1. A tela de instalação mostra as permissões em linguagem comum. Uma atualização que pede mais permissões espera nova confirmação.
2. `notes:read` junto com `network` ganha um aviso próprio: o plugin pode enviar notas para fora.
3. Pastas excluídas nas configurações não são visíveis ao plugin.
4. O plugin roda fora da thread da interface, com limite de memória e de tempo (valores iniciais: 64 MB e 5 s por chamada). Ao estourar, a chamada é encerrada.
5. Três falhas seguidas desligam o plugin, com um aviso.
6. Plugins da comunidade vêm **desligados** no geral. A primeira instalação explica o risco e pede para liberar.

#### Parte 4 — Catálogo e publicação

1. Um repositório público `scriba-plugins` guarda a lista. Publicar é abrir um PR que aponta para o repositório e o commit do plugin.
2. O CI do catálogo **compila a partir do código-fonte**, então o arquivo instalado corresponde ao código que se pode ler. A compilação roda sem segredos. A assinatura acontece em outra etapa.
3. O índice é assinado com ed25519, com uma chave **separada** da chave dos releases, e traz o SHA-256 de cada pacote. O código de baixar, conferir e extrair do atualizador é reaproveitado.
4. Uma lista de bloqueio no índice desliga versões com problema nas cópias instaladas.
5. **Explorar plugins** fica na página de plugins: busca, autor, permissões, versão e o README.
6. O catálogo só é consultado quando a pessoa abre essa tela ou já tem plugin da comunidade instalado.

#### Parte 5 — Para quem escreve plugins

1. Crate `scriba-plugin-api` e um repositório modelo.
2. **Instalar de uma pasta**, que recarrega quando o arquivo muda e mostra o registro de mensagens.
3. `scriba plugin check <pasta>`: confere manifesto, permissões e versão, com a mesma rotina do CI do catálogo.
4. Dois plugins de exemplo, publicados pelo próprio catálogo: um bloco de código e um painel.
5. Promessa de versão: a API nasce como **1.0**, porque Mermaid, Áudio, Git e o quadro já terão mostrado o que falta no contrato. A 1.x só cresce, e uma 2.0 convive com ela por pelo menos uma versão do Scriba.

**Testes.** Plugins de teste maliciosos: laço infinito, memória sem fim, leitura fora do vault, nota sem permissão, rede para outro endereço, SVG malformado. Pacote alterado, assinatura errada e versão bloqueada são recusados.

**Pronto quando.** Um plugin escrito só com o modelo e o guia é publicado, instalado e atualizado, e nenhum dos plugins maliciosos trava a janela ou lê o que não devia.

**Release.** PR para a `main` e tag `v1.0.0`.

## 7. Riscos

| Risco | Como o plano trata |
|---|---|
| Mover cerca de 30 mil linhas quebra algo em silêncio | A 0.2.2 não muda comportamento; um corte por commit; capturas comparadas com a 0.2.1 |
| Mais crates aumentam o build numa máquina que já reiniciou sob carga | Lógica sem GPUI num crate só; plugins pequenos juntos; `cargo tree` no lugar de compilar quando possível |
| A abstração fica maior que o ganho | Cada ponto de extensão tem dois usuários ou uma justificativa (§4.3) |
| Combinações de plugins ligados e desligados | Só as relações declaradas em `needs` e `uses` existem, e cada uma tem teste (GP4) |
| Um plugin da comunidade abusa do acesso | Isolamento, permissões, compilação a partir do código e lista de bloqueio |
| Ninguém escreve plugins | Os oficiais já cobrem o uso, e os dois exemplos da 1.0.0 servem de ponto de partida |
| `merman` é muito novo (0.13.1 saiu em 2026-12-19) | Versão travada, protótipo e plano B |

## 8. Mudanças no Spec e no README

- **Spec §5:** tirar "sistema de plugins" dos não-objetivos. "Sem compatibilidade com plugins **do Obsidian**" (D3) continua valendo.
- **Spec §2:** novas decisões a partir da D55, com PL1 a PL14.
- **Spec D32:** Mermaid entra na 0.2.6. LaTeX continua fora.
- **Spec D41:** a nova lista de crates.
- **README:** "Tudo num só app... Sem montar plugins" passa a dizer que já vem pronto e que dá para desligar o que não se usa.
- **README, privacidade:** a consulta de atualizações deixa de ser a única conexão possível. O Git e o catálogo entram na lista, os dois só quando a pessoa usa.

## 9. O que depende do usuário

1. Aprovar no canvas as telas novas: página de plugins, primeira abertura, tocador de áudio, painel do Git, catálogo e quadro de desenho.
2. Confirmar o merge na `main` da 1.0.0.
3. Para a 1.0.0: criar o repositório público `scriba-plugins`, gerar a chave do catálogo e guardá-la como segredo do repositório.
4. Revisar os PRs de plugins da comunidade, ou decidir quem revisa.

## 10. Resumo

| Versão | Entrega | O usuário percebe | Tamanho |
|---|---|---|---|
| 0.2.2 | Cortar os nós | Nada muda | G |
| 0.2.3 | Contrato e 6 plugins | Página de plugins, liga e desliga | G |
| 0.2.4 | Tarefas, Grafo, Tempo, Calendário, Timers | Dá para ter um Scriba sem tarefas nem tempo | G |
| 0.2.5 | Diárias, Exportar, Agentes | Escolha na primeira abertura | M |
| 0.2.6 | Mermaid | Diagramas na nota | P |
| 0.2.7 | Notas de áudio | Gravar e ouvir na nota | M |
| 0.2.8 | Git | Vault sincronizado | M |
| 0.2.9 | Excalidraw, baixa prioridade | Quadro de desenho | GG |
| 0.2.10 | Transcrição ([plano](plano-0.2.10.md)) | Áudio vira texto na nota | M |
| 0.2.11 | Gravar reunião, no Windows (D63) | A reunião entra na nota, e o texto diz quem falou | M |
| 0.2.12 | Reunião por fala ([plano](plano-0.2.12.md)) | Cada fala com o nome e o horário | M |
| 1.0.0 | Comunidade ([plano](plano-1.0.0.md)) | Catálogo de plugins | GG |

O tamanho é relativo, sem prazo: P é um recurso isolado, M mexe em várias telas, G reorganiza boa parte do código e GG é um produto dentro do produto.

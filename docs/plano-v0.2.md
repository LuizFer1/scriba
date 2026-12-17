# Scriba — Plano de implementação até a 0.2.0

> **Status:** proposta, aguardando aprovação do usuário. Nada deste plano foi implementado.
> **Escrito em:** 2026-12-10, sobre a branch `v0.1-scaffold` no commit `ff4b035` (versão 0.1.2).
> **Escopo:** as 32 recomendações aprovadas em [obsidian-recomendacoes.md](obsidian-recomendacoes.md) e, na 0.2.0, o redesenho visual, o servidor MCP para agentes de IA e o Scriba como aplicativo padrão para arquivos `.md`. As 3 recusadas ficam fora.
> **Consolidado em:** 2026-12-15 (P14). As antigas 0.1.4 a 0.1.18 viraram 0.1.4 a 0.1.10, sem tirar nem acrescentar itens; cada versão nova reúne as antigas como "Partes". Todo número de versão no texto já é o novo.
> **Como foi feito:** leitura do Spec, do README, do código e dos scripts de `packaging/`. Nenhuma compilação nem teste foi executado. O que não pôde ser conferido está marcado como **a verificar**.

## 0. Nomes

O Spec §4 chama de "v0.1" a "v0.6" as **fases** do produto, todas já implementadas. Este plano trata de **versões do Cargo**: 0.1.3, 0.1.4, … até o release 0.2.0. A "fase v0.2 — Conhecimento" do Spec não tem relação com o release 0.2.0. Daqui em diante, número sem "fase" é versão do Cargo.

## 1. Visão geral

São **9 versões**: a preparação (0.1.3), 7 incrementos (0.1.4 a 0.1.10) e o release 0.2.0.

| Bloco | Versões | Conteúdo |
|---|---|---|
| Preparação | 0.1.3 | Dividir os arquivos grandes e corrigir a documentação desatualizada. Nenhum item das 32. Fechada. |
| Prioridade alta | 0.1.4 a 0.1.6 | Os 11 itens de prioridade alta, mais 4 médios que dividem a mesma base (15 itens). |
| Prioridade média e baixa | 0.1.7 a 0.1.10 | Os outros 16 itens médios e o item baixo (17 itens). Bases e blocos de consulta ficam juntos na 0.1.9. |
| Release | 0.2.0 | Redesenho visual (§8.2), servidor MCP para agentes de IA (§8.3), associação de `.md` com "Abrir com" e "Abrir no Scriba" no menu do Windows, abertura de arquivo avulso, verificação manual em Windows e Linux, publicação. |

| Versão | Tema | Reúne (antigas) | Dias úteis |
|---|---|---|---|
| 0.1.4 | Navegação, links e marcação | 0.1.4 + 0.1.5 | 15 a 18 |
| 0.1.5 | Links inteligentes | 0.1.6 + 0.1.7 | 18 a 20 |
| 0.1.6 | Editor: callouts, dobras e Properties | 0.1.8 + 0.1.9 | 20 |
| 0.1.7 | Painéis, abas e edição | 0.1.10 + 0.1.11 | 18 a 20 |
| 0.1.8 | Interface configurável | 0.1.12 + 0.1.16 | 16 a 19 |
| 0.1.9 | Consultas e Bases | 0.1.13 + 0.1.14 + 0.1.15 | 25 a 28 |
| 0.1.10 | Exportar e linha de comando | 0.1.17 + 0.1.18 | 16 a 20 |
| 0.2.0 | Redesenho, MCP e app padrão | — | 30 a 40 (redesenho e MCP provisórios) |

A única troca de ordem é "Cores e barras" (antiga 0.1.16), que subiu para junto da "Interface que se adapta": as dependências de §3 continuam respeitadas, e os tokens de cor ficam prontos antes do redesenho, que pode trocar os valores padrão em vez de mexer em cada vista (o quanto do redesenho é só cor e o quanto é layout se descobre ao ler o canvas).

Esforço total estimado: **164 a 193 dias úteis** de uma pessoa (cerca de 35 semanas), dos quais 6 a 8 já gastos na 0.1.3. Os dias de cada item já incluem os portões de qualidade (testes, revisão, verificação de design), que somam 1 a 1,5 dia por parte. É estimativa: nenhum item foi prototipado.

Cada versão termina com o bump em `Cargo.toml` (`[workspace.package]`), `Cargo.lock` em dia, commit e push na branch de trabalho. A `main` não é tocada até a 0.2.0. Com o CI verde, cada 0.1.x sai como release estável (P1, decidido em 2026-12-11).

## 2. Fatos conferidos (2026-12-10)

Divergências entre o briefing, o documento de recomendações, o Spec e o que o repositório mostra. Elas mudam o plano.

### 2.1 Releases e assinatura

| Fonte | Diz | O repositório mostra |
|---|---|---|
| Briefing; Spec §4; README "Estado" | Nenhum release publicado | `gh release list`: **v0.1.0, v0.1.1 e v0.1.2 publicados**. A v0.1.2 tem 6 arquivos: instalador, zip e tarball, cada um com `.sig` |
| Briefing; Spec D27 | Falta o usuário criar o par de chaves | `packaging/update-public-key.txt` tem uma chave real desde o commit `e907739`; o secret `SCRIBA_SIGNING_KEY` existe (criado em 2026-12-10) |
| — | — | As três tags apontam para commits da `v0.1-scaffold`. A `origin/main` está no primeiro commit (`739d21f`) |

Consequências:

1. **O atualizador está ativo.** Uma tag estável nova chega às cópias instaladas em até 6 horas. Por decisão do usuário (P1), cada 0.1.x é publicada e chega a quem tem o Scriba instalado; por isso o portão de qualidade precisa estar fechado antes da tag.
2. **A atualização automática troca só o executável** (README; comentário em `scriba.iss`). O que o instalador da 0.2.0 gravar no registro não chega a quem atualizou sozinho a partir de uma 0.1.x. Isso pesa na associação de arquivo (P9).
3. Tags com hífen (`v0.2.0-rc.1`) viram pré-lançamento no `release.yml`, e o atualizador ignora pré-lançamentos (README, "Como uma atualização é conferida", item 3). É o caminho para gerar pacotes assinados de teste sem atingir ninguém.

### 2.2 Menor do que o documento de recomendações supõe

| Item | O documento diz | O código mostra | Sobra |
|---|---|---|---|
| Ribbon | Vistas só abrem pela paleta ou atalho | `render_rail` em `workspace/render.rs` já desenha a barra vertical com ícone, tooltip e marcação da vista aberta para Arquivos, Busca, Tags, Tarefas, Grafo, Calendário e Relatório | Timers (registrada como `Placement::Right`, sem botão); menu de clique direito, que é do item configurável |
| Variáveis de template | "Inserir template" provavelmente não aplica variáveis | `insert_template` (`workspace/daily.rs`) chama `expand`, que trata `{{title}}`, `{{date}}`, `{{time}}`, `{{date:FORMATO}}` e `{{time:FORMATO}}` | `{{cursor}}` e o formato padrão configurável |
| Opções do editor | Continuação de listas a conferir | `editor/blocks.rs`: Enter continua lista e citação, item vazio encerra, renumera listas ordenadas | Números de linha, fechamento automático de pares, recuo, modo padrão, visibilidade das Properties |
| Referências a blocos e seções | "Não achei o código" do passe de block-ids | `section()` em `workspace/linking.rs` resolve `#Título` e `^bloco`; `navigate` rola até o trecho; o resolvedor de embeds recorta a seção ou a linha; `rename` preserva o fragmento (teste `rename_keeps_alias_fragment_embed_and_style`); tarefas já leem `^id` (`tasks/syntax.rs`) | Ocultar `^id` no live preview (não achei tratamento em `preview.rs`), destaque ao chegar, índice de blocos no core, autocompletar `^`, bloco de várias linhas |
| Painel de Properties | O editor seria novo | `render_properties` (`editor/render.rs`) já mostra o frontmatter como linhas de chave e valor, só leitura; `time::frontmatter` tem `properties`, `get` e `set` (reescreve uma chave) | Edição, tipos, adicionar e remover chave |
| Barra de status útil | Reunir timer e pomodoro | Já há indicadores de rastreio, pomodoro, contagem regressiva, alarmes e cronômetro (este com botão de pausa), além de palavras, cursor e modo | Seleção, tempo de leitura, backlinks, pausa nos outros indicadores |

### 2.3 Maior do que o documento supõe, ou ausente

| Tema | O código mostra | Efeito |
|---|---|---|
| Pasta de anexos (D38) | Não há configuração de anexos; `paste_clipboard` (`editor/mod.rs`) cola só texto | A parte de D38 "imagem colada vai para pasta de anexos configurável" **não está implementada**. Entra em "Arquivos e links" (configuração) e "Colar com inteligência" (uso) |
| Autocompletar | Nenhum código de sugestão no editor | Item inteiro por fazer, como o documento diz |
| Busca com `-palavra` | `search/query.rs` aceita termos, `"frases"`, `tag:` e `path:`. Não há exclusão | "Blocos de consulta" precisa acrescentar a exclusão à busca |
| "Fechar outras" | As abas só têm o botão de fechar; não há menu de contexto de aba | "Abas fixadas" precisa criar o menu e o comando |
| YAML | Não há parser de YAML. `links/frontmatter.rs` declara: "Não é um parser de YAML". O índice guarda os valores das propriedades sem as chaves (`NoteData.properties: Vec<String>`) | Bases precisa de índice de propriedades com chave e de um leitor para `.base` (P6) |
| Modo Leitura | É o mesmo `MarkdownEditor` em `EditorMode::Reading`, desenhando elementos GPUI. Não gera HTML. `pulldown-cmark` está com `default-features = false` | A prévia ao passar o mouse reaproveita o editor; exportar HTML precisa de um renderizador novo no core |
| Formato da configuração do vault | `.scriba/config.json` (`VaultConfig`), chaves em snake_case: `daily_folder`, `templates_folder`… | O exemplo do documento (`.scriba/settings.json`, `linkFormat`) não segue o que existe (P3) |
| Sessão | `VaultSession` guarda painéis, abas e pastas abertas. O estado das barras laterais (`left_open`, `right_view`…) não é salvo | Workspaces precisa levar esse estado para a sessão antes |
| Ordem da árvore | `vault/tree.rs`: pastas primeiro, depois nome. Sem data nos nós | Ordenar por modificação ou criação exige ler metadados |

### 2.4 Abrir arquivo, instância única e pacotes

| Tema | O código mostra |
|---|---|
| Argumento | `Launch::from_args` (`app.rs`): o primeiro argumento que não começa com `--` é um caminho, juntado ao diretório atual. `--version` imprime e sai |
| Instância única | `single_instance.rs`: trava de arquivo, TCP em `127.0.0.1` com senha, pedidos `Activate` e `Open(PathBuf)`, limite de 64 KiB. A principal mostra a janela (pode estar na bandeja) e chama `open_external` |
| `open_external` (`workspace/mod.rs`) | Pasta: troca de vault. Arquivo dentro do vault **atual**: abre a aba. Qualquer outro arquivo: troca a janela inteira para a **pasta do arquivo** como vault avulso (`adhoc`), fechando o vault aberto. Não consulta `recent_vaults` |
| Vault avulso | Não entra nos recentes, não grava `.scriba/` (`store.open(…, persist = false)`), o grafo não salva layout. A árvore, o índice e o vigia cobrem a pasta inteira, com subpastas (`read_folder` é recursivo) |
| Uma janela | `app::run` abre uma janela; `views::host` guarda uma janela principal. D8 diz "um vault por janela", mas várias janelas não existem |
| Windows | `scriba.iss`: por usuário, `PrivilegesRequired=lowest`, sem seção `[Registry]`; o desinstalador já remove a chave `Run` só quando ela aponta para esta instalação |
| Linux | `scriba.desktop` **já tem** `MimeType=text/markdown;` e `Exec=scriba %f`; `install.sh` já roda `update-desktop-database`. `uninstall.sh` não roda. Nenhum `xdg-mime default` |
| Console no Windows | `main.rs`: `windows_subsystem = "windows"` em release. Saída de texto só aparece redirecionada (é como `package.ps1` lê a versão) |
| Linux real | O CI compila e testa em Ubuntu; o aplicativo nunca foi aberto numa máquina Linux (Spec §4) |

### 2.5 O que os testes existentes já exigem

`crates/scriba-app/tests/shell.rs` e `i18n` têm testes que todo comando novo precisa respeitar: título nas duas línguas (`every_command_view_and_mode_has_a_title_in_both_languages`, `both_languages_have_the_same_keys`), nenhum atalho padrão com Ctrl+Alt (`no_default_shortcut_uses_ctrl_and_alt`) e nenhum com tecla solta (`no_default_shortcut_is_a_bare_key`). O calendário usa Alt+setas no próprio contexto de teclado.

## 3. Critérios de ordenação

| # | Critério | Aplicação |
|---|---|---|
| O1 | **Dividir antes de acrescentar.** Arquivo acima do limite é dividido antes de receber recurso | 0.1.3 vem primeiro |
| O2 | **Dependência técnica.** Um item só entra depois da base que ele usa | Tabela abaixo |
| O3 | **Prioridade alta primeiro.** Os 11 itens altos fecham na 0.1.6 | Item médio só sobe quando divide a mesma base de um alto (Dobrar com Callouts; Links sem destino com a navegação) |
| O4 | **Poucas versões, de tamanho parecido:** 15 a 28 dias úteis (P14) | Cada versão reúne 2 ou 3 partes vizinhas |
| O5 | **Um tema por parte**, para a revisão e a verificação de design de cada parte caberem numa sessão | Títulos das partes |
| O6 | **Empacotamento no fim e junto.** O que mexe em `packaging/` fica em versões vizinhas | CLI e `scriba://` na 0.1.10; associação na 0.2.0 |

Dependências usadas (as do pedido e as que o código revelou):

| Antes | Depois | Motivo |
|---|---|---|
| Arquivos e links | Autocompletar links, Menções sem link, Colar com inteligência, Extrair e mesclar notas | Todos escrevem links ou anexos; o formato e a pasta precisam existir |
| Autocompletar links (`[[`, `#`) | Referências a blocos e seções (autocompletar `^`) | Mesma lista de sugestões |
| Referências a blocos e seções | Prévia ao passar o mouse; Exportar | A prévia rola até o bloco; a exportação expande embeds de trecho |
| Links sem destino visíveis | Prévia ao passar o mouse | A mesma regra vale dentro da prévia |
| Realce e comentários | Barra de status útil; Cores por tokens; Exportar | Contagem de palavras ignora comentários; cor do realce; comentários somem na exportação |
| Callouts | Dobrar títulos e listas (mesma versão); Cores por tokens; Exportar | Recolher callout e dobrar título usam o mesmo mecanismo; cores dos callouts são tokens |
| Dobrar títulos e listas | Controles ao passar o mouse | A seta de recolher é um dos controles |
| Painel de Properties | Opções do editor; Bases | Opção "Properties visíveis, ocultas ou como fonte"; Bases edita células com os mesmos campos |
| Voltar e avançar | Cabeçalho do painel; Workspaces | Os botões moram no cabeçalho; o formato da sessão muda |
| Abas fixadas | Workspaces | O workspace guarda quais abas estão fixadas |
| Ribbon; Barra de status útil | Ribbon e barra de status configuráveis | Só se configura o que existe |
| Blocos de consulta | Bases (bloco `base` embutido) | Mesmo mecanismo de bloco de código que mostra resultado |
| Cabeçalho do painel | Exportar | O menu ⋯ recebe "Exportar" |
| Linha de comando e links scriba:// | Associação de arquivo (0.2.0) | Mesmo canal entre processos, mesmos arquivos de `packaging/` |

## 4. Convenções de formato

Valem para todas as versões. Seguem o que o código já faz.

| # | Convenção |
|---|---|
| C1 | **Chaves em inglês, snake_case** (D33), como as existentes: `daily_folder`, `recent_vaults`. Valores enumerados também em inglês (`"shortest"`, `"wiki"`). Nomes de propriedades do usuário são dados e ficam como ele escreveu |
| C2 | **Global** (`%APPDATA%\Scriba\settings.json` ou `~/.config/scriba/settings.json`): aparência, zoom, opções do editor, paleta, ribbon, barra de status, exportação. É o que acompanha a pessoa (D21) |
| C3 | **Do vault** (`<vault>/.scriba/`): o que precisa bater com o conteúdo do vault. `config.json` (formato de link, anexos, pastas excluídas, ordem da árvore, formatos de data), `session.json` (abas, histórico, dobras), `types.json` (tipos das propriedades), `workspaces.json` |
| C4 | Chave desconhecida é preservada ao regravar (`#[serde(flatten)] unknown`), valor de tipo errado volta ao padrão sem descartar o arquivo (`lenient`), gravação atômica. Padrões já usados em `settings/mod.rs` e `workspace/store.rs` |
| C5 | `.obsidian/` nunca é lida nem alterada (D21). Nenhum item importa configuração do Obsidian |
| C6 | Arquivo do vault só muda por ação do usuário, e abrir e salvar sem editar não altera um byte (Spec §3.2, item 7) |
| C7 | Vault avulso não grava `.scriba/`. Recurso novo que guarda estado precisa respeitar `persist = false` |

## 5. Portões de qualidade

Valem para **todas** as versões. Cada versão lista só o que é específico dela.

### 5.1 Regras de código do projeto

| # | Regra | Como se aplica |
|---|---|---|
| R1 | **Menos código é melhor.** Reaproveitar o que existe antes de escrever de novo; apagar código morto; não criar abstração antes do segundo uso | Pontos de reúso já identificados: `search/fuzzy.rs` (`match_files`) e `search/fold.rs` para toda lista filtrada; o `MarkdownEditor` em modo Leitura para a prévia; `links/rename.rs` para renomear, mesclar e extrair; `time::frontmatter::set` para editar propriedades; o registro de comandos (`commands/shell.rs`) para menus e paleta; `write_atomic`. Hoje há três `percent_decode` (core `links`, `workspace/linking.rs`, `editor/render.rs`) e dois leitores de frontmatter (`links/frontmatter.rs`, `time/frontmatter.rs`): unificar quando a versão tocar neles |
| R2 | **Legível é melhor que esperto.** Nomes claros, funções curtas, sem truques | Função acima de umas 60 linhas ou com mais de 3 níveis de aninhamento pede divisão; comentário explica o porquê, não o quê |
| R3 | **Arquivo dividido é melhor que arquivo enorme.** Limite: **800 linhas** por arquivo `.rs`, contando os testes do próprio arquivo. Alerta aos 600 | Ao passar de 600: mover os testes para um arquivo irmão (`x_tests.rs`, como já se faz em `scriba-core/src/time/`). Ao passar de 800: dividir por responsabilidade em submódulos (`x/mod.rs` e arquivos), **num commit próprio sem mudança de comportamento, antes do recurso**. Arquivos de teste seguem o mesmo limite; testes de integração são divididos em módulos do mesmo binário (`tests/shell/main.rs` com `mod`), nunca em binários novos, porque cada binário é mais um link do GPUI inteiro. Ficam fora: `locales/*.json`, `Cargo.lock` |
| R4 | **Um arquivo por módulo, um módulo por recurso.** Lógica em `scriba-core` (sem GPUI, D41), interface em `scriba-app` | Cada recurso novo nasce no próprio arquivo: `links/blocks.rs`, `preview/callouts.rs`, `bases/`, `export/`, `editor/complete.rs`, `workspace/pane_header.rs`… Não engordar `workspace/linking.rs` (788 linhas), `workspace/index.rs` (757), `workspace/render.rs` (731) nem `workspace/mod.rs` (701), que estão perto do limite |
| R5 | **Sem falha em caminho de usuário.** Nenhum `unwrap`, `expect`, `panic!` ou índice que possa estourar fora de testes | Erro vira aviso na tela (`toast_error`) ou valor padrão |
| R6 | **Dependência nova só com justificativa** escrita na mensagem do commit e no Spec §6: para que serve, o que foi descartado, licença compatível com Apache-2.0 (D29: MIT, Apache-2.0, BSD, ISC, Zlib; nada de GPL, LGPL ou AGPL), manutenção, versão travada com `=` como as demais, peso no build | Candidatas conhecidas: leitor de YAML (Bases), conversor de HTML (Colar), rota de PDF (Exportar). Ativar um recurso de crate que já está no projeto (`pulldown-cmark/html`, `windows-sys/Win32_System_Registry`) não conta como dependência nova, mas é anotado |

### 5.2 Portão de código (critério de pronto de toda versão)

| # | Verificação |
|---|---|
| G1 | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` e `cargo test --workspace` passam. São os comandos do CI (`.github/workflows/ci.yml`) |
| G2 | O CI do commit enviado fica verde em Windows **e** Ubuntu. É a única verificação de Linux até a 0.2.0 |
| G3 | Toda lógica nova no core tem teste unitário; todo fluxo novo de interface tem teste de integração em `crates/scriba-app/tests/`. Correção de bug vem com o teste que falhava |
| G4 | R5 conferida no diff: busca por `unwrap(`, `expect(`, `panic!`, `unreachable!` e `[` de indexação nas linhas acrescentadas fora de testes |
| G5 | R6 conferida: `Cargo.toml` e `Cargo.lock` sem crate novo não justificado |
| G6 | R3 conferida: nenhum `.rs` acima de 800 linhas. Comando: `git ls-files '*.rs' \| xargs wc -l \| awk '$1 > 800'` (não compila) |
| G7 | Revisão do diff da versão antes do commit final (`/code-review` sobre `git diff <versão anterior>..`), olhando R1 a R4. Cada achado é corrigido ou registrado com o motivo |
| G8 | Desempenho contra D40, **em release**, quando a versão toca editor, índice, busca ou abertura: digitar em nota de 1 MB sem atraso perceptível; busca em até 200 ms; vault sintético de 10 mil notas abre com janela utilizável em até 2 s. Os números medidos entram na mensagem do commit |
| G9 | Versão em `[workspace.package]`, `Cargo.lock` atualizado (`cargo update --workspace` não compila), commit e push na branch de trabalho |

### 5.3 Portão de design (critério de pronto de toda versão com interface)

| # | Verificação |
|---|---|
| V1 | Tela comparada com o **protótipo do item** no artefato [Mapa Obsidian para Scriba](https://claude.ai/artifact/XWuNYokfK9WMssJ7HaA7RA) e com o "Como vai funcionar" do documento de recomendações. Diferença proposital é anotada no commit. (O artefato declara um protótipo clicável por recomendação; o conteúdo de cada protótipo não foi lido para este plano) |
| V2 | Capturas **antes e depois** no aplicativo real, guardadas fora do repositório. `examples/views.rs` já abre cenas com vault de demonstração e aceita `--light`; `examples/live_preview.rs` cobre o editor. Cena nova entra no exemplo quando o recurso tem tela própria |
| V3 | Tema **claro e escuro**, e com uma **cor de destaque** diferente da padrão |
| V4 | Strings em **pt-BR e en** (D9): chaves novas nos dois `locales/*.json`, texto sem corte nas duas línguas |
| V5 | **Teclado:** todo comando novo no registro de comandos (aparece na paleta e é reconfigurável, D22); foco visível; tudo alcançável sem mouse; Esc fecha o que abriu |
| V6 | **Consistência:** componentes do GPUI Kit e cores de `theme/mod.rs`; nenhuma cor escrita à mão na vista; espaçamentos e alturas iguais aos das vistas vizinhas |
| V7 | Estados vazios, de erro e de "indexando" desenhados, não só o caminho feliz |

### 5.4 Builds na máquina do usuário

A máquina (11,7 GB de RAM) reiniciou sozinha 5 vezes em 2026-12-10 durante builds paralelos e deixou um arquivo-fonte zerado.

1. `CARGO_BUILD_JOBS=2` em todo comando do cargo.
2. Um cargo por vez: nunca build e teste ao mesmo tempo, nunca dois agentes compilando.
3. Durante o trabalho, preferir `cargo test -p scriba-core` (sem GPUI). O workspace inteiro roda uma vez, no fechamento.
4. Build de release e empacotamento ficam com o CI. Para pacotes de teste, tag de pré-lançamento (§2.1, item 3).
5. Depois de uma queda: procurar bytes NUL nos fontes e conferir `git status` antes de continuar.

### 5.5 Arquivos acima do limite hoje

Contagem com `wc -l` em 2026-12-10.

| Arquivo | Linhas | Testes no arquivo | Divisão proposta (a confirmar ao abrir cada um) |
|---|---|---|---|
| `scriba-app/src/views/graph.rs` | 2430 | não | `views/graph/`: `mod.rs` (estado da vista), `draw.rs` (cena e cores), `input.rs` (mouse, teclado, arrasto), `overlay.rs` (filtros e legenda) |
| `scriba-core/src/preview.rs` | 1994 | a partir da linha 1417 | `preview/`: `blocks.rs` (análise e spans), `table.rs`, `units.rs` (unidades e prefixos de linha), `display.rs` (texto exibido e campos inline), `tests.rs` |
| `scriba-app/tests/views.rs` | 1828 | é teste | `tests/views/main.rs` com módulos por vista (tarefas, calendário, grafo, tempo) |
| `scriba-app/src/views/calendar.rs` | 1450 | não | `views/calendar/`: `mod.rs`, grade do mês, grade da semana e do dia, teclado |
| `scriba-app/tests/editor.rs` | 1373 | é teste | `tests/editor/main.rs` com módulos (digitação, navegação, listas, tabelas e mídia) |
| `scriba-app/tests/shell.rs` | 1247 | é teste | `tests/shell/main.rs` com módulos (abas, salvamento, links e renomear, sessão) |
| `scriba-app/src/editor/mod.rs` | 1218 | não | `mod.rs` (estado e API), `keys.rs` (ações e atalhos), `navigation.rs`, `mouse.rs`, `clipboard.rs` |
| `scriba-app/src/views/graph_model.rs` | 1184 | a partir da linha 815 | `views/graph/model.rs` e `model_tests.rs` |
| `scriba-app/src/views/task_panel.rs` | 1119 | não | `views/task_panel/`: `mod.rs`, linhas e grupos, teclado |
| `scriba-app/src/editor/render.rs` | 1049 | a partir da linha 1035 | `editor/render/`: `mod.rs` (linhas e texto), `table.rs`, `media.rs` (imagens e embeds), `properties.rs` |
| `scriba-app/src/views/mod.rs` | 925 | não | `mod.rs` (serviços e registro), `commands.rs`, `indicators.rs` (barra de status), bandeja |
| `scriba-app/src/editor/format.rs` | 848 | a partir da linha 640 | Mover os testes para `format_tests.rs` |
| `scriba-app/src/workspace/tabs.rs` | 843 | a partir da linha 826 | `tabs.rs` (modelo, abrir, fechar) e `saving.rs` (autosave, conflito, conferência com o disco) |
| `scriba-app/src/editor/buffer.rs` | 841 | a partir da linha 589 | Mover os testes para `buffer_tests.rs` |
| `scriba-core/src/update/tests.rs` | 835 | é teste | `update/tests/` por tema (assinatura, pacote, instalação) |
| `scriba-core/src/links/tests.rs` | 804 | é teste | `links/tests/` por tema (extração, resolução, renomear) |

São **16 arquivos**: 11 de código e 5 de teste. Todos são divididos na 0.1.3.

### 5.6 Fechamento de uma versão

1. Código e testes do último item prontos.
2. G1 a G8 e V1 a V7.
3. Atualização do Spec e do README que a versão pede (§9).
4. Bump, commit, push (G9). CI verde (G2).
5. Tag `v0.1.x` e release estável (P1), depois do CI verde.

### 5.7 Workflow de desenvolvimento

Cada versão roda pelo workflow `.claude/workflows/scriba-versao.js` (`args: { version: "0.1.3" }`), decidido pelo usuário em 2026-12-11: **Sonnet com esforço baixo codifica, Opus com esforço alto revisa.**

1. **Planejar (Opus):** lê a seção da versão, §4 a §6 e o código, e quebra a versão em tarefas sequenciais, uma por commit. Divisões de arquivo vêm antes do recurso (R3); a última tarefa atualiza Spec/README (§9) e sobe a versão.
2. **Codificar e revisar, tarefa a tarefa:** Sonnet implementa, roda `cargo fmt` e os testes relevantes e faz um commit local. Opus revisa o commit (corretude, critério de pronto, R1 a R6, V4 a V6) sem editar nem compilar. Achado blocker ou major volta para o Sonnet, num commit novo; até 3 rodadas. Tarefa que não passa para a versão para decisão humana.
3. **Portões (Sonnet):** G1 (`fmt`, `clippy`, testes do workspace), G4, G5 e G6, um cargo por vez; falha volta para correção, até 3 rodadas.
4. **Revisão final (Opus):** o diff da versão inteira contra o plano, as recomendações e o portão de design.

Tudo é sequencial e sem worktree: um único agente mexe na árvore e roda cargo por vez (§5.4). O workflow não faz push nem tag: o fechamento (§5.6, passos 4 e 5) e as verificações que exigem o app aberto (G8, V1 a V3) ficam na conversa principal, com o usuário.

## 6. Decisões do usuário

Respondidas pelo usuário em 2026-12-11. Todas seguem a recomendação do plano, menos P1.

| # | Decisão | Resposta | Versão |
|---|---|---|---|
| P1 | Publicar cada 0.1.x como release ou só commit e push | **Release estável a cada 0.1.x**, depois do CI verde. Diverge da recomendação: cada versão chega às cópias instaladas, então os portões de §5 são obrigatórios antes da tag. Tags `-rc` continuam disponíveis para testar pacotes sem atingir ninguém | Todas |
| P2 | 0.1.3 só para dividir arquivos; limite de 800 linhas | Sim | 0.1.3 |
| P3 | Configuração do vault | Manter `.scriba/config.json` com snake_case | 0.1.4 |
| P4 | Nome da imagem colada | Conforme o idioma: "Colado AAAAMMDDHHmmss.png" em pt-BR, "Pasted image AAAAMMDDHHmmss.png" em inglês | 0.1.7 |
| P5 | GPUI sem HTML da área de transferência | Entregar sem a conversão de HTML naquela plataforma, registrando a limitação no Spec | 0.1.7 |
| P6 | Leitor de YAML para `.base` | Dependência no core, só para `.base`; o frontmatter continua com o leitor atual | 0.1.9 |
| P7 | Escopo de Bases até a 0.2.0 | Só tabela; a interface não regrava o `.base` | 0.1.9 |
| P8 | PDF por navegador instalado | Sim, com aviso quando não houver navegador | 0.1.10 |
| P9 | Associação de arquivo | Só pelo instalador | 0.1.10 |
| P10 | `.md` fora do vault aberto | Trocar a janela para o modo avulso restrito, com botão de voltar | 0.2.0 |
| P11 | Nota numa pasta com `.obsidian/` nunca aberta | Perguntar na primeira vez e lembrar a resposta para a pasta | 0.2.0 |
| P12 | Associação no instalador e no Linux | Marcada por padrão no Windows; `install.sh --set-default` opcional no Linux | 0.2.0 |
| P13 | Caminho da 0.2.0 | PR da branch de trabalho para a `main`, tag depois do merge | 0.2.0 |
| P14 | Número de versões (2026-12-15) | **Até a 0.1.10**: as antigas 0.1.4 a 0.1.18 reunidas em 7 versões, sem mudar os itens | 0.1.4 a 0.1.10 |
| P15 | Conteúdo da 0.2.0 (2026-12-15) | Redesenho visual, servidor MCP e app padrão para `.md` | 0.2.0 |
| P16 | Menu do Windows (2026-12-15) | O Scriba em "Abrir com" nos `.md` **e** o item próprio "Abrir no Scriba" no menu de contexto dos `.md`. Sem item em pastas | 0.2.0 |
| P17 | Servidor MCP (2026-12-15) | `scriba mcp` no mesmo executável (crate `scriba-mcp` sem GPUI, protocolo escrito à mão); trabalha nos arquivos e avisa o app aberto; leitura, escrita, organização (apagar para a lixeira, renomear e mover com reescrita de links), tarefas e controle do app; acesso de agentes ligado vault por vault | 0.2.0 |
| P18 | Altura dos cabeçalhos (2026-12-15) | **36 px**, uma constante só para cabeçalhos de painel, painéis laterais e o cabeçalho da 0.1.7 | 0.1.7, 0.2.0 |
| P19 | Lugar das opções sem página (2026-12-15) | Exportação no próprio diálogo, lembrando a última escolha (`export.include_frontmatter`, padrão desligado); "Arquivos `.md`" na página Arquivos, grupo Aplicativo; itens do trilho e da barra de status em Aparência | 0.1.8, 0.1.10, 0.2.0 |
| P20 | Erros sem definição (2026-12-15) | Id de bloco inexistente: link não resolvido, prévia "Bloco ^id não encontrado em <Nota>", clique abre a nota no topo. Propriedade com tipo errado: mostra o valor cru com ícone de aviso e "Não é uma data válida" (ou o tipo), sem nunca regravar o arquivo. `scriba open` com vault desconhecido: saída não zero, mensagem e lista dos vaults conhecidos; nota desconhecida: erro, salvo com `--create` | 0.1.5, 0.1.6, 0.1.10 |
| P21 | Cores dos callouts (2026-12-15) | Tokens de estado já existentes: info/nota azul, dica/sucesso verde, aviso âmbar, perigo/erro vermelho, citação/resumo neutro. Trocáveis por "Cores por tokens" | 0.1.6, 0.1.8 |
| P22 | Exemplo da busca nas configurações (2026-12-15) | "fonte" **inclui** Fonte do texto e Fonte de código; nada de contagem exata, no exemplo e no teste | 0.1.8 |
| P23 | Cor de destaque e propostas do canvas (2026-12-15) | Laranja é o destaque padrão; azul continua como opção. Entram na 0.2.0: aviso de alarme dentro do app com adiar, erros de validação embaixo do campo, corrigir e adicionar sessão no relatório de tempo. Ficam para depois da 0.2.0: aba própria de relógio e menu da bandeja mais completo | 0.2.0 |

## 7. Versões

Em cada tabela de itens, "doc" é o esforço do documento de recomendações e "ajustado" é a estimativa depois de ler o código. Caminhos sem prefixo são de `crates/scriba-app/src/`; os do core vêm com `scriba-core/`.

### 0.1.3 — Casa em ordem

**Objetivo.** Deixar todo arquivo dentro do limite de R3 e a documentação de acordo com o repositório, sem mudar o comportamento do aplicativo.

**Itens das 32:** nenhum. Esforço: 6 a 8 dias.

**Decisões a fixar**

1. P2: a versão existe e o limite é 800 linhas.
2. Ordem de trabalho, um commit por passo, testes entre um e outro: (a) `scriba-core/src/preview.rs`; (b) `editor/` (`mod.rs`, `render.rs`, `format.rs`, `buffer.rs`); (c) `workspace/tabs.rs`; (d) `views/` (`graph.rs`, `graph_model.rs`, `calendar.rs`, `task_panel.rs`, `mod.rs`); (e) testes (`tests/*.rs`, `update/tests.rs`, `links/tests.rs`).
3. A API pública dos crates não muda: `preview/mod.rs` e `views/graph/mod.rs` reexportam os mesmos nomes, para `examples/` e `tests/` compilarem sem edição.
4. Só mover código. Renomear, simplificar ou corrigir fica para a versão que tocar no trecho.

**Onde mexer.** Os 16 arquivos de §5.5. `Spec.md`: D27 e §4 (releases e chave existem), nova linha em §4 para este plano, e as regras R1 a R6 como decisão nova (proposta: D49). `README.md`: "Estado" (há versões publicadas).

**Testes.** Nenhum novo. A contagem de testes aprovados antes e depois tem de ser a mesma, por binário.

**Pronto quando**

- G6 não lista nenhum arquivo.
- `git diff --stat` mostra só movimentação; os exemplos e os testes compilam sem mudança de conteúdo além dos `mod` e `use`.
- Spec e README não dizem mais que não há release nem chave.

**Portões específicos.** V1 a V7 não se aplicam (nada visual muda); em troca, abrir o aplicativo e percorrer editor, grafo, calendário e tarefas para confirmar que nada mudou. G8: digitação em nota de 1 MB e abertura do vault de 10 mil notas iguais às da 0.1.2.

**Riscos.** Visibilidade (`pub(super)`, `pub(crate)`) muda ao separar módulos e pode pedir ajustes em cadeia. É a versão com mais recompilações completas: seguir §5.4 à risca. Se estourar 8 dias, `views/graph.rs`, `views/graph_model.rs`, `views/calendar.rs` e `views/task_panel.rs` podem ir para o começo da 0.1.5, a primeira versão que mexe neles. `views/mod.rs` fica na 0.1.3: a 0.1.4 já altera o registro de vistas.

### 0.1.4 — Navegação, links e marcação

**Objetivo.** Voltar de um link, enxergar links quebrados, aumentar a interface inteira, e escrever links e anexos do jeito que o vault já usa.

**Reúne** as antigas 0.1.4 e 0.1.5 (consolidação de 2026-12-15, P14). Cada parte abaixo mantém itens, decisões, testes e critério de pronto; a versão só fecha com todas as partes prontas e os portões de §5 sobre o conjunto.

Esforço: 15 a 18 dias.

#### Parte 1 — Navegação e aparência básica (antes 0.1.4)

**Objetivo.** Voltar de um link, enxergar links quebrados e aumentar a interface inteira.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Voltar e avançar | alta | pequeno | 3 dias | Botões e lista do histórico chegam com o cabeçalho, na 0.1.7 |
| Ribbon | alta | pequeno | 0,5 dia | A barra já existe (§2.2); falta o botão de Timers |
| Links sem destino visíveis | média | pequeno | 1,5 dia | Sobe por ser base da prévia (0.1.5) |
| Zoom e fonte da interface | alta | pequeno | 2 dias | |
| Variáveis de template | média | pequeno | 0,5 dia | Só `{{cursor}}` e formatos padrão (§2.2) |

Esforço: 7 a 8 dias.

**Decisões a fixar**

1. Histórico por painel, no máximo 50 entradas; entrada = nota e posição do cursor. A rolagem é refeita a partir do cursor. Entram no histórico: seguir link, abrir pelo quick switcher, pela árvore e por um painel (`open_at`). Trocar de aba não entra. Abas de vistas não entram.
2. Persistência em `.scriba/session.json`, dentro de cada `PaneSession`: `history: [{ "path": "...", "cursor": 0 }]` e `history_at`. Arquivo antigo sem as chaves carrega normalmente.
3. Comandos `nav.back` (Alt+←) e `nav.forward` (Alt+→) no registro, reconfiguráveis. Botões laterais do mouse: **a verificar** se o GPUI Kit 0.13 entrega esse evento. Com o calendário em foco, os Alt+setas dele continuam valendo (**a verificar** a precedência de contexto).
4. Ribbon: `ViewSpec` ganha um campo que põe vistas do painel direito no trilho; Timers passa a usá-lo.
5. Link sem destino: cor esmaecida e sublinhado tracejado (**a verificar** se o GPUI desenha tracejado; senão, ondulado), tooltip "A nota não existe. Clique para criar." O editor pergunta ao índice por um resolvedor, como já faz para imagens e embeds. Vale em Live, Leitura e dentro de embeds.
6. Zoom: `appearance.zoom` (0,5 a 2,0, passo 0,1), `appearance.ui_font`, `appearance.ui_font_size`, no `settings.json` global (C2). Comandos `view.zoom_in` (Ctrl+=), `view.zoom_out` (Ctrl+−), `view.zoom_reset` (Ctrl+0). O zoom multiplica também a fonte do editor. Mecanismo (tamanho do rem ou `font.size` do tema): **a verificar** no GPUI Kit.
7. `{{cursor}}`: a primeira ocorrência marca onde o cursor fica e some do texto; vale em "Inserir modelo" e na nota diária. `{{date}}` e `{{time}}` sem formato usam `date_format` e `time_format` de `.scriba/config.json` (padrões atuais: `YYYY-MM-DD`, `HH:mm`).

**Onde mexer.** Novo `workspace/history.rs` (pilha, sem interface, testável); `workspace/panes.rs`, `workspace/tabs.rs`, `workspace/linking.rs` (registrar a navegação); `settings/mod.rs` (`PaneSession`, `Appearance`); `workspace/panels.rs` e `workspace/render.rs` (trilho); `editor/render/` e `editor/mod.rs` (resolvedor de estado do link); `theme/mod.rs` e `app.rs` (zoom); `workspace/daily.rs`; `workspace/store.rs`; `settings_page.rs`; `commands/shell.rs`; `locales/`.

**Testes**

- Unitários: pilha do histórico (voltar, avançar, descartar o que estava à frente, limite de 50, nota apagada some); `expand` com `{{cursor}}`; faixa e arredondamento do zoom; sessão antiga carrega sem histórico.
- Integração (`tests/shell/`): seguir três links e voltar três vezes devolve nota e cursor; abrir do meio da pilha descarta o avanço; reabrir o vault traz o histórico; Ctrl+= muda o tamanho e sobrevive a reinício; modelo com `{{cursor}}` deixa o cursor no lugar. (`tests/editor/`): link sem destino sai com o estilo próprio e passa ao normal quando a nota é criada.

**Pronto quando.** Depois de três cliques em links, Alt+← três vezes volta ao ponto de partida com o cursor onde estava; um `[[link]]` para nota inexistente é distinguível a olho nos dois temas; Ctrl+= aumenta árvore, abas, editor e barra de status juntos; Timers abre pelo trilho.

**Portões específicos.** V3: conferir o zoom em 50% e 200% (nada cortado nem sobreposto). G8: digitação em nota de 1 MB com o resolvedor de links ligado.

**Riscos.** Zoom global pode não existir pronto no GPUI Kit e virar ajuste vista a vista. O resolvedor de links roda a cada desenho: precisa de cache por época do índice.

#### Parte 2 — Arquivos, links e marcação do Obsidian (antes 0.1.5)

**Objetivo.** O Scriba passa a escrever links e anexos do jeito que o vault já usa, e entende realce e comentários.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Arquivos e links | alta | pequeno | 5 a 6 dias | Maior que o previsto: pastas excluídas atravessam índice, busca, grafo, quick switcher e tarefas |
| Realce e comentários | alta | pequeno | 3 a 4 dias | |

Esforço: 8 a 10 dias.

**Decisões a fixar**

1. P3. Chaves novas em `.scriba/config.json`:

   | Chave | Valores | Padrão |
   |---|---|---|
   | `link_format` | `"shortest"`, `"relative"`, `"absolute"` | `"shortest"` |
   | `link_style` | `"wiki"`, `"markdown"` | `"wiki"` |
   | `attachment_location` | `"vault_root"`, `"folder"`, `"note_folder"`, `"note_subfolder"` | `"vault_root"` |
   | `attachment_folder` | texto; usado com `"folder"` e `"note_subfolder"` | `""` |
   | `excluded_folders` | lista de caminhos relativos ao vault | `[]` |
   | `tree_sort` | `"name"`, `"modified"`, `"created"` | `"name"` |

2. Uma função só escreve links novos, no core: recebe origem, destino, fragmento, apelido, formato e estilo, e devolve o texto. Autocompletar, menções, colar, extrair e arrastar da árvore a usam (R1). Propriedade a testar: o link escrito resolve de volta para o destino.
3. Pasta excluída continua na árvore e pode ser aberta; sai da busca, do grafo, do quick switcher, das tarefas e das menções. Links para dentro dela continuam resolvendo, para não aparecerem quebrados.
4. Ordem por criação: onde o sistema não informa a data (comum no Linux), vale a de modificação. Pastas sempre primeiro.
5. `==texto==` é realce; `%%texto%%` é comentário, numa linha ou em bloco entre duas linhas `%%`. Dentro de código nenhum dos dois vale. Comentário: esmaecido em Live e Fonte, invisível em Leitura.
6. Links e tags dentro de comentário não entram no índice (**a verificar** se o Obsidian faz o mesmo; se não fizer, seguir o Obsidian).
7. A contagem de palavras ignora comentários e passa para o core, para a barra de status (0.1.8) usar a mesma.
8. Cor do realce: campo novo na paleta de `theme/mod.rs`. Valores de partida, os do artefato: `#fff1a1` no claro e `#5a4800` no escuro.
9. Comandos `format.highlight` e `format.comment`, sem atalho padrão, reaproveitando os alternadores de `editor/format.rs`.

**Onde mexer.** Core: novo `links/write.rs` (texto do link), `links/extract.rs` (pular comentários), `preview/blocks.rs` (spans de realce e comentário), novo `text_stats.rs` (palavras, caracteres), `vault/tree.rs` (datas, ordem). App: `workspace/store.rs` (`VaultConfig`), `workspace/index.rs` e `views/vault_scan.rs` (exclusão), `workspace/file_tree.rs`, `editor/render/`, `theme/mod.rs`, `settings_page.rs` (seção "Arquivos e links"), `locales/`.

**Testes**

- Unitários no core: os três formatos de link com nomes repetidos em pastas diferentes, com e sem fragmento e apelido, nos dois estilos, e a propriedade de ida e volta; destino do anexo nos quatro modos; realce e comentário (linha, bloco, não fechado, dentro de código, vizinho de `==` de título Setext); extração ignora o que está comentado; contagem de palavras; ordenação da árvore.
- Integração: mudar `excluded_folders` tira as notas da busca e do quick switcher sem reabrir o vault; a árvore muda de ordem; chave desconhecida em `config.json` sobrevive a uma gravação (já há teste parecido para `settings.json`).

**Pronto quando.** Num vault do Obsidian configurado com links relativos em Markdown, um link criado pelo Scriba sai igual aos que o Obsidian cria; `==x==` aparece realçado e `%%x%%` some na Leitura; a contagem de palavras não conta o comentário.

**Portões específicos.** G8: indexar o vault de 10 mil notas com 2 pastas excluídas não fica mais lento que sem exclusão; busca continua abaixo de 200 ms. Atualizar D38 no Spec (§9).

**Riscos.** A exclusão tem muitos pontos de entrada e é fácil esquecer um: listar todos antes e cobrir cada um com teste. `==` aparece em texto comum (comparações em prosa técnica): seguir a regra do Obsidian de exigir par fechado na mesma linha.

### 0.1.5 — Links inteligentes

**Objetivo.** Digitar `[[` e escolher a nota, achar menções sem link, citar e embutir trechos, e espiar um link sem sair de onde se está.

**Reúne** as antigas 0.1.6 e 0.1.7 (consolidação de 2026-12-15, P14). Cada parte abaixo mantém itens, decisões, testes e critério de pronto; a versão só fecha com todas as partes prontas e os portões de §5 sobre o conjunto.

Esforço: 18 a 20 dias.

#### Parte 1 — Escrever links sem lembrar nomes (antes 0.1.6)

**Objetivo.** Digitar `[[` e escolher a nota; achar onde uma nota é citada sem link.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Autocompletar links | alta | médio | 6 a 7 dias | Notas e títulos; blocos (`^`) na 0.1.5 |
| Menções sem link | alta | pequeno | 3 dias | |

Esforço: 9 a 10 dias.

**Decisões a fixar**

1. A lista abre ao digitar `[[` em Live e Fonte, junto ao cursor. Fecha com Esc, ao sair do `[[…` ou ao apagar o `[[`. Enter e Tab aceitam; setas navegam; continuar digitando filtra.
2. Fonte das sugestões: notas e apelidos do índice, filtrados por `search::match_files` (sem diferenciar acentos nem maiúsculas), no máximo 50. Depois de `#`, os títulos da nota escolhida. Depois de `|`, nada.
3. O texto inserido vem de `links/write.rs`, respeitando `link_format` e `link_style`. Com estilo Markdown, `[[` continua sendo o gatilho e o resultado é `[nome](caminho.md)`. Os `]]` só são acrescentados se não estiverem lá.
4. Nome inexistente aparece como "Criar…": insere o link e nada mais. A nota nasce no primeiro clique, pelo fluxo que já existe (`offer_to_create`).
5. O editor não conhece o índice: recebe um provedor de sugestões, como recebe os resolvedores de imagem e embed. A detecção do contexto (o que está sendo digitado e que trecho será trocado) é função pura no core.
6. Menções: procura o nome da nota e os apelidos como palavra inteira, sem diferenciar maiúsculas, fora de código, de links e do frontmatter, em todas as notas menos a própria e as de pastas excluídas. Calculada só quando a seção é aberta; no máximo 200 resultados, com "mostrar mais".
7. "Vincular" troca o trecho pelo link (texto original como apelido quando difere), pela API de edição das vistas (`Workspace::edit_note`). Com a nota aberta, a troca entra no desfazer dela.

**Onde mexer.** Core: novo `links/complete.rs` (contexto), novo `search/mentions.rs`. App: novo `editor/complete.rs` (lista e teclado), `editor/mod.rs` (provedor), `workspace/linking.rs` só para ligar o provedor, `workspace/views/backlinks.rs` (seção nova), `locales/`.

**Testes**

- Unitários: contexto em `[[`, `[[nota#`, `[[nota|`, dentro de código, com `]]` já presente, com texto antes e depois; menções com acento, apelido, palavra parcial (não casa), dentro de link (não casa).
- Integração (`tests/editor/`): digitar `[[pro`, Enter, e conferir o texto nos três formatos; Esc mantém o que foi digitado; "Criar…" não cria arquivo; digitar com a lista aberta não perde tecla. (`tests/shell/`): "Vincular" altera a nota de origem e a menção some da lista.

**Pronto quando.** `[[atl` + Enter insere `[[Projeto Atlas]]` sem tirar as mãos do teclado; `[[Projeto Atlas#dec` oferece o título "Decisões"; o painel de backlinks mostra a menção "projeto atlas" e "Vincular" a transforma em `[[Projeto Atlas|projeto atlas]]`.

**Portões específicos.** G8: com 10 mil notas, a lista atualiza a cada tecla sem atraso perceptível e as menções saem em até 200 ms, ou em segundo plano com indicador. V5: toda a lista operável pelo teclado. **Verificação manual:** digitar `[[ação` com teclas mortas (ABNT2 e internacional), já que as teclas mortas nunca tiveram teste manual (Spec §4).

**Riscos.** A lista flutuante pode disputar o foco com a entrada de texto e com o IME. Nomes curtos ("A", "Notas") geram muitas menções falsas: o limite de 200 contém o custo, não o ruído.

#### Parte 2 — Citar trechos e espiar links (antes 0.1.7)

**Objetivo.** Linkar e embutir um parágrafo, e conferir um link sem sair de onde se está.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Referências a blocos e seções | alta | médio | 4 a 5 dias | Navegação, embeds e renomear já existem (§2.2) |
| Prévia ao passar o mouse | alta | pequeno | 5 dias | Cinco superfícies: nota, backlinks, busca, tarefas, grafo |

Esforço: 9 a 10 dias.

**Decisões a fixar**

1. Um id de bloco é `^` seguido de letras, dígitos e hífen, no fim do parágrafo ou do item de lista, precedido de espaço. Id numa linha própria logo abaixo do bloco (tabela, citação): **a verificar** na ajuda do Obsidian e seguir.
2. Um leitor só de `^id`, no core, usado por links, embeds e tarefas (hoje `tasks/syntax.rs` tem o seu). `section()` e `heading()` saem de `workspace/linking.rs` para o core (R1, R4).
3. O bloco é o parágrafo ou o item inteiro, não só a linha do id. Hoje `section()` devolve só a linha.
4. No live preview o `^id` fica oculto fora do bloco sob o cursor.
5. Chegar por `[[nota#^id]]` ou `[[nota#Título]]` destaca o trecho por cerca de 1 segundo, com a decoração que a busca na nota já usa.
6. Autocompletar depois de `^`: lista os blocos da nota escolhida pelo começo do texto. Escolher um bloco sem id acrescenta ` ^xxxxxx` (6 letras e dígitos) na nota de destino. Com salvamento manual, a alteração segue a regra que o renomear já segue (pergunta antes de regravar).
7. Prévia: abre depois de 400 ms parado sobre o link em Leitura; em Live só com Ctrl. Mostra a nota num `MarkdownEditor` em modo Leitura (R1), rolada até o título ou bloco. Clicar abre a nota. Fecha ao sair. Opção global `editor.hover_preview` (padrão ligada).
8. O texto da prévia vem do índice, não do disco. Uma instância de editor é reaproveitada entre prévias. Embeds dentro da prévia respeitam o limite de profundidade que já existe.

**Onde mexer.** Core: novo `links/blocks.rs`; `preview/display.rs` (ocultar o id); `links/complete.rs` (contexto `^`); `tasks/syntax.rs` (usar o leitor comum). App: `workspace/linking.rs` (encolhe), novo `workspace/hover_preview.rs`, `editor/mouse.rs` (evento de pairar), `editor/complete.rs`, `workspace/views/backlinks.rs`, `workspace/views/search.rs`, `views/task_panel/`, `views/graph/input.rs`.

**Testes**

- Unitários: ids válidos e inválidos, parágrafo de várias linhas, item de lista com filhos, id dentro de código; intervalo do bloco; geração de id sem colisão na nota; renomear com `#^id` (acrescentar ao teste existente).
- Integração: `![[nota#^id]]` mostra o parágrafo inteiro; clicar em `[[nota#^id]]` leva ao bloco; autocompletar cria o id na outra nota e o link funciona; a prévia abre, mostra o trecho certo e fecha; link sem destino dentro da prévia tem o estilo da 0.1.4.

**Pronto quando.** O exemplo do documento funciona de ponta a ponta: `Decidimos lançar a v0.7 em março. ^decisao` numa nota e `![[Reunião 2026-12-08#^decisao]]` em outra, com o `^decisao` oculto na leitura; Ctrl + mouse sobre um link no Live mostra a nota.

**Portões específicos.** V6: a prévia usa o componente de popover do GPUI Kit, se houver (**a verificar**). G8: pairar sobre links em sequência não acumula editores nem memória.

**Riscos.** Posicionar e fechar a prévia sem piscar perto das bordas. Alterar outra nota a partir do autocompletar é uma escrita que o usuário não vê: mostrar aviso com o nome da nota alterada.

### 0.1.6 — Editor: callouts, dobras e Properties

**Objetivo.** Callouts, títulos e listas que se recolhem, frontmatter editável sem YAML e opções do editor.

**Reúne** as antigas 0.1.8 e 0.1.9 (consolidação de 2026-12-15, P14). Cada parte abaixo mantém itens, decisões, testes e critério de pronto; a versão só fecha com todas as partes prontas e os portões de §5 sobre o conjunto.

Esforço: 20 dias.

#### Parte 1 — Callouts e dobras (antes 0.1.8)

**Objetivo.** Callouts com cor, ícone e recolhimento; títulos e listas que se recolhem.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Callouts | alta | médio | 5 dias | |
| Dobrar títulos e listas | média | pequeno | 5 dias | Sobe por dividir o mecanismo de esconder trechos; maior que o previsto por causa do cursor |

Esforço: 10 dias.

**Decisões a fixar**

1. Callout: primeira linha de uma citação no formato `> [!tipo]`, com `-` ou `+` opcional e título opcional. Tipo sem diferenciar maiúsculas.
2. Tipos e apelidos do Obsidian, em 13 grupos: note; abstract (summary, tldr); info; todo; tip (hint, important); success (check, done); question (help, faq); warning (caution, attention); failure (fail, missing); danger (error); bug; example; quote (cite). Desconhecido usa o estilo de note. Lista **a conferir** com a ajuda do Obsidian na implementação.
3. Cada grupo tem cor (claro e escuro) em `theme/mod.rs` e ícone do conjunto do GPUI Kit (**a verificar** se há ícone para os 13).
4. `-` nasce recolhido, `+` aberto; ambos alternam com clique. O clique **não altera o arquivo** (C6) e o estado não é salvo: ao reabrir vale o que está escrito.
5. Dobra de título: esconde até o próximo título de nível igual ou maior. Dobra de lista: esconde os filhos do item.
6. Estado das dobras por nota em `.scriba/session.json`: `folds: { "caminho.md": [linhas] }`, para as 200 notas mais recentes. Ao abrir, linha que deixou de ser título ou item com filhos é descartada.
7. Cursor: as setas pulam o trecho dobrado; busca, link para dentro, desfazer e "ir para" expandem. Copiar uma seleção que atravessa a dobra leva o texto escondido.
8. Vale em Live e Leitura. Em Fonte não há dobra.
9. Comandos `editor.fold_all` (Ctrl+Shift+[), `editor.unfold_all` (Ctrl+Shift+]), `editor.fold_toggle` (sem atalho padrão). **Verificado** no código do GPUI (`keyboard.rs`): o Windows entrega Ctrl+Shift+[ como a tecla `{` com só ctrl (o shift se funde ao caractere). `KeyBinding::load` passa `ctrl-shift-[` e `ctrl-shift-]` pelo mapeador do layout ativo, que os leva às mesmas teclas; vale para EUA, EUA-Internacional e ABNT2 (a tecla rotulada `[` / `]`). Trocar de layout com o app aberto não é acompanhado. Os comandos agem só em títulos; callouts `-` / `+` seguem o clique. Conferir à mão no ABNT2 quando houver máquina.
10. A seta de recolher aparece ao pairar. Alça, linhas-guia e "Copiar" ficam para a 0.1.7.

**Onde mexer.** Core: novo `preview/callouts.rs`; `preview/blocks.rs` e `preview/units.rs` (unidade de callout). App: novo `editor/fold.rs` (conjunto de dobras que acompanha as edições), novo `editor/render/callout.rs`, `editor/navigation.rs`, `editor/blocks.rs` só para a seta, `theme/mod.rs`, `settings/mod.rs` e `workspace/store.rs` (sessão), `commands/shell.rs`, `locales/`.

**Testes**

- Unitários: reconhecimento de callout (tipos, apelidos, `-`, `+`, sem título, aninhado, tipo desconhecido, `[!x]` fora da primeira linha); intervalo de dobra de título e de lista; dobras deslocadas por inserção e remoção antes, dentro e depois.
- Integração (`tests/editor/`): clicar recolhe e não muda o arquivo; cursor atravessa a dobra; busca dentro de dobra expande; recolher tudo e expandir tudo; estado volta ao reabrir a nota; byte a byte sem alteração depois de dobrar e desdobrar.

**Pronto quando.** O exemplo `> [!warning]- Atenção` aparece recolhido, com cor e ícone, abre com um clique e mostra a marcação quando o cursor entra; uma ata longa recolhida por títulos cabe numa tela e continua editável.

**Portões específicos.** G8: digitar em nota de 1 MB com 50 dobras ativas. V3: as 13 cores legíveis nos dois temas, com contraste conferido.

**Riscos.** É a mudança mais invasiva no editor próprio desde o live preview: trechos escondidos mexem com navegação, seleção e geometria (IME). Se a dobra de listas ameaçar o prazo, entregar títulos e callouts e deixar listas para a 0.1.7, junto dos controles.

#### Parte 2 — Properties e opções do editor (antes 0.1.9)

**Objetivo.** Editar o frontmatter sem escrever YAML, e ajustar o editor aos hábitos de quem escreve.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Painel de Properties | alta | médio | 7 dias | Há visualização só leitura e gravação de uma chave (§2.2) |
| Opções do editor | média | pequeno | 3 dias | Continuação de listas já existe |

Esforço: 10 dias.

**Decisões a fixar**

1. Tipos em `.scriba/types.json`: `{ "types": { "prazo": "date", "horas": "number" } }`. Valores: `text`, `list`, `number`, `checkbox`, `date`, `datetime`. Valem para o vault inteiro.
2. Chave sem tipo registrado: o tipo é deduzido do valor. Tipos fixos: `tags` e `aliases` são lista; as chaves de evento (`start`, `end`, `repeat`, `reminder`) seguem o formato que `time::frontmatter` já entende.
3. Um leitor e um gravador de frontmatter, num módulo próprio do core, no lugar dos dois de hoje (R1). Primeiro passo da versão, com os testes existentes como rede.
4. Editar uma propriedade reescreve só aquela chave: ordem, comentários, aspas e fins de linha das outras ficam como estavam. Valor que o leitor não entende (mapa aninhado, texto de várias linhas) aparece cru, só leitura, e se edita na Fonte.
5. Cada edição é uma edição do buffer da nota: entra no desfazer e no autosave como qualquer outra.
6. Interface: linhas editáveis no Live; só leitura na Leitura; YAML cru na Fonte. Adicionar, remover, renomear chave e trocar tipo por menu. Nota sem frontmatter: comando `properties.add` (Ctrl+;) cria o bloco.
7. Campos: texto, etiquetas para lista, número, caixa de seleção, seletor de data e de data-hora. Os mesmos componentes do GPUI Kit que `views/event_dialog.rs` já usa (`DatePicker`, `Input`).
8. Opções globais novas em `editor`: `line_numbers` (só Fonte; padrão desligado), `auto_pair` (ligado), `indent_with` (`"tab"` ou `"spaces"`; padrão `"tab"`, o comportamento atual), `indent_size` (4), `default_mode` (`"live"`), `properties` (`"visible"`, `"hidden"`, `"source"`).
9. Fechamento automático: `(`, `[`, `{`, crase e aspas. Com seleção, envolve. Digitar o fecho pula por cima. Backspace no par vazio apaga os dois. Com `[[` o resultado é `[[]]` com o cursor no meio, e o autocompletar da 0.1.5 precisa conviver com os `]]` já presentes.

**Onde mexer.** Core: novo `frontmatter/` (leitura, gravação, tipos), substituindo `links/frontmatter.rs` e `time/frontmatter.rs`. App: `editor/render/properties.rs` (vira editável), novo `editor/pairs.rs`, `editor/render/mod.rs` (números de linha), `editor/buffer.rs` (recuo), `workspace/store.rs` (`types.json`), `settings/mod.rs`, `settings_page.rs`, `locales/`.

**Testes**

- Unitários: gravar cada tipo e reler; trocar uma chave entre dez sem mexer nas outras (bytes iguais fora da linha alterada); CRLF; lista em linha e em bloco; valor não suportado intocado; dedução de tipo; pares (envolver, pular, apagar, dentro de código).
- Integração: editar data pelo seletor muda o arquivo e o calendário enxerga o evento; desfazer devolve o YAML anterior; opção "ocultas" esconde o bloco; números de linha na Fonte com linha quebrada contam uma vez; `[[` com fechamento automático mais autocompletar produz um link só.

**Pronto quando.** Com o exemplo do documento (status, tags, prazo, publicado, horas), cada valor é editado no campo do seu tipo e o arquivo muda só na linha tocada; um evento criado pelo painel aparece no calendário; as seis opções novas estão nas configurações e têm efeito sem reiniciar.

**Portões específicos.** V5: Tab percorre os campos, seta para cima na primeira linha do corpo entra nas propriedades. G3: os testes de `time/frontmatter_tests.rs` e de `links/tests` passam sem alteração depois da unificação.

**Riscos.** Unificar os dois leitores pode mudar como eventos e tags são lidos em casos de borda. Regravar YAML sem parser completo é o ponto frágil: na dúvida, o valor fica só leitura.

### 0.1.7 — Painéis, abas e edição

**Objetivo.** Painéis com cabeçalho e ações, abas fixadas, colar já formatado, extrair e mesclar notas, controles ao passar o mouse.

**Reúne** as antigas 0.1.10 e 0.1.11 (consolidação de 2026-12-15, P14). Cada parte abaixo mantém itens, decisões, testes e critério de pronto; a versão só fecha com todas as partes prontas e os portões de §5 sobre o conjunto.

Esforço: 18 a 20 dias.

#### Parte 1 — Painéis e abas (antes 0.1.10)

**Objetivo.** Cada painel mostra onde a nota está e reúne as ações dela; abas importantes ficam protegidas.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Cabeçalho do painel | média | pequeno | 3 dias | Traz os botões de voltar e avançar |
| Título dentro da nota | média | pequeno | 2 dias | |
| Abas fixadas | média | pequeno | 2 a 3 dias | Cria o menu de contexto da aba e "Fechar outras" (§2.3) |
| Painel de links de saída | média | pequeno | 2 dias | |

Esforço: 8 a 10 dias.

**Decisões a fixar**

1. Cabeçalho de 32 px por painel: voltar e avançar; caminho com pastas clicáveis (revela na árvore); troca de modo; menu ⋯. Clique longo ou clique direito em voltar/avançar lista o histórico.
2. A troca de modo sai da barra de status e vai para o cabeçalho (não fica nos dois lugares).
3. O menu ⋯ chama comandos que já existem (renomear, favoritar, mostrar no explorador) e ganha os que faltam no registro: `note.move`, `note.copy_path`. "Exportar" entra na 0.1.10.
4. Título dentro da nota: campo acima das propriedades, no tamanho de título. Enter ou sair do campo renomeia pelo fluxo atual (validação de `FsError`, atualização de links, pergunta com salvamento manual). Caractere inválido é recusado ao digitar. Esc restaura. Opção global `editor.inline_title` (ligada).
5. Aba fixada: vai para a esquerda, troca o botão de fechar por um alfinete, fica fora de "Fechar outras" e de "Fechar à direita"; Ctrl+W não a fecha (**a verificar** o que o Obsidian faz e seguir); link clicado nela abre em aba nova.
6. Sessão: `PaneSession` ganha `pinned: [caminhos]`, ao lado de `tabs`, para arquivos antigos continuarem válidos.
7. Menu de contexto da aba: Fixar ou Desafixar, Fechar, Fechar outras, Fechar à direita, Dividir. Comandos `tab.pin`, `tab.close_others`, `tab.close_right`.
8. Links de saída: vista no painel direito com três grupos: resolvidos, não resolvidos (botão "Criar", pelo fluxo existente) e nomes de outras notas citados sem link (botão "Vincular", reaproveitando `search/mentions.rs` no sentido inverso).

**Onde mexer.** Novo `workspace/pane_header.rs`; novo `workspace/tab_menu.rs`; novo `workspace/views/outgoing.rs`; `workspace/render.rs` (encaixar o cabeçalho, tirar o modo da barra de status); `workspace/tabs.rs`; `workspace/panes.rs`; `workspace/note_view.rs` (título); `settings/mod.rs`; `commands/shell.rs`; core `search/mentions.rs` (sentido inverso); `locales/`.

**Testes**

- Unitários: ordem das abas com fixadas; "fechar outras" poupa as fixadas; menções no sentido inverso.
- Integração (`tests/shell/`): renomear pelo título atualiza arquivo, aba e links; nome inválido é recusado; fixar, reabrir o vault e a aba volta fixada; link em aba fixada abre outra aba; clicar numa pasta do caminho a revela na árvore; "Criar" no painel de saída cria a nota e o link passa a resolvido.

**Pronto quando.** O cabeçalho mostra `← →  Projetos › Roteiro v0.7   Live   ⋯` e cada parte funciona; editar o título renomeia o arquivo; "Fechar outras" deixa só as fixadas e a atual.

**Portões específicos.** V5: cabeçalho e menu da aba alcançáveis pelo teclado. V6: altura do cabeçalho coerente com a dos cabeçalhos das vistas laterais (36 px em `workspace/views/mod.rs`); escolher um valor só.

**Riscos.** Mais uma faixa fixa tira altura do texto em telas pequenas: medir em 1366×768 com zoom de 125%.

#### Parte 2 — Colar, reorganizar e controles do editor (antes 0.1.11)

**Objetivo.** Colar entra já formatado, notas grandes se quebram com um comando, e os controles aparecem só onde o mouse está.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Colar com inteligência | média | pequeno | 4 dias | Imagem e HTML dependem do que o GPUI expõe |
| Extrair e mesclar notas | média | médio | 4 dias | |
| Controles ao passar o mouse | média | pequeno | 2 dias | A seta já veio na 0.1.6 |

Esforço: 10 dias.

**Decisões a fixar**

1. URL colada sobre seleção vira `[seleção](url)`. Só `http:`, `https:` e `mailto:`, os mesmos esquemas que o Scriba abre.
2. Imagem da área de transferência é gravada como PNG na pasta de anexos (0.1.4), com o nome de P4, e entra como `![[arquivo.png]]` ou no estilo Markdown, conforme `link_style`. O crate `image` já está no projeto. **A verificar** se o GPUI Kit 0.13 entrega imagem da área de transferência no Windows e no Linux.
3. HTML colado vira Markdown: **a verificar** se o GPUI entrega o formato HTML. Se não entregar, vale P5. Conversor: dependência nova (R6) ou conversão mínima própria (negrito, itálico, links, listas, títulos, código); decidir depois de ver o que um artigo colado do navegador realmente traz.
4. Ctrl+Shift+V (`editor.paste_plain`) cola só o texto.
5. Arquivo arrastado da árvore para o editor vira link (`links/write.rs`). Arquivo de imagem arrastado de fora do aplicativo é copiado para a pasta de anexos (**a verificar** o evento de soltar arquivos externos no GPUI).
6. "Extrair para nova nota" (`note.extract`): pede o nome, cria a nota com o trecho, deixa link ou embed no lugar (escolha no diálogo). O frontmatter da origem não é copiado. Ctrl+Z na origem devolve o trecho; a nota criada fica, e um aviso diz isso.
7. "Mesclar com outra nota" (`note.merge`): escolhe o destino pelo quick switcher; o corpo da nota atual vai para o fim do destino; os links que apontavam para ela passam a apontar para o destino; a original vai para a lixeira do sistema. O frontmatter da original é descartado, e o diálogo de confirmação lista as chaves que se perdem. Não há desfazer além da lixeira; o diálogo diz isso.
8. Redirecionar links na mesclagem reaproveita `links/rename.rs` (R1), com a variante "o destino já existe".
9. Controles: linhas verticais finas entre itens do mesmo nível; ao pairar num item, alça e seta; ao pairar num bloco de código, botão "Copiar". A alça arrasta um item de lista com os filhos, dentro da nota. No teclado: `editor.move_item_up` (Alt+↑), `editor.move_item_down` (Alt+↓), `editor.copy_code_block`.

**Onde mexer.** `editor/clipboard.rs`; novo `editor/paste.rs` (o que fazer com o conteúdo; a parte pura no core, `scriba-core/src/paste.rs`); novo `workspace/attachments.rs` (onde gravar, nome sem colisão); novo `workspace/refactor.rs` (extrair e mesclar); `scriba-core/src/links/rename.rs`; novo `editor/render/controls.rs`; `editor/blocks.rs` (mover item); `workspace/file_tree.rs` (arrasto); `locales/`.

**Testes**

- Unitários: URL sobre seleção, sobre nada, texto que parece URL e não é; nome de anexo com colisão; conversão de HTML (se entrar); edições de mesclagem para links com apelido, fragmento e embed; mover item com filhos e renumerar.
- Integração: colar imagem cria o arquivo na pasta configurada, nos quatro modos, e o embed aparece; extrair cria a nota, troca o trecho e Ctrl+Z o traz de volta; mesclar atualiza os links de uma terceira nota e manda a original para a lixeira; "Copiar" põe o código na área de transferência.

**Pronto quando.** Os três exemplos do documento funcionam: `[documentação do GPUI](https://github.com/zed-industries/gpui)` ao colar sobre a seleção, a imagem colada na pasta de anexos, e um parágrafo de "Projeto Atlas" virando `[[Ideias de onboarding]]`.

**Portões específicos.** G5: decisão do conversor de HTML registrada. **Verificação manual:** colar de um navegador e de um editor de imagens no Windows; no Linux, só na 0.2.0.

**Riscos.** As três capacidades "a verificar" do GPUI (imagem, HTML, arquivos externos) decidem o tamanho do item. Mesclar apaga uma nota: a confirmação e a lixeira são a rede.

### 0.1.8 — Interface configurável

**Objetivo.** Paleta, configurações, barra de status e workspaces mais úteis; cores por tokens e ribbon e barra de status ao gosto do usuário.

**Reúne** as antigas 0.1.12 e 0.1.16 (consolidação de 2026-12-15, P14). Cada parte abaixo mantém itens, decisões, testes e critério de pronto; a versão só fecha com todas as partes prontas e os portões de §5 sobre o conjunto.

Esforço: 16 a 19 dias.

#### Parte 1 — Interface que se adapta (antes 0.1.12)

**Objetivo.** Os comandos de sempre ficam à mão, as configurações se acham por busca, a barra de status informa mais, e a arrumação da janela ganha nome.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Paleta com fixados e recentes | média | pequeno | 2 dias | |
| Busca nas configurações | média | pequeno | 1,5 dia | |
| Barra de status útil | média | pequeno | 2 dias | Indicadores de tempo já existem (§2.2) |
| Workspaces | média | médio | 4 dias | Antes, levar as barras laterais para a sessão (§2.3) |

Esforço: 9 a 10 dias.

**Decisões a fixar**

1. Paleta: `palette.pinned` e `palette.recent` (até 10) no `settings.json` global. Sem texto digitado: fixados, recentes, depois o resto. Fixar pelo ícone da linha e pelo teclado (proposta: Ctrl+Shift+Enter na linha selecionada).
2. Busca nas configurações: campo no topo; procura no nome e no texto de ajuda, no idioma em uso e em inglês, sem diferenciar acentos (`search/fold.rs`); seções sem resultado somem; o termo aparece destacado. **A verificar** se o componente de configurações do GPUI Kit já traz busca (R1).
3. Barra de status: com seleção, "3 de 182 palavras" e caracteres; tempo de leitura a 200 palavras por minuto; contagem de backlinks, que abre o painel ao clicar; os indicadores de rastreio e pomodoro ganham pausa no clique, como o cronômetro já tem. As contagens vêm de `text_stats.rs` (0.1.4).
4. Sessão: `VaultSession` passa a guardar `left_open`, `right_open`, `left_view`, `right_view`.
5. Workspaces em `.scriba/workspaces.json`: `{ "active": "Escrita", "workspaces": { "Escrita": { … } } }`. Cada um guarda o que a sessão guarda (painéis, abas, fixadas, nota ativa, barras laterais, pastas abertas), sem o histórico de navegação.
6. Salvar é explícito ("Salvar workspace"); mudar a arrumação depois não altera o workspace salvo. Trocar de workspace passa pelo mesmo cuidado com notas não salvas que trocar de vault (`with_saved`).
7. Comandos `workspace.save`, `workspace.load`, `workspace.delete`; menu na barra de status com o nome do workspace ativo.

**Onde mexer.** `workspace/palette.rs`; `settings_page.rs` e `i18n/mod.rs` (consulta na outra língua); novo `workspace/status_bar.rs` (sai de `workspace/render.rs`, que está perto do limite); `views/indicators.rs`; novo `workspace/workspaces.rs`; `workspace/store.rs`; `settings/mod.rs`; `commands/shell.rs`; `locales/`.

**Testes**

- Unitários: ordem da paleta vazia; recentes sem repetição e com limite; filtro das configurações com acento e em inglês; tempo de leitura; ida e volta de `workspaces.json` com chave desconhecida.
- Integração: executar um comando o põe nos recentes; fixado sobrevive a reinício; buscar "fonte" deixa só as três opções de fonte; selecionar texto muda a contagem; salvar dois workspaces, trocar e conferir abas, divisões e barras laterais; trocar com nota não salva em modo manual pergunta.

**Pronto quando.** Os quatro exemplos do documento são reproduzíveis: paleta vazia com "Fixados" e "Recentes"; `fonte →` três resultados; a barra `3 de 182 palavras · 1 min de leitura · … · 3 backlinks`; e `Workspaces: Escrita · Planejamento · Revisão` trocando a janela inteira.

**Portões específicos.** V5: fixar na paleta sem mouse. G8: a contagem da seleção não pesa na digitação em nota de 1 MB (calcular só quando a seleção muda).

**Riscos.** Restaurar um workspace reabre muitas abas de uma vez; notas que sumiram são ignoradas sem aviso, como a sessão já faz.

#### Parte 2 — Cores e barras ao gosto do usuário (antes 0.1.16)

**Objetivo.** Trocar as cores por um arquivo e escolher o que aparece na ribbon e na barra de status.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Cores por tokens | média | médio | 5 a 6 dias | |
| Ribbon e barra de status configuráveis | baixa | pequeno | 2 a 3 dias | |

Esforço: 7 a 9 dias.

**Antes de codar: Spec.** D21 é ampliada (texto proposto em §9).

**Decisões a fixar**

1. `theme.json` na pasta de configuração global, ao lado de `settings.json`: `{ "light": { … }, "dark": { … } }`.
2. Tokens (C1): `background`, `foreground`, `muted`, `border`, `accent`, `link`, `heading`, `highlight`, `selection`, `code_background`, `sidebar`, `status_bar`, e um por grupo de callout (`callout_note` … `callout_quote`, 13). A lista fecha na implementação, a partir do que a paleta de `theme/mod.rs` tiver depois da 0.1.6.
3. Só `#rrggbb` (`theme::parse_hex` já valida assim). Token ausente usa o padrão; valor inválido usa o padrão e gera um aviso único, listado também nas configurações. Token desconhecido é ignorado. O aplicativo nunca regrava o arquivo.
4. Precedência do destaque: `theme.json`, depois a cor escolhida nas configurações, depois o padrão. Com o token presente, as configurações mostram "definido em theme.json".
5. O arquivo é vigiado com o `notify`, que já está no projeto; a mudança vale em até 1 segundo, sem reiniciar.
6. Comando "Criar theme.json de exemplo": grava o arquivo com todos os tokens nos valores padrão, só se ele não existir. "Abrir pasta de configurações": o documento diz que o comando existe; achei a função (`app::settings_file`) e um botão nas configurações; **a verificar** se está na paleta.
7. Sem CSS, sem seletores, sem fontes nem tamanhos no arquivo: só cores.
8. Ribbon e barra de status no `settings.json` global: `ribbon: ["files", "search", …]` e `status_bar: ["saved", "indicators", "cursor", "words", "reading_time", "backlinks", "workspace"]`. A ordem da lista é a ordem na tela; o que não está na lista fica oculto; id desconhecido é ignorado; vista nova, de uma versão futura, entra no fim.
9. Interface: clique direito na ribbon e na barra de status abre o menu com caixas de seleção e "mover para cima" e "mover para baixo"; a mesma lista fica nas configurações, para quem usa só o teclado.

**Onde mexer.** Novo `theme/tokens.rs` (leitura, validação, mescla com o padrão); `theme/mod.rs`; novo `theme/watch.rs`; `workspace/render.rs` (trilho); `workspace/status_bar.rs`; `settings/mod.rs`; `settings_page.rs`; `locales/`. `Spec.md`.

**Testes**

- Unitários: arquivo completo, parcial, vazio, malformado, com valor inválido, com token desconhecido; precedência do destaque; contraste do texto sobre o destaque (`readable_foreground`, que já existe); ordem e filtro da ribbon com ids desconhecidos.
- Integração: gravar o arquivo muda a cor com o aplicativo aberto; arquivo quebrado mantém o tema e avisa uma vez; ocultar um ícone da ribbon sobrevive a reinício; o comando da vista oculta continua na paleta.

**Pronto quando.** O exemplo `{ "light": { "accent": "#1b4ed8", "highlight": "#fff1a1" } }` muda as duas cores no tema claro com o aplicativo aberto; apagar o arquivo volta ao padrão; a ribbon mostra só `files, tasks, calendar` quando configurada assim.

**Portões específicos.** V3: um `theme.json` de alto contraste e um de baixo contraste, para ver se algum texto some. V6: confirmar que nenhuma vista usa cor fora da paleta (busca por literais de cor no código).

**Riscos.** Tokens que não mapeiam um para um no tema do GPUI Kit. Um arquivo que deixa o texto ilegível: "apagar o arquivo volta ao padrão" precisa estar na ajuda das configurações.

### 0.1.9 — Consultas e Bases

**Objetivo.** Blocos `query` e `tasks` mostram resultado; arquivos `.base` abrem como tabela editável, com resumos e embutidos em notas.

**Reúne** as antigas 0.1.13, 0.1.14 e 0.1.15 (consolidação de 2026-12-15, P14). Cada parte abaixo mantém itens, decisões, testes e critério de pronto; a versão só fecha com todas as partes prontas e os portões de §5 sobre o conjunto.

Esforço: 25 a 28 dias.

#### Parte 1 — Blocos de consulta (antes 0.1.13)

**Objetivo.** Blocos `query` e `tasks` de vaults do Obsidian mostram resultado em vez de código.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Blocos de consulta | média | médio | 7 a 8 dias | Inclui a exclusão `-palavra`, que a busca não tem (§2.3) |

Esforço: 7 a 8 dias.

**Antes de codar: Spec.** D36 é reaberta e reescrita (texto proposto em §9). Sem isso o item contradiz uma decisão em vigor.

**Decisões a fixar**

1. `query`: a sintaxe da busca do Scriba (termos, `"frase"`, `tag:`, `path:`) mais `-termo`, que passa a valer também no painel de busca. Operadores só do Obsidian (`file:`, `line:`, expressões regulares) viram aviso.
2. `tasks`, uma instrução por linha:

   | Instrução | Significado |
   |---|---|
   | `done`, `not done` | Estado |
   | `due before DATA`, `due after DATA`, `due on DATA` | Prazo; DATA é `AAAA-MM-DD`, `today` ou `tomorrow` |
   | `path includes TEXTO` | Caminho da nota |
   | `group by note`, `group by date`, `group by priority` | Agrupamento do painel de tarefas; `filename` e `due` aceitos como sinônimos de `note` e `date` |

3. Linha que o Scriba não entende vira aviso dentro do bloco, e as outras continuam valendo.
4. O resultado aparece no Live (com o cursor fora do bloco) e na Leitura; com o cursor dentro, aparece o código. Até 50 linhas, com "mais N".
5. Tarefas do resultado têm caixa de seleção que grava na nota de origem (`tasks/write.rs`); clicar no texto abre a nota na linha.
6. O resultado se refaz quando o índice muda. A consulta roda fora da thread da interface, com cache por consulta e época do índice.
7. O editor recebe do aplicativo um renderizador por linguagem de bloco de código. Já nasce com dois usos (`query`, `tasks`); `base` será o terceiro.
8. Nada de kanban nem de consultas fora desses blocos: o painel de tarefas continua com filtros fixos.

**Onde mexer.** Core: `search/query.rs` e `search/mod.rs` (exclusão); novo `tasks/block_query.rs` (leitura das instruções, traduzidas para `tasks::query`); `tasks/query.rs` (predicados que faltarem). App: novo `editor/render/code_view.rs` (registro de renderizadores); novo `workspace/query_blocks.rs` (resultados); `locales/`. `Spec.md`.

**Testes**

- Unitários: `-termo` sozinho, com frase, com `tag:`; cada instrução de `tasks`, linhas vazias, maiúsculas, instrução desconhecida; datas relativas com "hoje" injetado.
- Integração: nota com bloco `tasks` mostra as tarefas certas; marcar uma grava na outra nota e ela some de `not done`; criar uma tarefa em outra nota atualiza o bloco; linha inválida mostra o aviso e o resto funciona; o arquivo da nota com o bloco não muda.

**Pronto quando.** O exemplo do documento (`not done`, `due before 2026-12-15`, `group by note`) lista as tarefas agrupadas por nota, nas duas visualizações, e continua sendo um bloco de código intacto no arquivo.

**Portões específicos.** G8: nota com 5 blocos num vault de 10 mil notas: cada consulta em até 200 ms e a digitação na nota sem atraso.

**Riscos.** A sintaxe do plugin Tasks é muito maior que o subconjunto: o aviso por linha precisa deixar claro que o resultado pode estar mais largo que no Obsidian.

#### Parte 2 — Bases I: consulta e tabela (antes 0.1.14)

**Objetivo.** Abrir um arquivo `.base` e ver a tabela filtrada e ordenada, sem editar.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Bases (parte 1 de 2) | média | grande | 10 dias | |

Esforço: 10 dias.

**Antes de codar: Spec.** §5 passa a listar Bases em "Dentro", com o escopo de P7 (§9).

**Decisões a fixar**

1. P6 (leitor de YAML) e P7 (só tabela; a interface não regrava o `.base`).
2. A sintaxe do `.base` é a do Obsidian, **a conferir** na ajuda oficial (obsidian.md/help/bases) no primeiro dia. Este plano não fixa a gramática de memória.
3. Subconjunto pretendido de filtros: árvores `and`, `or`, `not`; comparações de propriedade com literal (`==`, `!=`, `>`, `>=`, `<`, `<=`); `file.inFolder("…")`, `file.hasTag("…")`; teste de vazio e de "contém". Propriedades de arquivo: `file.name`, `file.path`, `file.folder`, `file.mtime`, `file.ctime`, `file.tags`. Fórmulas ficam fora.
4. Filtro que o Scriba não entende: a visão mostra **erro no lugar das linhas**. Ignorar um filtro mostraria dados errados com cara de certos.
5. Índice: as propriedades passam a ser guardadas com chave e valor tipado. Se o cache SQLite guardar propriedades, o esquema sobe de 1 para 2 e o cache é refeito (ele é descartável, D2). **A verificar** o que o cache guarda hoje.
6. Um `.base` abre numa aba própria, com a tabela e um botão para ver o texto (o editor em modo Fonte). Ordenar clicando na coluna vale até fechar a aba.
7. Tabela: o componente do GPUI Kit, com linhas virtuais (**a verificar** o comportamento com 10 mil linhas).
8. Comando `base.new`: cria um `.base` com um modelo mínimo e o abre em texto.

**Onde mexer.** Core: novo `bases/` (`model.rs`, `parse.rs`, `filter.rs`, `eval.rs`, `tests.rs`); `links/mod.rs` e `links/extract.rs` (propriedades com chave); `frontmatter/` (valores tipados, da 0.1.6); `cache/store.rs`, se preciso. App: novo `views/base/` (`mod.rs`, `table.rs`); `workspace/tabs.rs` (conteúdo de aba para `.base`); `workspace/file_tree.rs` (ícone e abertura); `locales/`. `Cargo.toml`, se P6 for dependência.

**Testes**

- Unitários: leitura de `.base` válidos e inválidos (com exemplos copiados da ajuda do Obsidian); cada operador e função; `and`, `or` e `not` aninhados; comparação entre tipos diferentes; propriedade ausente; ordenação estável com valores vazios; filtro desconhecido vira erro.
- Integração (`tests/views/`): abrir um `.base` mostra as notas esperadas; mudar o frontmatter de uma nota atualiza a tabela; `.base` malformado mostra o erro e o texto; o arquivo `.base` não muda ao abrir, ordenar e fechar.

**Pronto quando.** O exemplo do documento (`file.inFolder("Projetos")`, visão "Ativos" com `file.name, status, prazo, horas`) abre como tabela com as colunas na ordem pedida.

**Portões específicos.** G8, o principal desta versão: base sem filtro sobre **10 mil notas**: filtrar e ordenar em até 200 ms fora da thread da interface, rolagem fluida, e uma nota alterada não refaz tudo. G5: justificativa do leitor de YAML.

**Riscos.** O formato do Obsidian é novo e pode mudar entre versões dele. A linguagem de expressões é o maior buraco de escopo do plano: a decisão 4 existe para o subconjunto falhar de forma visível.

#### Parte 3 — Bases II: edição, resumos e base dentro da nota (antes 0.1.15)

**Objetivo.** Editar células, ver totais e embutir uma base numa nota.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Bases (parte 2 de 2) | média | grande | 8 a 10 dias | |

Esforço: 8 a 10 dias.

**Decisões a fixar**

1. Editar uma célula grava a chave no frontmatter da nota daquela linha, pelo gravador da 0.1.6 e pela API de edição das vistas. O campo de edição é o mesmo do painel de Properties (R1), com o tipo de `.scriba/types.json`.
2. Colunas `file.*` são só leitura.
3. Com a nota aberta e modificada em outra aba, a edição entra no buffer dela (e no desfazer dela), não direto no disco.
4. Resumos por coluna: contagem, soma, média, mínimo, máximo. Se o `.base` já define resumos, eles são lidos; escolher pela interface vale até fechar a aba (P7).
5. Bloco de código `base` dentro de uma nota mostra a tabela, pelo registro de renderizadores da 0.1.9. `![[arquivo.base]]` também.
6. Visões `cards` e `list` do arquivo aparecem como tabela, com um aviso de que o tipo ainda não é desenhado (P7).

**Onde mexer.** `views/base/` (novo `cell_edit.rs`, novo `summary.rs`); `editor/render/properties.rs` (extrair os campos para um módulo comum, agora que há dois usos); novo `workspace/base_blocks.rs`, vizinho de `query_blocks.rs`; core `bases/` (resumos).

**Testes**

- Unitários: resumos com valores vazios e de tipo misto; célula de lista, data e caixa de seleção viram o YAML certo.
- Integração: editar uma célula muda só aquela linha do frontmatter da nota certa; desfazer na nota aberta volta; o bloco `base` numa nota mostra as mesmas linhas que o arquivo; editar pelo bloco embutido funciona; coluna `file.name` não é editável.

**Pronto quando.** Numa base de projetos, mudar `status` de uma linha grava na nota e a linha sai da visão filtrada; a coluna `horas` mostra a soma; a mesma base aparece dentro de uma nota.

**Portões específicos.** G8: editar uma célula numa base de 10 mil linhas responde sem recalcular a tabela inteira. V1: conferir com o protótipo se a célula em edição e os resumos seguem o desenho.

**Riscos.** Edição em massa por engano: cada célula é uma gravação num arquivo diferente, e o desfazer só existe para notas abertas. Sem seleção múltipla nem colar em várias células nesta versão.

### 0.1.10 — Exportar e linha de comando

**Objetivo.** HTML único e PDF de uma nota; scripts, lançadores e links `scriba://` abrem e criam notas e acrescentam tarefas.

**Reúne** as antigas 0.1.17 e 0.1.18 (consolidação de 2026-12-15, P14). Cada parte abaixo mantém itens, decisões, testes e critério de pronto; a versão só fecha com todas as partes prontas e os portões de §5 sobre o conjunto.

Esforço: 16 a 20 dias.

#### Parte 1 — Exportar (antes 0.1.17)

**Objetivo.** Gerar um HTML único e um PDF de uma nota.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Exportar para PDF e HTML | média | médio | 8 a 10 dias | HTML: 4 a 5 dias; PDF depende da rota |

Esforço: 8 a 10 dias.

**Decisões a fixar**

1. Os dois primeiros dias são um experimento com prazo fechado para a rota do PDF: (a) Rust puro, a partir do modelo de blocos; (b) imprimir o HTML por um navegador já instalado, sem interface (Edge no Windows 10 e 11; Chromium ou Chrome no Linux). Critério: a rota que gerar papel, margens, título e número de página com qualidade aceitável em dois dias. Se só (b) servir, vale P8.
2. HTML gerado no core, a partir do `pulldown-cmark` com o recurso `html` ligado (é o mesmo crate) e passes próprios: embeds expandidos (até a profundidade 3 que o editor já usa), comentários `%%` removidos, `==realce==` como `<mark>`, callouts, caixas de tarefa, links internos como texto, links externos mantidos.
3. Arquivo único: CSS embutido, gerado das cores do tema claro; imagens embutidas como `data:`. Nenhuma referência a endereço externo, nem fonte nem script.
4. Frontmatter: fora da exportação por padrão; opção para incluí-lo como tabela.
5. Blocos `query`, `tasks` e `base` saem como o resultado do momento, em texto. Matemática e Mermaid continuam como bloco de código (D32).
6. Opções em `export` no `settings.json` global: `paper` (`"A4"`, `"Letter"`), `margin_mm`, `title` (nome da nota no topo), `page_numbers`.
7. Comandos `note.export_html` e `note.export_pdf`; entrada "Exportar" no menu ⋯ do cabeçalho; o destino é escolhido no diálogo do sistema, com o nome da nota como sugestão.
8. Exportar nunca altera a nota nem grava dentro do vault sem o usuário escolher o destino.

**Onde mexer.** Core: novo `export/` (`html.rs`, `css.rs`, `tests.rs` com arquivos de referência). App: novo `workspace/export.rs` (diálogo, chamada do core, rota do PDF); `workspace/pane_header.rs`; `settings/mod.rs`; `settings_page.rs`; `locales/`. `Cargo.toml` (recurso `html`; eventual crate de PDF, R6).

**Testes**

- Unitários no core: HTML de referência para uma nota com tudo (títulos, listas, tabela, código, tarefa, realce, comentário, callout, embed de nota, de seção e de bloco, imagem, link interno e externo); saída determinística; nenhum `http` em `src` nem em `href` de recurso; embed em ciclo para no limite.
- Integração: exportar cria o arquivo no destino e a nota não muda; sem navegador instalado (rota b), a mensagem explica o que fazer.

**Pronto quando.** `Roteiro v0.7.html` abre igual em dois navegadores, sem rede; `Roteiro v0.7.pdf` sai em A4 com margens, título e números de página; comentários não aparecem em nenhum dos dois.

**Portões específicos.** V1: comparar o HTML exportado com a nota no modo Leitura, lado a lado. G5: registro da rota do PDF e de qualquer crate novo. **Verificação manual** do PDF só no Windows; no Linux fica para a 0.2.0.

**Riscos.** É o item com mais chance de dependência pesada. O HTML nasce de um segundo renderizador, paralelo ao do modo Leitura: os dois podem divergir, e o teste de referência é o que segura.

#### Parte 2 — Linha de comando e links scriba:// (antes 0.1.18)

**Objetivo.** Scripts, lançadores e outros aplicativos abrem notas, criam notas e acrescentam tarefas no Scriba aberto.

| Item | Prioridade | Doc | Ajustado | Nota |
|---|---|---|---|---|
| Linha de comando e links scriba:// | média | médio | 8 a 10 dias | |

Esforço: 8 a 10 dias.

**Antes de codar: Spec.** Decisão nova para CLI e `scriba://`, com as regras de segurança abaixo (§9). P9 precisa estar respondida: o registro do esquema segue a mesma política da associação de arquivo.

**Decisões a fixar**

1. Compatibilidade: `scriba caminho/da/nota.md` continua valendo. O primeiro argumento só é subcomando quando é exatamente `open`, `new` ou `task`; um arquivo com esse nome se abre com `scriba ./open`.
2. Gramática:

   | Comando | Efeito |
   |---|---|
   | `scriba open <nome ou caminho> [--vault V]` | Abre a nota; o nome resolve como um wikilink |
   | `scriba new <nome> [--content TEXTO] [--vault V]` | Cria a nota e abre |
   | `scriba task add <texto> [--note N] [--due AAAA-MM-DD] [--vault V]` | Acrescenta `- [ ] texto` na nota indicada ou na nota diária |
   | `scriba --help`, `scriba --version` | Texto e saída |

3. `--vault` aceita o nome da pasta de um vault recente ou um caminho. Sem ele, vale o vault aberto.
4. Console no Windows: o executável é de janela (§2.4). Para `--help` e mensagens de erro aparecerem no terminal, anexar ao console do processo pai quando houver argumentos (**a verificar**: recurso `Win32_System_Console` do `windows-sys`). O código de saída diz se deu certo.
5. Canal entre processos: `Request` ganha variantes novas e mantém `Activate` e `Open`. Um pedido que a instância principal (de versão anterior) não entende cai para `Activate`, em vez de abrir uma segunda instância sem trava, que é o que acontece hoje quando o envio falha.
6. `scriba://`: `scriba://open?vault=V&file=CAMINHO`, `scriba://new?vault=V&name=NOME&content=TEXTO`, `scriba://task?vault=V&text=TEXTO`. Nomes de parâmetro em inglês.
7. Segurança dos links:
   - `open` de nota existente não pede confirmação. `new` e `task` **sempre** mostram um diálogo com o vault, a nota e o texto inteiro antes de gravar.
   - O caminho passa por `VaultPath`, que recusa `..`, caminho absoluto e letra de unidade (conferido em `scriba-core/src/vault/path.rs`). Nada fora do vault é lido ou gravado por um link.
   - Não há link que execute comando por id, que troque configuração nem que abra arquivo fora de vault.
   - Pedido maior que o limite do canal (64 KiB) é recusado.
   - A linha de comando, digitada pelo próprio usuário, não pede confirmação.
8. O processo que recebe o argumento decide a origem: argumento que começa com `scriba://` é link; no Linux, argumento `file://` vira caminho.
9. Registro do esquema: no Windows, `HKCU\Software\Classes\scriba` com `URL Protocol`, gravado pelo instalador e removido pelo desinstalador; o zip portátil não registra. No Linux, `x-scheme-handler/scriba` em `MimeType` do `.desktop`, `Exec=scriba %u`, e `xdg-mime default scriba.desktop x-scheme-handler/scriba` no `install.sh`.
10. Um `percent_decode` só, no core (R1).

**Onde mexer.** Novo `cli.rs` (leitura dos argumentos, sem GPUI, testável); `main.rs`; `app.rs` (`Launch`); `single_instance.rs` (`Request`); novo `workspace/external.rs` (executa os pedidos; recebe também `open_external`, que sai de `workspace/mod.rs`); core: `links/` (decodificação única), novo `uri.rs` (leitura de `scriba://`). `packaging/windows/scriba.iss`, `packaging/linux/scriba.desktop`, `install.sh`, `uninstall.sh`. `README.md`. `Spec.md`.

**Testes**

- Unitários: gramática da CLI (cada comando, argumento faltando, nome de arquivo igual a subcomando, `--` no meio); leitura do link (parâmetro repetido, ausente, codificação inválida, `..`, caminho absoluto, esquema errado); `Request` novo lido por código antigo cai para `Activate` (teste com JSON fixo da versão anterior).
- Integração: pedido `open` abre a nota na janela existente; `new` por link mostra a confirmação e só cria depois do aceite; recusar não cria nada; `task add` acrescenta a linha no fim da nota e o painel de tarefas a mostra.
- `single_instance.rs`: os dois testes existentes continuam passando; teste novo para as variantes.

**Pronto quando.** Com o Scriba aberto, `scriba open "Projeto Atlas"` num terminal traz a janela com a nota; `scriba://open?vault=Notas&file=Projeto%20Atlas` num navegador faz o mesmo; um link `scriba://new` mostra a confirmação antes de criar.

**Portões específicos.** Revisão de segurança do diff (`/security-review`) além de G7: o canal local e o esquema de URL são a primeira entrada de dados de fora no aplicativo. **Verificação manual no Windows:** instalar o pacote de teste (tag `-rc`, P1), clicar num link `scriba://` no navegador, desinstalar e conferir que a chave sumiu. Linux: na 0.2.0.

**Riscos.** Um link malicioso numa página é o cenário a temer; por isso a confirmação não tem "não perguntar de novo". Quem atualizou sozinho não tem o esquema registrado (§2.1), e isso precisa estar no README.

## 8. Versão 0.2.0 — Redesenho, servidor MCP e Scriba como aplicativo padrão, e o release

**Objetivo.** O Scriba ganha a cara nova aprovada no canvas, agentes de IA passam a ler e escrever no vault pelo MCP, dar dois cliques num `.md` (ou escolher "Abrir no Scriba" no menu) abre o Scriba no lugar certo, e o release 0.2.0 é publicado depois de verificado à mão em Windows e Linux.

**Pré-condição.** As 32 recomendações fechadas (0.1.4 a 0.1.10), cada uma com os portões de §5.

| Parte | Seção | Dias úteis |
|---|---|---|
| Redesenho visual | §8.2 | 15 a 20 (provisório: estimar ao ler o canvas) |
| Servidor MCP | §8.3 | 8 a 12 (provisório e provavelmente baixo: inclui descer índice, nota diária e `write_atomic` para o core, M5) |
| App padrão, menu do Windows e modo avulso | §8.4 a §8.7 | 7 a 8 |
| Verificação manual e release | §8.8 | sem contar correções que a primeira execução em Linux real pedir |

Esforço: 30 a 40 dias. Ordem dentro da versão: MCP primeiro (não depende do visual), depois o redesenho, depois associação e menu, por último o release.

### 8.1 Decisões que precisam estar respondidas

P9 a P13 e P15 a P23 (§6). O texto abaixo segue as recomendações. Nada em aberto.

### 8.2 Redesenho visual

**Referência.** O canvas [Redesenho das telas do Scriba](https://claude.ai/artifact/TU5QaNABK8QYgagQj3gqVU), aprovado em 2026-12-15. A versão publicada é a fonte da verdade (o usuário editou 18 telas à mão), não os geradores locais. Ler o canvas inteiro antes de codar.

**Escopo.** As 7 linhas do canvas: fundamentos e tokens (tabela "hoje → proposto" por constante de `theme/mod.rs`); notas e painéis; tarefas e tempo; grafo e calendário; configurações; paleta e diálogos; relógio, cronômetro e alarmes. Itens com etiqueta "0.2.0" no canvas entram (P23); os marcados "proposta" ficam fora e precisam de confirmação do usuário antes de entrar. Destaque padrão laranja (P23).

**Decisões a fixar**

1. Começar pelos tokens: os valores novos entram no conjunto padrão de "Cores por tokens" (0.1.8), para claro e escuro. Um `theme.json` do usuário continua valendo por cima.
2. Depois, uma linha do canvas por vez, na ordem acima; cada linha é um commit e passa por V1 a V7 sozinha.
3. Nenhuma cor escrita à mão na vista (V6); espaçamento e alturas vêm de constantes do tema.
4. Nada de comportamento novo dentro do redesenho. Diferença de comportamento que o canvas sugira vira item separado, confirmado com o usuário.

**Onde mexer.** `theme/mod.rs` e os tokens padrão; as vistas de `views/`, `workspace/render.rs`, `editor/render/`, `settings_page/`; `examples/views.rs` (cenas para as capturas de V2).

**Pronto quando.** Cada tela do canvas comparada lado a lado com a captura do app real, nos dois temas, sem diferença que não esteja anotada no commit.

**Riscos.** O GPUI Kit pode não desenhar algum detalhe do canvas (sombras, bordas tracejadas, gradientes): registrar a troca no commit. As telas feitas nas 0.1.x com o visual antigo são retrabalho; para reduzir, telas novas das 0.1.x já seguem o canvas quando possível.

### 8.3 Servidor MCP para agentes de IA

**Objetivo.** Claude Code, Claude Desktop, Cursor e outros clientes MCP leem, buscam e escrevem notas e tarefas de um vault, com o Scriba aberto ou fechado.

**Decisões a fixar**

| # | Decisão |
|---|---|
| M1 | **Entrada:** `scriba mcp [--vault V]`, stdio, JSON-RPC 2.0. O `main.rs` desvia para o MCP **antes** do GPUI, de `single_instance::claim` e do atualizador: sem trava, sem `Activate`, sem rede. Na saída padrão só vai protocolo; diagnóstico vai para a saída de erro. O anexo ao console da 0.1.10 não vale para `mcp` |
| M2 | **Crate novo `scriba-mcp`** (biblioteca, sem GPUI), dependente só de `scriba-core` e `serde_json`. O que mora no app entra por um `Host` que o `main.rs` preenche: acesso por vault e vaults recentes (`settings/mod.rs`), pasta do cache (`settings::local_dir`, sem passar por `app::index_cache_dir`, que pede o GPUI) o aviso ao app aberto (`single_instance.rs`) e a lixeira (o crate `trash` está só no `scriba-app`; o `Host` recebe a função de mandar para a lixeira, sem dependência nova no `scriba-mcp`). `settings/mod.rs` e `single_instance.rs` não usam GPUI hoje; o plano B de M10 liga a mesma biblioteca. Protocolo escrito à mão: `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`. Só ferramentas, sem `resources` nem `prompts` (R1). Sem dependência nova (R6); o SDK `rmcp` foi descartado por trazer `tokio` |
| M3 | **Versão do protocolo:** a revisão mais recente da especificação MCP na data da implementação, **a conferir** na especificação oficial, não de memória. Negociação conforme a especificação: responde com a versão do cliente se suportada, senão com a sua |
| M4 | **Arquivos primeiro, app quando houver.** O servidor lê e grava o vault pelo `scriba-core`, com o app fechado ou aberto. Com o app aberto, depois de gravar manda pelo canal da instância única um pedido novo (`Request::Changed(paths)`) para o app conferir o disco na hora, sem esperar o vigia; o fluxo que já existe (`check_disk` em `workspace/saving.rs`) recarrega a aba sem alterações e, numa aba com alterações não salvas, grava o texto da pessoa numa cópia de conflito e avisa. A gravação do agente fica no arquivo; nada se perde. **A verificar** na implementação, com teste |
| M5 | **Índice sem GPUI.** A montagem do índice (`scan`, `first_read`, `IndexData` de `workspace/index.rs`) desce para `scriba-core/src/index/`; o app mantém só a entidade `VaultIndex`. O servidor lê o cache SQLite se existir, **só leitura**, e nunca grava nele; vários servidores podem rodar ao mesmo tempo. Hoje `Cache::open` cria a pasta e apaga e refaz um arquivo inválido: o servidor precisa de uma abertura nova, só leitura, que devolve `None` em vez de refazer (**a verificar** o modo de abertura do `rusqlite` com o app gravando ao mesmo tempo). `daily_path`, `format_date` e `expand` (`workspace/daily.rs`) e `write_atomic` (`workspace/store.rs`) também descem para o core (R1) |
| M6 | **Acesso por vault.** Configuração global (`settings.json`, não `.scriba/`, para o agente não poder mudá-la): `agent_access` por caminho canônico do vault, com `off` (padrão), `read` ou `write`. Na página de configurações, a linha "Acesso de agentes" na seção do vault, desenhada pelo canvas (V1); se o canvas não tiver essa tela, confirmar com o usuário. Vault sem acesso devolve erro claro ("Acesso de agentes desligado para <vault>: ative em Configurações") |
| M7 | **Limites.** Apagar, renomear e mover são permitidos com acesso `write` (decisão do usuário, 2026-12-15): apagar manda para a lixeira do sistema, como a interface (D38), nunca `Vault::delete` direto; renomear e mover reescrevem os links das outras notas pelo `links/rename.rs`, como o app faz, e recusam destino que já existe. Pastas entram em mover e renomear; apagar pasta só vazia. Todo caminho passa por `VaultPath` (recusa `..`, absoluto, letra de unidade) e o servidor recusa `.scriba/`, `.obsidian/` e arquivos que não sejam nota. Texto gravado de no máximo 1 MiB por chamada. O cliente MCP já pede aprovação por chamada; o Scriba não mostra diálogo |
| M8 | **Conflito.** `read_note` devolve o carimbo (`FileStamp`, hoje tamanho e hash, campos privados e sem serde: ganha uma forma de texto opaca, de ida e volta); `replace_in_note` e `set_property` recebem o carimbo e recusam se o arquivo mudou desde a leitura. `replace_in_note` exige que o trecho antigo apareça exatamente uma vez |
| M9 | **Vault escolhido:** `--vault` (nome de um recente ou caminho) fixa um vault; sem ele, as ferramentas recebem `vault` e valem só os vaults com acesso ligado. `list_vaults` mostra só esses |
| M10 | **Windows:** o executável é de janela (`windows_subsystem`). **A verificar** como primeira tarefa da parte, num build release: o cliente MCP passa pipes de stdio e o processo os herda. Se não herdar, plano B: um `scriba-mcp.exe` de console mínimo no mesmo pacote, com o instalador, o zip e o atualizador trocando os dois |

**Ferramentas**

| Grupo | Ferramentas | Acesso |
|---|---|---|
| Leitura | `list_vaults`; `list_notes` (pasta opcional); `read_note` (texto, propriedades, carimbo); `search` (texto, limite); `backlinks`; `outgoing_links`; `list_tags` | `read` |
| Escrita de notas | `create_note` (caminho, texto; recusa se existir); `append_to_note`; `replace_in_note`; `set_property` (pelo `time::frontmatter::set`) | `write` |
| Organização | `rename_note` e `move_note` (nota ou pasta; devolvem quantos links foram reescritos); `delete_note` (para a lixeira; pasta só vazia) | `write` |
| Tarefas e tempo | `list_tasks` (abertas, vencidas, hoje, por nota; pelo `tasks::query`); `add_task` (texto, nota opcional, vencimento; sem nota vai para a nota diária); `set_task_status` (nota, linha e texto esperado); `daily_note` (data opcional; cria pelo modelo se não existir, só com `write`) | `read` / `write` |
| Controle do app | `open_in_app` (nota, linha opcional): com o app aberto, pedido pelo canal; fechado, lança o Scriba com o caminho | `read` |

**Onde mexer.** Novo `crates/scriba-mcp/` (`protocol.rs`, `tools/` com um arquivo por grupo, `access.rs`); `scriba-core/src/index/` (vindo de `workspace/index.rs`), `scriba-core/src/time/daily.rs`, `write_atomic` no core; `main.rs` (desvio para `mcp`); `single_instance.rs` (`Request::Changed`); `settings/mod.rs` (`agent_access`); `settings_page/` (linha do vault); `locales/`; `README.md` (seção "Usar com agentes de IA", com o comando para Claude Code, `claude mcp add scriba -- <caminho>\scriba.exe mcp`, e o JSON para o Claude Desktop); `Spec.md` (decisão nova).

**Testes**

- Unitários (`scriba-mcp`): renomear e mover reescrevem os links de outras notas e recusam destino existente; apagar manda para a lixeira (num diretório de teste, sem tocar a lixeira real) e recusa pasta com conteúdo; aperto de mão e negociação de versão; método desconhecido devolve `-32601`; JSON inválido devolve `-32700` e o servidor continua; cada ferramenta num vault temporário; acesso `off`, `read` e `write`; caminhos com `..`, absolutos e em `.scriba/`; carimbo vencido; trecho que aparece zero ou duas vezes; texto acima de 1 MiB.
- Integração: com o app de teste aberto, `append_to_note` numa nota aberta e não alterada recarrega a aba; numa aba alterada cai no fluxo de conflito; `open_in_app` abre a aba.
- Processo: um teste que lança `scriba mcp` com pipes, faz o aperto de mão e chama `tools/list` (no CI dos dois sistemas; no Windows, cobre M10).

**Pronto quando.** No Claude Code, `claude mcp add scriba -- <scriba> mcp` lista as ferramentas; com o acesso em `write`, o agente busca uma nota, acrescenta uma tarefa na nota diária e o painel de tarefas do Scriba aberto mostra a tarefa sem reiniciar; com o acesso em `off`, toda chamada devolve o erro de M6.

**Portões específicos.** `/security-review` além de G7: é a segunda entrada de dados de fora, e um agente pode receber instruções de conteúdo não confiável. Medir o tempo de `initialize` até a primeira resposta de `search` num vault de 5 mil notas com cache (meta: abaixo de 2 s, como D40).

**Riscos.** O stdio no executável de janela (M10). Agente gravando em nota aberta com alterações não salvas: o conflito fica com a pessoa, nunca é resolvido em silêncio. A especificação MCP muda de revisão em revisão: manter o protocolo num arquivo só.

### 8.4 Windows

| # | Decisão |
|---|---|
| W1 | Tudo em `HKCU`, pelo instalador por usuário que já existe (`PrivilegesRequired=lowest`). Nada em `HKLM`, nada que peça administrador (D25) |
| W2 | Associar só `.md`. `VaultPath::is_note` só reconhece essa extensão; `.markdown` abriria a pasta sem abrir a nota |
| W3 | O instalador ganha a tarefa "Associar arquivos .md ao Scriba" (P12) e a seção `[Registry]`, com `ChangesAssociations=yes` para o Explorer perceber na hora |
| W4 | O instalador **não** grava o valor padrão de `HKCU\Software\Classes\.md`, para não tomar a extensão de outro programa em silêncio |
| W5 | Tornar-se o padrão é ato do usuário. O Windows 10 e o 11 protegem essa escolha e não deixam um programa fazê-la. Depois de instalar, o Scriba aparece em "Abrir com" e em Configurações → Aplicativos padrão; o usuário escolhe "Sempre". **A verificar em Windows 10 e 11 reais:** o que acontece no primeiro duplo clique quando `.md` não tinha padrão e quando tinha |
| W6 | Nas configurações do Scriba, uma seção "Arquivos .md" explica o passo e tem o botão que abre a tela de aplicativos padrão do Windows (`ms-settings:defaultapps`) |
| W7 | **Zip portátil:** não grava nada no registro, nem ao abrir, nem pelas configurações. A seção das configurações diz isso e indica "Abrir com → Escolher outro aplicativo" do Windows. O aplicativo se reconhece instalado pelo caminho do executável: o instalador usa pasta fixa (`DisableDirPage=yes`, `%LocalAppData%\Programs\Scriba`) |
| W8 | **Quem atualizou sozinho** (instalador 0.1.x, executável 0.2.0) não tem a associação, porque a atualização troca só o executável e mantém o desinstalador antigo. Com P9 na recomendação, a saída é reinstalar com o instalador da 0.2.0 (mesmo `AppId`, instala por cima). As notas do release e o README dizem isso. A alternativa de P9, o aplicativo gravar o registro, deixaria chaves que o desinstalador antigo não conhece |
| W9 | **Desinstalar** remove tudo o que o instalador gravou (`uninsdeletekey`, `uninsdeletevalue`). A escolha do usuário guardada pelo Windows não é tocada: sem o programa, o Windows volta a perguntar |
| W10 | **"Abrir no Scriba" no menu de contexto dos `.md`** (P16), valendo seja qual for o app padrão. Verbo em `SystemFileAssociations\.md`, que não disputa a extensão com outro programa. Entra na mesma tarefa do instalador que a associação, marcada por padrão; o zip portátil não grava (W7). Com vários arquivos selecionados, um processo por arquivo, como no duplo clique |
| W11 | **Windows 11:** um verbo clássico aparece em "Mostrar mais opções" (Shift+F10), não no menu curto. Pôr o item no menu curto exige `IExplorerCommand` e pacote com identidade (MSIX ou pacote esparso): fora da 0.2.0, registrado como limitação no Spec. **A verificar** numa máquina com Windows 11 |

Chaves previstas (lista **a conferir** com a documentação da Microsoft na implementação):

| Chave em `HKCU` | Conteúdo | Para quê |
|---|---|---|
| `Software\Classes\Scriba.Markdown` | Nome do tipo ("Documento Markdown") | ProgID |
| `Software\Classes\Scriba.Markdown\DefaultIcon` | `"{app}\scriba.exe",0` | Ícone dos arquivos |
| `Software\Classes\Scriba.Markdown\shell\open\command` | `"{app}\scriba.exe" "%1"` | Abrir |
| `Software\Classes\.md\OpenWithProgids` | Valor `Scriba.Markdown` | Aparecer em "Abrir com" |
| `Software\Classes\SystemFileAssociations\.md\shell\Scriba` | `MUIVerb` "Abrir no Scriba", `Icon` `"{app}\scriba.exe",0`; em `command`, `"{app}\scriba.exe" "%1"` | Item próprio no menu de contexto (W10) |
| `Software\Classes\Applications\scriba.exe` | Nome amigável, `SupportedTypes\.md`, comando de abrir | Entrada do aplicativo em "Abrir com" |
| `Software\Scriba\Capabilities` e `Software\RegisteredApplications` | Associações de arquivo e do esquema `scriba` | Aparecer em Aplicativos padrão |
| `Software\Classes\scriba` | Da 0.1.10 | Links `scriba://` |

O argumento chega entre aspas e como caminho absoluto; `Launch::from_args` já o aceita. Vários arquivos selecionados no Explorer viram um processo por arquivo, e cada um entrega o seu pedido à instância aberta.

### 8.5 Linux

| # | Decisão |
|---|---|
| L1 | `scriba.desktop` já declara `MimeType=text/markdown;` (§2.4). Acrescentar `text/x-markdown;` (**a verificar** que tipo cada distribuição informa: `xdg-mime query filetype nota.md`) e manter o `x-scheme-handler/scriba;` da 0.1.10 |
| L2 | `Exec=scriba %u` (da 0.1.10). O aplicativo aceita caminho e `file://` |
| L3 | `install.sh` continua rodando `update-desktop-database`. Com `--set-default` (P12): guarda o padrão anterior (`xdg-mime query default text/markdown`) em `~/.local/share/scriba/` e roda `xdg-mime default scriba.desktop text/markdown`. Sem a opção, só mostra o comando no fim |
| L4 | `uninstall.sh`: se o padrão atual for `scriba.desktop`, devolve o anterior guardado, ou remove de `~/.config/mimeapps.list` só as entradas que citam `scriba.desktop`; depois roda `update-desktop-database`, o que hoje não faz |
| L5 | Sem `xdg-mime` (falta o pacote `xdg-utils`), o script avisa e segue |
| L6 | Quem atualizou sozinho continua com o `.desktop` antigo, que já abre `.md` por "Abrir com". O esquema `scriba://` e o padrão pedem rodar o `install.sh` da 0.2.0 |
| L7 | Trazer a janela para a frente quando o pedido chega de outro processo: **a verificar** em X11 e em Wayland, que restringe roubo de foco |

Botão "tornar padrão" dentro do aplicativo no Linux: fora da 0.2.0. O `install.sh` e o comando no README bastam.

### 8.6 Comportamento ao abrir um `.md`

Regra geral: o Scriba procura o vault a que o arquivo pertence antes de tratá-lo como avulso.

| # | Situação | Hoje | Na 0.2.0 |
|---|---|---|---|
| A1 | Arquivo dentro do vault aberto | Abre a aba | Igual; se a nota já está aberta, foca a aba |
| A2 | Arquivo dentro de um **vault conhecido** que não é o aberto | Troca a janela para a pasta do arquivo, como avulsa | Troca para o vault conhecido, com a sessão dele, e abre a nota |
| A3 | Arquivo sob uma pasta com `.scriba/` que não está nos recentes | Avulso | Abre essa pasta como vault (entra nos recentes) e abre a nota |
| A4 | Arquivo sob uma pasta com `.obsidian/` que o Scriba nunca abriu | Avulso | P11: pergunta "abrir o vault inteiro ou só esta nota?" e lembra a resposta para aquela pasta |
| A5 | Arquivo **fora de qualquer vault** | A pasta inteira vira vault avulso, com subpastas | **Modo avulso restrito** (abaixo) |
| A6 | Nenhuma instância aberta | Abre a janela e aplica o caso | Igual, sem restaurar antes o último vault |
| A7 | Instância aberta: janela visível, minimizada ou na bandeja | O segundo processo entrega o caminho e sai; a principal mostra a janela | Igual, mais as regras A1 a A5 |
| A8 | Instância aberta com nota não salva (salvamento manual) e o pedido exige trocar de vault | Pergunta o que fazer com as alterações | Igual; "Cancelar" mantém tudo e descarta o pedido |
| A9 | Vários arquivos de uma vez | Um pedido por arquivo, em ordem | Igual: do mesmo vault, viram abas; de lugares diferentes, o último decide o que fica na tela |
| A10 | Caminho que não existe, ou arquivo que não é UTF-8 | Aviso | Igual |

**Vault conhecido (A2).** O caminho mais longo de `recent_vaults` (até 12) que é ancestral do arquivo, comparando caminhos canônicos, sem diferenciar maiúsculas no Windows. Função pura, testável.

**Modo avulso restrito (A5).** Hoje a pasta do arquivo inteira é lida, indexada e vigiada, com subpastas. Com o Scriba como padrão, essa pasta pode ser Downloads, a pasta pessoal ou a raiz de um disco. Na 0.2.0:

1. Só a pasta do arquivo, **sem subpastas**, entra na árvore, no índice e no vigia. Links entre notas vizinhas continuam funcionando.
2. Nada é gravado na pasta além da própria nota: sem `.scriba/` (já é assim para sessão, favoritos e grafo; **a verificar** o registro de tempo em `views/tracking.rs`), sem nota diária, sem pasta de anexos fora da pasta da nota.
3. Renomear a nota atualiza links só nas vizinhas.
4. A barra de título mostra "Arquivo avulso" e, se havia um vault aberto, o botão "Voltar para <vault>". O último vault lembrado não muda (já é assim), então a próxima abertura sem argumento volta para ele.
5. Com P10 na recomendação, o arquivo avulso ocupa a janela no lugar do vault. É a limitação conhecida da 0.2.0, registrada no Spec.

**Tempo até o texto.** Abrir um arquivo avulso com o aplicativo fechado: texto visível em até 2 s (meta de D40 para a janela), medido em release.

### 8.7 Onde mexer e testes

**Onde mexer.** `packaging/windows/scriba.iss` (`[Tasks]`, `[Registry]`, `ChangesAssociations`); `packaging/linux/scriba.desktop`, `install.sh`, `uninstall.sh`; `workspace/external.rs` (da 0.1.10: regras A1 a A10); `scriba-core/src/vault/` (vault conhecido; leitura sem subpastas); `workspace/watcher.rs` (vigia sem subpastas); `workspace/render.rs` (barra de título do modo avulso); `settings_page.rs` (seção "Arquivos .md"); `locales/`; `README.md`; `Spec.md`.

**Testes**

- Unitários: vault conhecido (mais longo entre aninhados, maiúsculas no Windows, caminho com `..`, recente que não existe mais); procura de `.scriba/` e `.obsidian/` subindo até a raiz; leitura da pasta sem subpastas; reconhecimento de cópia instalada pelo caminho.
- Integração (`tests/shell/`, ao lado de `launching_with_a_note_opens_its_folder`, que muda): A1 a A5, A8 e A10, um teste por linha; o modo avulso não cria `.scriba/`; "Voltar para" reabre o vault com as abas de antes; o mesmo arquivo pedido duas vezes não abre duas abas.
- Scripts: `sh -n` e uma execução de `install.sh` e `uninstall.sh` com `PREFIX` temporário no CI do Ubuntu, conferindo o `.desktop` gerado.
- O que os testes não cobrem (registro do Windows, `xdg-mime`, foco da janela) vai para a verificação manual.

### 8.8 Checklist de release

Quem: **U** usuário; **I** implementação; **CI** GitHub Actions.

| # | Passo | Quem |
|---|---|---|
| 1 | As 32 recomendações fechadas, conferidas contra a tabela de §10 | I |
| 2 | P9 a P13 respondidas | U |
| 3 | Código de §8.2 a §8.6 pronto, com os portões de §5 | I |
| 4 | Spec e README atualizados (§9); o usuário aprova as decisões novas do Spec | I, U |
| 5 | Desempenho de D40 medido de novo em release e anotado no Spec §4 | I |
| 6 | Versão `0.2.0-rc.1` no Cargo, commit, push | I |
| 7 | Tag `v0.2.0-rc.1`: o `release.yml` confere tag, chave e secret, compila, assina e publica como pré-lançamento, que o atualizador ignora | U autoriza; CI executa |
| 8 | **Windows, à mão, com os pacotes do passo 7** (lista abaixo) | U |
| 9 | **Linux, à mão, numa máquina real** (lista abaixo) | U |
| 10 | Correções do que 8 e 9 acharem; se mexerem em código, `-rc.2` e repetir o que foi afetado | I, U |
| 11 | Versão `0.2.0` no Cargo; PR para a `main`, se P13 | I; U aprova |
| 12 | Tag `v0.2.0` | U autoriza; CI executa |
| 13 | Notas do release: o que mudou, reinstalar para ter a associação (W8, L6), limitações conhecidas | I redige; U publica |
| 14 | Numa cópia 0.1.x instalada, conferir que o atualizador baixa a 0.2.0, troca e abre. Se não abrir, ele volta à anterior sozinho (README) | U |

**Passo 8, Windows** (a máquina de desenvolvimento é Windows 10; Windows 11 **a verificar** se há uma disponível):

1. Baixar o instalador pelo navegador e abrir: aviso do SmartScreen, "Executar assim mesmo".
2. Instalar por cima da 0.1.x, com a tarefa de associação marcada.
3. Duplo clique num `.md` fora de qualquer vault, num `.md` de um vault recente e num `.md` do vault já aberto: casos A5, A2 e A1.
4. "Abrir com" lista o Scriba; escolher "Sempre"; o ícone dos arquivos muda.
4a. Clique direito num `.md` com outro app como padrão: "Abrir no Scriba" aparece (no Windows 11, em "Mostrar mais opções") e abre a nota; com três arquivos selecionados, abre três abas.
4b. Servidor MCP: `claude mcp add scriba -- "%LocalAppData%\Programs\Scriba\scriba.exe" mcp`, acesso em `write` num vault de teste, o agente acrescenta uma tarefa e o app aberto a mostra (M10 no build instalado).
5. Configurações do Windows → Aplicativos padrão mostra o Scriba para `.md`.
6. Com o Scriba na bandeja, duplo clique traz a janela.
7. Link `scriba://` no navegador.
8. Exportar PDF, colar imagem, digitar com teclas mortas (pendente desde a fase v0.1).
9. Desinstalar: as chaves de §8.4 somem (conferir no `regedit`), configurações e notas ficam.
10. Zip portátil numa pasta qualquer: abre, e nenhuma chave nova aparece no registro.

**Passo 9, Linux** (primeira vez que o aplicativo abre fora do CI):

1. `install.sh`; o Scriba aparece no menu e abre. GPU e Vulkan: se a janela não abrir, é bloqueio do release (risco do Spec §7).
2. X11 e Wayland (D39): digitar com teclas mortas, IME, escala fracionária.
3. Bandeja, notificações, iniciar com o sistema.
4. Gerenciador de arquivos: "Abrir com" lista o Scriba; `xdg-open nota.md` depois de `install.sh --set-default`.
5. Segundo `xdg-open` com o Scriba aberto: a janela vem para a frente (L7).
6. `xdg-open 'scriba://open?…'`.
7. Exportar PDF (rota escolhida na 0.1.10), colar imagem.
8. `uninstall.sh`: o padrão anterior volta; `.desktop` e ícones somem.

### 8.9 O que só o usuário pode fazer

1. **Aprovar as mudanças de decisão no Spec** (D21, D36 e as novas). P1 a P13 já estão respondidas (§6).
2. **Autorizar o merge na `main` e a tag da 0.2.0** (P13). As 0.1.x saem como release por decisão já tomada (P1).
3. **Chave de assinatura.** O par e o secret já existem. Só o usuário pode confirmar que a cópia offline da chave privada está guardada (`packaging/KEYS.md`, passo 4). Sem ela, perder o secret obriga a gerar outro par, e quem já instalou teria de baixar a versão nova à mão.
4. **Verificação manual no Windows**, incluindo escolher o Scriba como padrão: o Windows não deixa um programa fazer isso.
5. **Verificação em Linux real:** exige uma máquina com Linux e GPU. O CI não substitui.
6. **Windows 11 e Smart App Control:** conferir numa máquina com Windows 11, se houver. O bloqueio é esperado (D28).
7. **Teclas mortas** em ABNT2 e internacional (Spec §4, pendente).
8. **Publicar** as notas do release e trocar o "Estado" do README.

### 8.10 Riscos

- **Primeira execução em Linux real no fim do caminho.** Um defeito de GPU, Wayland ou bandeja só aparece no passo 9. Mitigação: se o usuário tiver acesso a uma máquina Linux antes, rodar o passo 9 com qualquer 0.1.x publicada como `-rc`. Quanto antes, melhor.
- **Trocar o vault da janela por um arquivo avulso** (P10) pode incomodar quem usa o Scriba como padrão e trabalha num vault. O botão "Voltar para" reduz o custo, não elimina.
- **Associação só pelo instalador** (P9) depende de o usuário ler as notas do release. Hoje é provável que a única cópia instalada seja a do próprio usuário, o que torna o risco pequeno.
- **Comportamento do Windows com associações** muda entre versões; por isso o plano não depende de virar padrão sozinho.

## 9. Atualizações do Spec e do README

Cada atualização entra **antes** do código do item, no primeiro commit da versão, depois da aprovação do usuário.

| Versão | Onde | O quê |
|---|---|---|
| 0.1.3 | D27; §4, linha da fase v0.1; README "Estado" | Corrigir: o par de chaves e o secret existem desde 2026-12-10; as versões 0.1.0 a 0.1.2 estão publicadas |
| 0.1.3 | §4; decisão nova (proposta: D49) | Linha "0.2.0 — recomendações do Obsidian", apontando para este plano. Regras R1 a R6 e o limite de 800 linhas |
| 0.1.4 | §3.1 | "Variáveis de template": fechado (`{{title}}`, `{{date}}`, `{{time}}`, formatos, `{{cursor}}`) |
| 0.1.4 | D38; D21 | D38: a pasta de anexos passa a existir de fato; registrar as chaves de `.scriba/config.json`. D21: lista do que mora em `.scriba/` |
| 0.1.6 | D21 | `.scriba/types.json` |
| 0.1.9 | **D36** | Reabrir. Texto proposto: "Sem kanban. **Ampliação (0.1.9):** blocos de código `query` e `tasks` mostram resultado no live preview e na Leitura, com o subconjunto do plano da 0.2. Fora desses blocos não há linguagem de consulta; o painel de tarefas continua com filtros fixos." |
| 0.1.9 | §5; decisão nova | Bases entra em "Dentro", com o escopo de P7: tabela, filtros, edição de célula, resumos; sem fórmulas, cards e lista |
| 0.1.8 | **D21** | Ampliar. Texto proposto: "Sem temas CSS/snippets. **Ampliação (0.1.8):** um `theme.json` na configuração do usuário troca cores por tokens, com um conjunto para o claro e outro para o escuro. Só cores; nada de CSS." |
| 0.1.10 | Decisão nova; §6 | Exportação: HTML único gerado no core; rota do PDF escolhida e por quê; dependências novas |
| 0.1.10 | Decisão nova; D30 | Linha de comando e `scriba://`, com as regras de segurança; o canal da instância única passa a levar comandos |
| 0.2.0 | D25; D8; §4; §7; README | D25: associação de `.md` pelo instalador e pelo `install.sh`, e o item "Abrir no Scriba" (W10, limitação W11). D8: vault conhecido e modo avulso restrito. §4: situação e desempenho medido. README: instalar, associação, CLI, exportação, estado |
| 0.2.0 | Decisão nova; D30 | Servidor MCP (M1 a M10): entrada, ferramentas, acesso por vault, limites, conflito; o canal da instância única ganha `Changed` |
| 0.2.0 | Decisão nova; §5 | Redesenho: o canvas como referência visual, tokens padrão novos, cor de destaque escolhida |

Proposta para confirmação do usuário (T30, fora do escopo do calendário): nota do dia e tempo registrado na célula do mês, e o painel do dia se exigir dados novos.

Itens de "Verificar" do Spec §3.1 que este plano toca e não resolve: notificações e GPU em Linux (só o passo 9 de §8.8 responde).

## 10. Resumo

| Versão | Itens | Esforço (dias úteis) |
|---|---|---|
| 0.1.3 | Nenhum dos 32: divisão dos 16 arquivos acima de 800 linhas; Spec e README em dia. **Fechada** | 6 a 8 |
| 0.1.4 | Voltar e avançar · Ribbon · Links sem destino visíveis · Zoom e fonte da interface · Variáveis de template · Arquivos e links · Realce e comentários | 15 a 18 |
| 0.1.5 | Autocompletar links · Menções sem link · Referências a blocos e seções · Prévia ao passar o mouse | 18 a 20 |
| 0.1.6 | Callouts · Dobrar títulos e listas · Painel de Properties · Opções do editor | 20 |
| 0.1.7 | Cabeçalho do painel · Título dentro da nota · Abas fixadas · Painel de links de saída · Colar com inteligência · Extrair e mesclar notas · Controles ao passar o mouse | 18 a 20 |
| 0.1.8 | Paleta com fixados e recentes · Busca nas configurações · Barra de status útil · Workspaces · Cores por tokens · Ribbon e barra de status configuráveis | 16 a 19 |
| 0.1.9 | Blocos de consulta · Bases (consulta e tabela; edição, resumos, base dentro da nota) | 25 a 28 |
| 0.1.10 | Exportar para PDF e HTML · Linha de comando e links scriba:// | 16 a 20 |
| 0.2.0 | Redesenho visual · Servidor MCP · Associação de `.md`, "Abrir com" e "Abrir no Scriba" · Abertura de arquivo avulso · Verificação manual em Windows e Linux · Release | 30 a 40 (redesenho e MCP provisórios) |
| **Todas** | **Portões de qualidade (§5):** regras R1 a R6, G1 a G9 (formatação, clippy, testes, CI nos dois sistemas, revisão do diff, limite de 800 linhas, desempenho D40) e V1 a V7 (protótipo, capturas, temas, idiomas, teclado, consistência) | 1 a 1,5 dia por parte, já contado nos números acima |
| **Total** | 32 recomendações em 7 versões, mais preparação e a 0.2.0 com redesenho e MCP | **164 a 193** (cerca de 35 semanas) |

Prioridade alta fecha na 0.1.6. As três recomendações recusadas não aparecem em nenhuma versão.

Nota (T31, Configurações I): a prévia do Editor é um bloco de texto com fonte, tamanho, altura e largura ao vivo, e não o MarkdownEditor em modo Leitura (R1), que pede uma nota aberta; a coluna de 720 px vale para os itens desenhados à mão, pois o componente de configurações não expõe a largura dos itens com título; o NumberField não tem sufixo de unidade, então a unidade (px, ×) vai no título.

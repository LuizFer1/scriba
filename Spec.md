# Scriba — Spec

> **Status:** aprovado pelo usuário em 2026-12-09, após grilling de 5 rodadas (48 decisões). Base para o plano de implementação.
> **Última atualização:** 2026-12-09

## 1. Objetivo (declarado pelo usuário)

Leitor/editor de Markdown desktop, escrito em Rust, que junta notas e gestão de tempo/tarefas num só aplicativo.

### 1.1 Funcionalidades pedidas

| Área | Funcionalidade |
|---|---|
| Notas | Criação de nota |
| Notas | Modo de edição |
| Notas | Modo de visualização |
| Leitor | Personalização (tamanho da fonte, formatação…) |
| Tempo | Eventos |
| Tempo | Alarmes |
| Tempo | Timers |
| Tempo | Pomodoros |
| Tempo | Calendário |
| Tarefas | Tarefas |
| Tarefas | Rastreio de tempo por tarefa |
| Tarefas | Mapa de nodes para tarefas que se ligam (estilo Obsidian) |
| Extra | Outras funções do Obsidian (ver D7) |

### 1.2 Restrições técnicas declaradas

- Linguagem: **Rust**
- UI: **GPUI**
- Plataformas: **Windows e Linux** (macOS fora)
- Executável **sem assinatura** de código
- **Atualização automática** seguindo os releases do GitHub

## 2. Decisões confirmadas

| # | Decisão | Confirmado em |
|---|---|---|
| D1 | **Fonte da verdade:** arquivos `.md` puros numa pasta (vault). Nenhum banco é dono do conteúdo. | Rodada 1 |
| D2 | **Dados estruturados** (tarefas, eventos, alarmes, tempo) vivem em texto dentro do vault. SQLite só como índice descartável, reconstruível a partir dos arquivos e guardado fora do vault (pasta de cache do usuário), para não ser sincronizado. | Rodada 1 |
| D3 | **Compatibilidade com Obsidian:** abre um vault Obsidian existente sem estragar nada (wikilinks, tags, frontmatter, embeds). Sem compatibilidade com plugins. | Rodada 1 |
| D4 | **Edição com live preview desde o início.** O modo de edição já renderiza o Markdown enquanto se digita. (Decisão do usuário, contra a proposta de adiar.) | Rodada 1 |
| D5 | **Segundo plano:** fechar a janela minimiza para a bandeja; o processo segue vivo e dispara notificações nativas. Iniciar com o sistema é opção, desligada por padrão. | Rodada 1 |
| D6 | **Fases:** v0.1 leitor/editor + auto-update → conhecimento → tarefas → tempo → calendário → grafo (ver §4). | Rodada 1 |
| D7 | **Escopo estilo Obsidian** conforme §5, incluindo os não-objetivos. | Rodada 1 |
| D8 | **Vaults:** um vault por janela, com troca de vault e lista de recentes. **Ampliada na 0.2.0 (arquivo aberto de fora):** A2, um `.md` dentro de um vault conhecido (o caminho mais longo de `recent_vaults` que é ancestral do arquivo) troca a janela para esse vault e abre a nota; A3, arquivo sob uma pasta com `.scriba/` abre a pasta como vault e a põe nos recentes; A4, sob uma pasta com `.obsidian/` que o Scriba nunca abriu, pergunta "abrir o vault inteiro ou só esta nota?" e lembra a resposta para aquela pasta; A5, arquivo fora de qualquer vault abre no modo avulso restrito, que não lê, indexa nem vigia a pasta inteira e não cria `.scriba/`. **Limitação (P10):** o arquivo avulso ocupa a janela no lugar do vault, com o botão "Voltar para" que reabre o vault com as abas de antes; quem usa o Scriba como padrão e trabalha num vault sente a troca. | Rodada 1, plano 0.2.0 |
| D9 | **Idioma:** pt-BR e inglês desde o início, strings externalizadas. | Rodada 1 |
| D10 | ~~Nome: Textus (binário `textus`).~~ Substituída por D42. | Rodada 1 |
| D11 | **Projeto pessoal, repositório público no GitHub, licença open-source.** Licença definida em D29. | Rodada 1 |
| D12 | **Modos do editor:** Live preview (padrão), Fonte (texto cru) e Leitura (somente leitura). | Rodada 2 |
| D13 | **Alcance do live preview na v0.1:** tudo renderiza no live preview já na v0.1, incluindo tabelas, imagens e embeds. Ordem: elementos de texto dentro do portão de duas semanas (D24); tabelas, imagens e embeds em seguida, ainda na v0.1. | Rodada 3 |
| D14 | **Salvamento:** autosave ligado por padrão, com opção de desligar (aí vale salvar manual, com indicador de "não salvo"). O app vigia o disco e recarrega mudanças externas; em conflito, a versão do disco ganha e a local vai para um arquivo de conflito ao lado. | Rodada 2 |
| D15 | **Tarefas:** checkbox `- [ ]` em qualquer nota, com metadados de prazo, agendamento, início, recorrência, prioridade, conclusão, id e dependência. **Sem emojis** (decisão do usuário); sintaxe textual em D31. | Rodada 2 |
| D16 | **Tempo e pomodoros:** logs em texto dentro do vault (`.scriba/time/AAAA-MM.md`), uma linha por sessão, referenciando a tarefa pelo id. A nota não é reescrita a cada start/stop; a tarefa ganha id automático na primeira cronometragem. | Rodada 2 |
| D17 | **Eventos:** uma nota por evento, com frontmatter (`start`, `end`, `repeat`, `reminder`), em pasta configurável (padrão `Eventos/`). | Rodada 2 |
| D18 | **Alarmes e timers:** alarme = lembrete com data/hora preso a evento ou tarefa, ou avulso (evento sem duração, salvo no vault). O formato de nota de evento nasce na v0.4, junto com os alarmes; a v0.5 acrescenta as visões de calendário. Timer regressivo e cronômetro avulsos são efêmeros: estado do app, sobrevivem a reinício, fora do vault. | Rodada 2 |
| D19 | **Calendário externo:** sem integração na v1 (Google/Outlook/CalDAV). Import/export `.ics` é item futuro. | Rodada 2 |
| D20 | **Grafo:** dois grafos. Notas (aresta = link) e tarefas (aresta = dependência, agrupadas e coloridas pela nota de origem). **Ampliação (2026-12-10, v0.1.1):** no grafo de notas, um valor de propriedade do frontmatter que resolve para uma nota existente também é aresta (ligado por padrão), e as tags podem aparecer como nós (desligado por padrão). Essas arestas existem só no grafo: não entram em backlinks nem em renomeação. | Rodada 2 |
| D21 | **Personalização:** tema claro/escuro/sistema, fonte de texto e de código, tamanho, altura de linha, largura máxima da linha, cor de destaque. Aparência é global (config do usuário no SO, incluindo `editor.hover_preview`); o que é do vault fica em `.scriba/`. `.obsidian/` nunca é lida nem alterada. **Implementação (v0.1.4):** `.scriba/` guarda `config.json` (configurações do vault), `session.json` (abas, painéis (com `pinned`, as abas fixadas, por painel) e pastas abertos, o histórico de navegação e as `folds`, dobras por nota), `favorites.json` (favoritos), `types.json` (tipos das propriedades), `time/` (logs de tempo, D16) e `graph/` (layouts salvos do grafo) e, desde a 0.1.8, `workspaces.json` (sessões nomeadas). Sem temas CSS/snippets. **Ampliação (0.1.8):** um `theme.json` na configuração do usuário troca cores por tokens, com um conjunto para o claro e outro para o escuro. Só cores; nada de CSS. Tokens: `background`, `foreground`, `muted`, `border`, `accent`, `link`, `heading`, `highlight`, `selection`, `sidebar`, `status_bar` e um por grupo de callout (`callout_note`, `callout_abstract`, `callout_info`, `callout_todo`, `callout_tip`, `callout_success`, `callout_question`, `callout_warning`, `callout_failure`, `callout_danger`, `callout_bug`, `callout_example`, `callout_quote`). Desde a 0.1.8 `session.json` guarda também o estado das barras laterais (`left_open`, `right_open`) e a vista aberta em cada uma (`left_view`, `right_view`), e as chaves globais `palette` (`pinned`, `recent`), `ribbon` e `status_bar` entram na configuração do usuário. Sem lista gravada, `ribbon` e `status_bar` mostram todos os itens, e uma vista nova entra no fim; depois de personalizar, vale só a lista gravada, e uma vista nova fica oculta até ser ligada. **Opções de editor (v0.1.6, globais):** `line_numbers`, `auto_pair`, `indent_with`, `indent_size`, `default_mode`, `properties` e, desde a 0.1.7, `inline_title`. | Rodada 2 |
| D22 | **Teclado:** atalhos reconfiguráveis e paleta de comandos. Sem modo vim. | Rodada 2 |
| D23 | **Base técnica:** GPUI Kit (`gpui-component`) sobre a linhagem `gpui-pre`, versões travadas; `gpui-tray` para bandeja; `pulldown-cmark` como parser, com passe próprio para embeds, tags e block-ids. **Block-ids (v0.1.5):** o passe próprio existe desde a 0.1.5, com leitor único `links::block_id`; o bloco é o parágrafo ou o item inteiro, e para estruturas o id fica em linha própria, como na ajuda do Obsidian. | Rodada 2 |
| D24 | **Live preview com portão:** editor próprio. Primeira tarefa do projeto é um protótipo com prazo fixo de duas semanas; se não ficar utilizável, a v0.1 sai com Fonte + Leitura e o live preview vai para a v0.2. | Rodada 2 |
| D25 | **Empacotamento:** Windows com instalador por usuário (sem admin, `%LocalAppData%`) + zip portátil. Linux com tarball em `~/.local`. AppImage depois; deb/rpm/Flatpak fora. **Ampliada na 0.2.0 (associação de `.md`):** a tarefa "Associar arquivos .md" do instalador do Windows registra o ProgID, "Abrir com", o verbo "Abrir no Scriba" (W10, em `SystemFileAssociations\.md`, que vale seja qual for o app padrão) e as capacidades de Aplicativos padrão, só em HKCU e sem nunca gravar o valor padrão de `.md`; o desinstalador remove as chaves. O zip portátil não grava nada (W7). **Limitação do Windows 11 (W11):** o verbo clássico aparece em "Mostrar mais opções" (Shift+F10), não no menu curto; o menu curto exige `IExplorerCommand` e pacote com identidade (MSIX ou pacote esparso), fora da 0.2.0. No Linux, o `.desktop` declara `text/markdown`, `text/x-markdown` e o esquema `scriba`, e `install.sh --set-default` guarda o padrão anterior para o `uninstall.sh` restaurar. Quem se atualizou sozinho não ganha a associação: precisa reinstalar com o instalador da 0.2.0 (W8) ou rodar o `install.sh` (L6). | Rodada 2, plano 0.2.0 |
| D26 | **Updater:** `self_update` lendo o GitHub Releases; checa ao abrir e a cada 6 h, baixa em segundo plano, avisa e aplica ao reiniciar; pode ser desligado; só canal estável. **Implementação (2026-12-10):** feito com código próprio em `scriba-core::update` e `ureq`, sem o crate `self_update`; o comportamento decidido é o mesmo. | Rodada 2 |
| D27 | **Autenticidade das atualizações:** assinatura própria ed25519 (zipsign); chave pública embutida, privada em secret do GitHub Actions. "Sem assinatura" = sem certificado de código do SO. **Implementação (2026-12-10):** assinatura ed25519 direta num arquivo `.sig` separado por pacote (cobre o nome do arquivo, que inclui a versão, e o conteúdo), em vez de zipsign. Desvio de D26 e D27 aceito pelo usuário em 2026-12-10. O par de chaves e o secret `SCRIBA_SIGNING_KEY` existem desde 2026-12-10 (chave pública em `packaging/update-public-key.txt`, commit e907739). | Rodada 2 |
| D28 | **Limitações de não assinar** aceitas e documentadas no README: aviso do SmartScreen; bloqueio com Smart App Control ativo no Windows 11. | Rodada 2 |
| D29 | **Licença:** Apache-2.0; nenhum código GPL do Zed é reutilizado. | Rodada 2 |
| D30 | **Instância única.** Sem bandeja disponível (ex.: GNOME padrão), o app só segue em segundo plano se a opção estiver ligada; abrir de novo traz a janela de volta. **Ampliada na 0.1.10:** o canal leva também comandos (`Run`: abrir, criar nota, acrescentar tarefa); o JSON de `Activate` e `Open` não muda; quem envia cai para `Activate` quando uma instância principal antiga não responde ok ao pedido novo, e uma principal nova trata pedido desconhecido como `Activate`, nunca abre segunda instância. **Ampliada na 0.2.0:** o canal ganha `Changed` (lista de caminhos que o servidor MCP gravou, para o app conferir o disco na hora, sem trazer a janela) e `Open` ganha `line` (linha a partir de 1, opcional; ausente nos pedidos antigos). | Rodada 2, plano 0.1.10 e 0.2.0 |
| D31 | **Sintaxe da tarefa:** campos inline no formato Dataview: `[due:: 2026-12-15]`, `[scheduled::]`, `[start::]`, `[repeat::]`, `[priority:: lowest/low/medium/high/highest]`, `[completion::]`, `[id::]`, `[dependsOn::]`. No live preview aparecem como etiquetas compactas. | Rodada 3 |
| D32 | **Matemática (LaTeX) e diagramas (Mermaid):** fora da v0.1 em todos os modos; aparecem como bloco de código. Entram depois, se houver renderizador viável em Rust. | Rodada 3 |
| D33 | **Chaves gravadas nos arquivos sempre em inglês** (`due`, `start`, `end`, `reminder`…), independente do idioma da interface. | Rodada 3 |
| D34 | **Recorrência:** tarefa concluída gera a próxima ocorrência na linha de baixo. Evento: diária/semanal/mensal/anual, com intervalo e data final opcionais. Sem regras exóticas. | Rodada 3 |
| D35 | **Pomodoro:** 25/5, pausa longa de 15 a cada 4 ciclos, tudo configurável. Tarefa vinculada é opcional. Só o foco conta como tempo da tarefa; pomodoro interrompido registra o tempo parcial. | Rodada 3 |
| D36 | **Visão de tarefas:** painel do vault inteiro com filtros fixos (hoje, próximas, atrasadas, sem data, concluídas) e agrupamento por nota, data ou prioridade. Sem kanban. **Ampliação (0.1.9):** blocos de código `query` e `tasks` mostram resultado no Live e na Leitura, com o subconjunto do plano da 0.2; fora desses blocos não há linguagem de consulta, e o painel de tarefas continua com filtros fixos. Subconjunto final: `query` entende termos, frases, `tag:`, `path:` e `-termo` (também `-"frase"`, `-tag:`, `-path:`); operadores só do Obsidian (`file:`, `line:`, `section:`, `block:`, `content:`, `task:` e afins) viram aviso. `tasks` entende `done`, `not done`, `due before|after|on`, `path includes` e `group by note|date|priority`; linha desconhecida vira aviso e o resto vale. | Rodada 3 |
| D37 | **Relatórios de tempo:** totais por dia/semana/mês, por tarefa, nota e tag; exportação CSV; entregues junto com o rastreio. **Dashboard** fica como item futuro (pedido do usuário). | Rodada 3 |
| D38 | **Arquivos e links:** apagar manda para a lixeira do sistema; renomear/mover atualiza os links; imagem colada vai para pasta de anexos configurável. **Implementação (v0.1.4):** a pasta de anexos existe como configuração (`attachment_location` e `attachment_folder`); o colar e o soltar usam a pasta desde a 0.1.7. A imagem colada vira "Colado AAAAMMDDHHmmss.png" ou "Pasted image AAAAMMDDHHmmss.png", conforme o idioma (P4); BMP é convertido para PNG e os outros formatos são gravados como vieram. Chaves de `.scriba/config.json`: `daily_folder`, `daily_format`, `daily_template`, `templates_folder`, `events_folder`, `link_format`, `link_style`, `attachment_location`, `attachment_folder`, `excluded_folders`, `tree_sort`, `date_format`, `time_format`. | Rodada 3 |
| D39 | **Plataformas mínimas:** Windows 10 e 11 x64; Linux x86_64 (glibc), X11 e Wayland, com GPU compatível. ARM fora. | Rodada 3 |
| D40 | **Desempenho-alvo** (metas, não promessas da v0.1): vault de 10 mil notas abre em até 2 s com índice em cache; digitação sem atraso perceptível em nota de 1 MB; busca full-text em até 200 ms. Na 0.2.0 o desempenho fica "a medir em release" (§4). | Rodada 3 |
| D41 | **Arquitetura, testes e CI:** workspace com `scriba-core` (vault, links, índice, preview, busca), `scriba-features` (desde a 0.2.2: tarefas, tempo, grafo, bases e exportação), os dois sem GPUI e cobertos por testes, e `scriba-app` (UI). O `scriba-core` não conhece nenhuma feature; `boundaries_tests.rs` confere isso e as relações permitidas entre features. GitHub Actions em Windows e Ubuntu; tag `v*` compila, assina e publica o release. | Rodada 3 |
| D42 | **Trocar de nome antes do primeiro release**, por colisão com outro app Markdown chamado Textus. Novo nome em D48. | Rodada 4 |
| D43 | **Índice de links na v0.1:** resolução de wikilinks e embeds, clique para navegar e atualização de links ao renomear. Backlinks, tags, busca full-text e quick switcher seguem na v0.2. | Rodada 4 |
| D44 | **Tarefas em emoji de vaults existentes:** o Scriba lê os dois formatos (emoji e Dataview), grava só Dataview e nunca converte uma tarefa não editada. Ressalva aceita: o Obsidian Tasks em formato emoji deixa de ler os metadados das tarefas editadas no Scriba. | Rodada 4 |
| D45 | **Grafo de tarefas:** arestas de dependência (`dependsOn`) e de subtarefa (checkbox indentado). Arrastar de um nó a outro cria dependência e grava `id`/`dependsOn` nas notas. | Rodada 4 |
| D46 | **Alarmes:** alarme vencido com o app fechado aparece como "perdido" ao abrir. Som opcional (padrão do sistema). Soneca de 5/10/15 min. | Rodada 4 |
| D47 | **Dashboard (futuro, após v0.6):** tela inicial com tarefas de hoje e atrasadas, próximos eventos, tempo rastreado no dia/semana e pomodoros concluídos. | Rodada 4 |
| D48 | **Nome: Scriba** (escolha do usuário); binário `scriba`. Checagem de 2026-12-09: o crate `scriba` no crates.io está ocupado (utilitário de terminal, v0.5.0), então o app não é publicado no crates.io e os crates do workspace são `scriba-core` e `scriba-app`. No GitHub só há homônimos pequenos de outras áreas. Marcas e produtos comerciais não verificados. | Rodada 5 |
| D49 | **Regras de código (R1 a R6, §5.1 do plano):** R1 menos código (reaproveitar, apagar código morto, abstração só no segundo uso); R2 legível (funções curtas, nomes claros); R3 no máximo 800 linhas por `.rs`, alerta aos 600, testes em arquivo irmão, divisão em commit próprio sem mudança de comportamento, testes de integração como módulos do mesmo binário; R4 um módulo por recurso, lógica da base em `scriba-core`, das features em `scriba-features` e UI em `scriba-app`; R5 sem `unwrap`/`expect`/`panic`/índice que estoure fora de testes; R6 dependência nova só com justificativa e licença compatível com Apache-2.0. | Rodada do plano 0.2, 2026-12-11 |
| D50 | **Bases (0.1.9):** P6, leitor de YAML (`saphyr`, §6) no `scriba-features` só para arquivos `.base`; o frontmatter das notas continua com o leitor atual. P7, escopo até a 0.2.0: só tabela, com filtros, edição de célula e resumos; sem fórmulas e sem cards nem lista desenhados, e a interface não regrava o `.base`. Filtro que o Scriba não entende mostra erro no lugar das linhas, nunca dados errados com cara de certos. Implementado: árvores `and`, `or`, `not`; comparações de propriedade com literal (`==`, `!=`, `>`, `>=`, `<`, `<=`); `file.inFolder("…")`, `file.hasTag("…")`; teste de vazio e de "contém"; propriedades `file.name`, `file.path`, `file.folder`, `file.ext`, `file.size`, `file.mtime`, `file.ctime`, `file.tags`; outro campo `file.` dá erro também em `order` e `sort`. Resumos: Count, Sum, Average, Min, Max, Filled, Empty, Unique. A chave `sort` (`[{property, direction: ASC|DESC}]`) é lida, mas a forma gravada pelo Obsidian não foi conferida (a conferir). Visões `cards` e `list` rodam como tabela, com aviso. O comando `base.new` cria um `.base` modelo e o abre; um `.base` abre em aba como tabela, com o modo Fonte para ver o YAML. `![[arquivo.base]]` desenha a tabela viva, só leitura. | Plano 0.1.9 |
| D51 | **Exportação (0.1.10):** HTML único gerado no `scriba-features` com `pulldown-cmark` (recurso `html`) e passes próprios: embeds até 3 níveis, `%%` removido, `==realce==` como `<mark>`, callouts, caixas de tarefa desabilitadas, links internos como texto, externos mantidos, HTML cru da nota escapado. CSS do tema claro embutido; imagens como `data:`; nenhuma referência externa (fonte, script, `src` http). Frontmatter fora por padrão, opcional como tabela. `query`, `tasks` e `base` saem como o resultado do momento, em texto; matemática e Mermaid como bloco de código (D32). Opções em `export` do `settings.json`, mostradas e lembradas no próprio diálogo (P19). **PDF (P8):** rota (b), imprimir o próprio HTML num navegador instalado e sem interface: Edge ou Chrome no Windows, Chromium ou Chrome no Linux, com aviso antes de pedir o destino quando não houver navegador. Parâmetros confirmados com um Edge real: `--headless --disable-gpu --no-pdf-header-footer --user-data-dir=<pasta temporária> --print-to-pdf=<saída> file://<html>`; o papel, a margem e o número de página vêm do `@page` do CSS embutido (`size`, `margin` e `@bottom-center { content: counter(page) }`), o que dá A4 com margens, título e número em cada página. O PDF é impresso numa pasta temporária fora do vault, e o navegador é morto se passar do prazo. A rota (a), Rust puro, foi descartada: exigiria um crate de PDF com fontes e layout próprios (peso e qualidade de tipografia piores que os do navegador). **Dependências:** `pulldown-cmark` com o recurso `html`, que traz o `pulldown-cmark-escape` (MIT); base64 próprio, para os `data:` das imagens, sem crate; `windows-sys` com o recurso `Win32_System_Console` (D52), de um crate já usado. Nunca grava no vault sem o usuário escolher o destino. | Plano 0.1.10 |
| D52 | **CLI e `scriba://` (0.1.10):** gramática `scriba open <nome ou caminho> [--create]`, `scriba new <nome> [--content TEXTO]`, `scriba task add <texto> [--note N] [--due AAAA-MM-DD]`, `--vault V`, `--help`, `--version`; `scriba ./open` abre um arquivo chamado `open`; `--` encerra as opções. Gramática final: `scriba [arquivo]` segue valendo; só `open`, `new` e `task` (com `add`) são subcomandos; `--vault` aceita nome de pasta de vault recente ou caminho; `--content`, `--note` e `--due` levam um valor; opção desconhecida ou faltando valor é uso errado. No Windows, com argumentos, o processo anexa ao console do pai (`AttachConsole`, `Win32_System_Console`) para `--help` e erros aparecerem no terminal. Pedido que a instância principal não entende cai para ativar a janela. Saídas 0 (ok, inclusive `--help` e `--version`), 1 (erro de execução: vault ou nota inexistente, pedido grande demais) e 2 (uso errado). Vault desconhecido: erro e lista dos vaults conhecidos (P20). Sem `--vault` vale o vault aberto (`last_vault`). Links `scriba://open`, `new` e `task` exigem `vault=`, só por nome de vault conhecido. **Segurança:** `open` de nota existente não pede confirmação; `new` e `task` sempre mostram diálogo com vault, nota e texto inteiro antes de gravar, sem "não perguntar de novo"; o caminho passa por `VaultPath` (recusa `..`, absoluto e letra de unidade), nada fora do vault é lido ou gravado; nenhum link executa comando por id, troca configuração ou abre arquivo fora de vault; pedido acima de 64 KiB é recusado; a CLI, digitada pelo usuário, não pede confirmação; o texto da tarefa é uma linha (quebras recusadas). Esquema registrado pelo instalador do Windows (`HKCU\Software\Classes\scriba`) e pelo `install.sh` (Linux); o zip portátil não registra; quem se atualizou sozinho não tem o esquema (README). | Plano 0.1.10 |
| D53 | **Servidor MCP (0.2.0, M1 a M10):** `scriba mcp [--vault V]`, stdio, JSON-RPC 2.0 (M1). O `main.rs` desvia para o MCP antes do GPUI, da instância única e do atualizador: sem trava, sem rede; na saída padrão só vai protocolo, diagnóstico vai para a saída de erro. Crate `scriba-mcp` (biblioteca, sem GPUI) que usa só `scriba-core`, `scriba-features`, `serde_json` e o `jiff` já do workspace; o que mora no app entra por um `Host` (M2). Protocolo: revisão mais recente conferida na implementação, `2025-11-25` (const `SUPPORTED_VERSIONS` em `protocol.rs`, com `2025-06-18`, `2025-03-26` e `2024-11-05`); responde com a versão do cliente se suportada, senão com a sua (M3). Arquivos primeiro, app quando houver (M4): lê e grava pelo `scriba-core` com o app aberto ou fechado e, aberto, avisa por `Request::Changed`; aba sem alterações recarrega, aba com alterações não salvas guarda o texto da pessoa numa cópia de conflito. Índice sem GPUI no core; o cache SQLite é aberto só para leitura e nunca gravado (M5). **Ferramentas:** leitura `list_vaults`, `list_notes`, `read_note`, `search`, `backlinks`, `outgoing_links`, `list_tags`; escrita `create_note`, `append_to_note`, `replace_in_note`, `set_property`; organização `rename_note`, `move_note`, `delete_note`; tarefas e tempo `list_tasks`, `add_task`, `set_task_status`, `daily_note`; controle do app `open_in_app`. **Acesso por vault (M6):** `agent_access` em `settings.json` global (não em `.scriba/`, para o agente não mudá-lo), por caminho canônico do vault, com `off` (padrão), `read` ou `write`; sem acesso, toda chamada devolve erro claro. **Limites (M7):** texto gravado de no máximo 1 MiB por chamada; todo caminho passa por `VaultPath` (recusa `..`, absoluto e letra de unidade) e o servidor recusa `.scriba/`, `.obsidian/` e arquivos que não sejam nota; apagar manda para a lixeira do sistema (D38), pasta só vazia; renomear e mover reescrevem os links das outras notas, devolvem quantos e recusam destino existente. **Conflito (M8):** `read_note` devolve o carimbo opaco do arquivo; `replace_in_note` e `set_property` o recebem e recusam se o arquivo mudou; `replace_in_note` exige que o trecho apareça exatamente uma vez. `--vault` fixa um vault; sem ele, valem os vaults com acesso ligado (M9). **Windows (M10):** o executável é de janela; se o cliente MCP não conseguir usar o stdio, o plano B é um `scriba-mcp.exe` de console no mesmo pacote. | Plano 0.2.0 |
| D54 | **Redesenho (0.2.0):** o canvas "Redesenho das telas do Scriba", aprovado em 2026-12-15 e editado à mão pelo usuário, é a referência visual; a versão publicada vale mais que qualquer gerador local. Tokens padrão novos em `theme/mod.rs`; laranja é a cor de destaque padrão (azul continua como opção) e o `primary` é `#c2410c`; contraste mínimo de 4,5:1 para texto. Itens marcados "proposta" no canvas ficam fora. Sem mudança de comportamento. | Plano 0.2.0, 2026-12-15 |

## 3. Decisões em aberto

Nenhuma.

## 3.1 Pendências sem decisão de produto

**Verificar**
- Notificações nativas na linhagem `gpui-pre` em Windows e Linux; se faltar, usar `notify-rust`.
- Comportamento em Linux sem GPU/Vulkan funcional e em VM.
- Qualidade real dos renderizadores Rust de LaTeX e Mermaid (D32).

**Fechado na 0.1.4**
- Variáveis de template: `{{title}}`, `{{date}}`, `{{time}}`, com formato opcional (`{{date:DD/MM}}`, `{{time:HH}}`) e `{{cursor}}` para a posição inicial do cursor (só o primeiro vale). Sem formato, valem `date_format` (padrão `YYYY-MM-DD`) e `time_format` (padrão `HH:mm`). Outras chaves ficam como estão.

**Definir no plano de implementação**
- Formato exato da linha de log de tempo e esquema completo do frontmatter de evento.
- Formato de nome e pasta das notas diárias.
- Sintaxe da busca full-text.

## 3.2 Critério do portão do live preview (D24)

O protótipo conta como **utilizável** quando, numa nota de 2 mil linhas no Windows, tudo abaixo vale:

1. **Renderização:** títulos, negrito, itálico, tachado, código inline, links, wikilinks, listas, checkboxes, citações, blocos de código e linha horizontal aparecem formatados, com os marcadores escondidos fora do bloco sob o cursor e revelados nele.
2. **Digitação:** inserir e apagar texto, Enter, Backspace e Delete funcionam em qualquer posição, sem o cursor pular para outro lugar quando um marcador aparece ou some.
3. **Acentos:** teclas mortas do teclado ABNT2 e internacional produzem `á`, `ã`, `ç`, `ê` corretamente.
4. **Navegação:** setas, Home/End, Ctrl+setas, Page Up/Down e clique do mouse põem o cursor onde se espera, inclusive em linhas quebradas.
5. **Seleção e área de transferência:** selecionar com Shift e com o mouse, copiar, recortar e colar.
6. **Desfazer e refazer.**
7. **Fidelidade:** o arquivo salvo é byte a byte o texto digitado; abrir e salvar sem editar não altera o arquivo.
8. **Fluidez:** digitar não tem atraso perceptível.

Fora do portão, mas dentro da v0.1: tabelas, imagens e embeds no live preview (D13), e a verificação em Linux.

## 4. Fases (D6)

| Fase | Entrega | Situação (2026-12-10) |
|---|---|---|
| v0.1 — Leitor/editor | Abrir vault, árvore de arquivos, criar/renomear/apagar nota, três modos de editor (live preview completo, fonte, leitura), índice de links (wikilinks, embeds, navegação, renomear atualiza links), autosave, personalização básica, busca por nome, auto-update funcionando | Implementada e testada no Windows. Versões 0.1.0 a 0.1.2 publicadas e assinadas; o atualizador está ativo. Teclas mortas (portão 3.2, item 3) sem teste manual |
| v0.2 — Conhecimento | Backlinks, tags, busca full-text, quick switcher, paleta de comandos, notas diárias | Implementada e testada no Windows |
| v0.3 — Tarefas | Tarefas no Markdown, painel de tarefas, dependências, recorrência, rastreio de tempo, relatórios e CSV | Implementada e testada no Windows |
| v0.4 — Tempo | Timers, pomodoro, alarmes (com formato de nota de evento), notificações, bandeja | Implementada; no Windows real: notificação, bandeja e início com o sistema. Clique nos botões da notificação, som e retomada após suspensão sem verificação |
| v0.5 — Calendário | Edição de eventos pelo calendário, recorrência, visão mês/semana/dia, tarefas com data no calendário | Implementada e testada no Windows |
| v0.6 — Grafo | Mapa de nodes de notas e de tarefas | Implementada; arestas desenhadas em bitmap. Com 5 mil notas o layout leva 2 a 4 s e o redesenho com zoom atrasa até 0,2 s |
| 0.2.0 — recomendações do Obsidian | Ver [docs/plano-v0.2.md](docs/plano-v0.2.md) e [docs/obsidian-recomendacoes.md](docs/obsidian-recomendacoes.md) | Em andamento; 0.1.3 dividiu os arquivos acima de 800 linhas; 0.1.4 e 0.1.5 fechadas (autocompletar, menções, blocos, prévia); 0.1.6 fechada (callouts, dobras, Properties, opções de editor), com o frontmatter unificado num leitor só (`frontmatter/`); 0.1.7 fechada (cabeçalho do painel, título na nota, abas fixadas, links de saída, colar, extrair e mesclar, controles ao passar o mouse); 0.1.8 fechada (paleta com fixados e recentes, busca nas configurações, barra de status, workspaces, cores por tokens, ribbon e barra de status configuráveis); 0.1.9 e 0.1.10 fechadas (Bases, exportação, CLI e `scriba://`); 0.2.0: redesenho (D54), servidor MCP (D53), associação de `.md` e arquivo aberto de fora (D25, D8). Situação: implementada, a verificar à mão em Windows e Linux antes do release; desempenho de D40 a medir em release |
| Futuro | Dashboard, AppImage, import/export `.ics`, matemática e diagramas, modo vim | — |

**Verificação em Linux:** o CI compila e roda os testes em `ubuntu-latest` (verde em 2026-12-10); o aplicativo nunca foi aberto numa máquina Linux.

**Desempenho medido (D40, vault sintético de 10 mil notas, Windows, 2026-12-10):** janela visível em 1,0 s; árvore em 1,9 s; índice pronto em 2,3 a 2,7 s com cache (5,7 s sem); busca 19 ms; backlinks 0,09 ms. A meta de 2 s vale para a janela utilizável, não para o índice completo. O cache SQLite guarda o texto e os metadados das notas; links e tags são recalculados ao abrir.

**Desempenho medido na 0.2.2 (release, Windows, 2026-12-25, vault sintético de 10 mil notas, contra a 0.2.1):** janela em 0,25 s nas duas; índice pronto em 1,4 s com cache nas duas e em 1,9 s sem; busca de três palavras em 16 ms (17 ms na 0.2.1); digitar numa nota de 1 MB ocupa a interface por 14,5 ms por letra na mediana e 21 ms no pior caso (14,4 e 22 ms na 0.2.1).


## 5. Escopo estilo Obsidian (D7)

**Dentro:** wikilinks `[[nota]]`, backlinks, tags `#tag`, frontmatter YAML (properties), embeds `![[nota]]`, quick switcher, paleta de comandos, busca full-text, notas diárias, templates, abas e painéis divididos, outline da nota, favoritos, Bases (arquivos `.base`: tabela, filtros, edição de célula e resumos; sem fórmulas, sem visões de cards e lista desenhadas; a interface não regrava o `.base`, D50).

**Fora (não-objetivos):** sistema de plugins, sync/nuvem, mobile, canvas, publish, colaboração em tempo real, macOS.

## 6. Fatos levantados (pesquisa de 2026-12-09)

Confiança média salvo indicação: as fontes foram lidas por resumo, não na íntegra.

| Tema | Achado | Fonte |
|---|---|---|
| GPUI | Agora é repositório e crate próprios (`zed-industries/gpui`, Apache-2.0, pré-1.0, com quebras de API). `gpui` 0.3.0 saiu em 2026-12-09, primeira versão desde 0.2.2 (2025-10). Windows usa DirectX 11; Linux usa wgpu | github.com/zed-industries/gpui, crates.io/crates/gpui |
| Linhagens | Existem três incompatíveis entre si: `gpui` 0.3.0 oficial, `gpui-pre` (snapshot usado pelo GPUI Kit) e `gpui-ce`. GPUI Kit e `gpui-tray` hoje não combinam com o 0.3.0 oficial | crates.io/crates/gpui-component |
| GPUI Kit | Antigo gpui-component (longbridge), Apache-2.0, releases semanais. Tem editor de código, renderização Markdown somente leitura, listas virtuais, tabelas, gráficos, docks | github.com/longbridge/gpui-component |
| Live preview | O editor do GPUI Kit usa um tamanho de fonte e uma altura de linha. Fontes mistas, widgets inline e ocultar trechos não estão documentados. Não há editor Markdown com live preview pronto para GPUI | gpui-kit.com/component/editor |
| API para editor externo | O `gpui-base` 0.13 tem um módulo `text::editor_host` feito para editores que mantêm o próprio documento: o editor entrega a árvore de blocos (a mesma que o visualizador de Markdown desenha, com títulos, tabelas, imagens e blocos de código) e recebe a geometria de cada trecho de texto para posicionar cursor, clique e IME. Lido no código-fonte em 2026-12-09 (confiança alta quanto à existência; não exercitado ainda) | gpui-base-0.13.0/src/text/editor_host.rs |
| Tempo de abertura | Medido em 2026-12-09 no Windows, build `--release`, só o visualizador de leitura: a janela aparece em 1 a 2 s com notas de 20, 174 e 2.000 linhas. No build de debug a mesma nota de 174 linhas levou 26 s, então desempenho só se avalia em release. Mede o surgimento da janela, não o primeiro quadro pintado | medição local |
| Editor do Zed | Não reutilizável: GPL-3.0-or-later e cerca de 40 dependências internas (confiança alta) | zed/crates/editor/Cargo.toml |
| Busca nas configurações (0.1.8) | É a do GPUI Kit 0.13: as keywords são sem acento e em inglês, e o termo não é destacado. Nenhuma dependência nova: o `notify` foi reusado | gpui-component 0.13 |
| Grafo | Há canvas e desenho de paths, mas sem transformação geral de elementos: pan/zoom é feito à mão. Sem exemplo nem dado de desempenho para milhares de nós | gpui/crates/gpui/examples |
| Bandeja | GPUI não tem; PRs foram recusados. `gpui-tray` 0.3.0 funciona no loop do GPUI (Windows e StatusNotifierItem no Linux) | github.com/domenkozar/gpui-tray |
| Notificações | `gpui` 0.3.0 tem API de notificação do sistema; não verificado em quais plataformas funciona nem se existe no `gpui-pre`. Alternativa: `notify-rust` | docs.rs/gpui/0.3.0 |
| Autostart | `auto-launch` 0.6.1: chave Run no Windows; `.desktop` ou systemd de usuário no Linux | github.com/zzzgydi/auto-launch |
| Self-update | `self_update` 1.3.4 (MIT): GitHub Releases, checksums, verificação zipsign, troca com rollback; não eleva privilégio. Velopack pressupõe assinatura de código e exige .NET para empacotar | github.com/jaemk/self_update |
| Formatos Linux | Tarball em pasta do usuário e AppImage conseguem se autoatualizar. deb/rpm/Flatpak pertencem ao gerenciador de pacotes | docs.appimage.org |
| Sem assinatura | SmartScreen avisa em arquivo sem reputação baixado da internet; cada build novo começa do zero. Smart App Control (Windows 11) em modo ativo bloqueia código não assinado (confiança alta) | learn.microsoft.com |
| Integridade | SHA-256 do próprio release dá integridade, não autenticidade. Chave ed25519 embutida (zipsign ou minisign) dá autenticidade | github.com/jaemk/self_update |
| Parsers | `pulldown-cmark` 0.13.6: wikilinks, frontmatter, tarefas, tabelas, notas de rodapé, matemática e offsets de origem. Embeds, `#tags` e `%%comentários%%` não verificados em nenhum parser; `^block-ids` são tratados no passe próprio (0.1.5) | docs.rs/pulldown-cmark |

| Obsidian Tasks | Formato Dataview: `due`, `scheduled`, `start`, `created`, `completion`, `cancelled`, `repeat`, `priority`, `id`, `dependsOn`, `onCompletion`; lê `[]` e `()`, grava `[]`. O formato é uma configuração global: **só um por vez**, e o padrão é emoji (confiança alta) | publish.obsidian.md/tasks |
| Nome | Existe CatVinci-Studio/Textus: ambiente de escrita Markdown open-source (MIT), ativo, dono de textus.md e do cask Homebrew `textus`. O crate `textus` está ocupado (macro de templates). Há também TextUs, produto comercial de SMS (confiança alta) | github.com/CatVinci-Studio/Textus, crates.io/crates/textus |
| Matemática e diagramas | Existem renderizadores que se declaram Rust puro: `ratex-svg` (LaTeX para SVG, MIT), `merman` e `mermaid-rs-renderer` (Mermaid para SVG). `katex-rs` embute motor JS. Qualidade e cobertura não avaliadas | crates.io |
| Colar (0.1.7) | O GPUI 0.3.16 entrega texto, imagem e caminhos externos, mas não HTML. Colar HTML como Markdown não existe (P5), sem conversor nem dependência nova (G5). Colar imagem no Linux não foi verificado. O recurso `bmp` do crate `image` foi ligado (R6) | gpui 0.3.16 |
| Exportação e CLI (0.1.10) | PDF: `--headless --print-to-pdf` do Edge real gerou A4 com margens, título e número de página lidos do `@page`; `--no-pdf-header-footer` tira o cabeçalho padrão. `pulldown-cmark` 0.13.6 com o recurso `html` acrescenta só o `pulldown-cmark-escape` (MIT); sem crate de PDF, de base64 nem de URL. `windows-sys` ganha o recurso `Win32_System_Console` para `AttachConsole`. O esquema `scriba://` é registrado pelo instalador do Windows e pelo `install.sh`; o atualizador automático não registra | medição local, crates.io/crates/pulldown-cmark-escape |
| Leitor de YAML (0.1.9) | `saphyr` 0.4.1 (versão travada), licença MIT ou Apache-2.0, usado só no `scriba-features` para ler `.base` (P6). Dá a árvore YAML com tipos, sem derive, o que permite mostrar erro por filtro desconhecido. Descartados: o leitor próprio do frontmatter (não cobre listas aninhadas nem mapas) `serde_yaml` (arquivado, sem manutenção) e seus sucessores `serde_yaml_ng` e `yaml-rust2` (o derive do serde não deixa apontar o filtro desconhecido). Peso: três crates novos (`saphyr`, `saphyr-parser` e `hashlink`), Rust puro, sem código nativo, impacto pequeno no tempo de build | crates.io/crates/saphyr |

**Não verificado:** registros de marca para "Scriba"; comportamento do GPUI em Linux sem GPU/Vulkan funcional ou em VM; IME e escala fracionária no Wayland; `self_update` com AppImage.

**Dependências (0.2.0):** nenhuma nova. O `scriba-mcp` usa só `scriba-core`, `serde_json` e o `jiff` que o workspace já tem (R6).

## 7. Riscos identificados

- **Live preview completo na v0.1 (D4, D13):** é o item mais caro do projeto e está no caminho crítico da primeira entrega; não existe componente pronto. Mitigação: portão de duas semanas (D24), com critério em §3.2. A API `editor_host` do `gpui-base` (§6) cobre a parte de desenho e geometria, o que reduz o risco, mas ainda não foi exercitada. O portão cobre só os elementos de texto; tabelas, imagens e embeds inline não têm rede de segurança e podem atrasar a v0.1.
- **Renderizador do modo Leitura:** o Markdown do GPUI Kit usa o crate `markdown`, que não tem wikilinks. O modo Leitura (que também é o plano B de D24) provavelmente precisa de renderizador próprio sobre `pulldown-cmark`.
- **Escopo:** a lista equivale a três produtos (editor, gestor de tarefas/tempo, calendário). As fases de §4 são o que segura isso.
- **Sem assinatura:** aviso do SmartScreen no Windows e bloqueio total com Smart App Control ativo; o updater precisa de verificação própria (D27).
- **Ecossistema GPUI instável:** três linhagens incompatíveis e releases semanais com quebra. Travar versões e reservar tempo para upgrades.
- **Dependência de GPU no Linux:** falhas de driver Vulkan/wgpu são um problema conhecido do Zed.
- **Grafo:** desempenho com milhares de nós não comprovado em GPUI; precisa de protótipo antes da v0.6.
- **Stdio no executável de janela (M10):** no Windows o `scriba.exe` é de janela e pode não herdar os pipes do cliente MCP; verificar no build release instalado. Plano B: `scriba-mcp.exe` de console mínimo no mesmo pacote, com o instalador, o zip e o atualizador trocando os dois.
- **Linux real:** o aplicativo, a associação de `.md` (`install.sh --set-default`) e o servidor MCP nunca foram abertos numa máquina Linux; só o CI cobre. Verificar à mão antes do release 0.2.0.

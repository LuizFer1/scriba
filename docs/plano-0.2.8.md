# Scriba 0.2.8 — Git: plano de implementação

> **Para quem executa:** use o workflow `scriba-versao`, uma tarefa por vez. Os passos usam caixas (`- [ ]`).

**Objetivo:** guardar e sincronizar o vault num repositório do usuário, com um botão, sem nunca perder texto.

**Arquitetura:** plugin novo no crate `scriba-plugin-git`, em `crates/plugins/git`. Usa o programa `git` instalado; não entra crate novo. Uma parte sem janela (`repo`) fala com o `git` e devolve tipos nossos; a outra é painel, diferença, barra de status e perguntas.

**De onde vem:** [plano de plugins](plano-plugins.md), §6 (0.2.8). Telas: `Git-painel` e `Git-estados` de https://claude.ai/artifact/UbMCgrd1egzxzHdsXSLUs2, com cópias locais em `target-referencia/canvas/telas/` (`.png` para ver, `.html` para medidas e textos exatos). Valem as regras do [plano da 0.2.4](plano-0.2.4.md), §1.

> **O que foi conferido.** Li o código do Scriba e a documentação do Git. Os comandos das decisões 2 a 6 e 12 a 14 foram testados no Git 2.53 em repositórios de teste (`target-referencia/proto-git/prova.sh`, `juncao.sh`, `estado.sh` e `rastreado.sh`); o código em Rust, não.

---

## 1. Decisões

1. **Autorização por vault.** Um repositório pode mandar o `git` executar programas (ganchos, filtros, `core.fsmonitor`). Por isso, num vault que já é repositório, o Scriba não chama o `git` até a pessoa clicar em "Usar o Git neste vault". A escolha fica nas configurações do computador, pelo caminho do vault, e nunca em `.scriba/`, que viaja com ele. Só a existência da pasta `.git` é olhada antes disso.
2. **Git 2.38 ou mais novo.** A junção inteira é montada fora do vault: `git merge-tree --write-tree` dá a árvore, um índice temporário (`GIT_INDEX_FILE`) recebe as respostas dos conflitos, `commit-tree` cria o commit com os dois pais, e só então `git merge --ff-only <commit>` avança. As notas nunca mostram marcas de conflito, uma queda no meio não deixa nada pela metade, e o que a pessoa preparou fora do vault continua preparado. Versão antiga: aviso para atualizar.
3. **Sincronizar** é: gravar as abas; `add` e `commit` só do que está no vault; `fetch`; juntar; `push`. Se o envio é recusado porque o outro lado avançou, volta ao `fetch`, até três vezes. Nunca `--force`, `rebase`, `reset` nem `checkout` por cima de nota.
4. **Conflito, por nota:** guardar as duas, ficar com a daqui ou com a de lá. "Guardar as duas" usa o nome das cópias de conflito que já existem (`conflict_name`). A resposta vale para uma nota; há "Usar em todas" quando são várias.
5. **Repositório maior que o vault:** só a pasta do vault entra no `commit` (`commit --only -- <pasta>`), mesmo com outras coisas já preparadas pela pessoa. Mudanças fora do vault que impeçam a junção viram aviso.
6. **Repositório no meio de outra operação** (junção, `rebase`, sem ramo atual, `index.lock`): o Scriba não mexe e diz o que encontrou.
7. **Sozinho,** desligado de fábrica. Ligado: a cada 5, 15, 30 ou 60 minutos, só depois de 30 s sem digitar. Um conflito não abre pergunta: aparece na barra e no painel.
8. **Senha:** o Scriba não pede nem guarda. `GIT_TERMINAL_PROMPT=0` sempre. Na sincronização pedida pela pessoa, a janela do gerenciador de credenciais do Git pode aparecer; na automática, não.
9. **Mensagem do commit:** `Scriba: Lançamento e mais 3`, em português ou inglês, conforme o app. Endereço com senha embutida nunca é mostrado nem registrado.
10. **Agentes** (`scriba mcp`) não acionam o Git.
11. **Chegada:** desligado para todos, inclusive em instalação nova, porque usa a rede com o conteúdo das notas.
12. **O que é deste computador não entra.** O Scriba grava `.scriba/session.json` a cada troca de aba e as posições do grafo em `.scriba/graph/`: guardados, dariam mudança e conflito em toda sincronização. Os **caminhos de estado** são `**/.scriba/session.json`, `**/.scriba/graph/**`, `**/.scriba/time/running`, `**/.scriba/**/*.tmp`, `**/.scriba/**/*.bak` e `**/.scriba-*.tmp`. Todo `status`, `diff` e `commit` leva a pasta do vault (`:(top,literal)<pasta>`) e um `:(top,exclude,glob)<caminho>` para cada um; vale também para arquivo que alguém já tinha rastreado, o que uma lista de ignorados não faz. O `add` recebe a lista exata do que o `status` acusou (`--pathspec-from-file`, com `GIT_LITERAL_PATHSPECS=1`): com `:(exclude)` e o vault numa subpasta de 16 letras ou mais, o Git 2.53 deixa todas as notas de fora e responde sucesso (`target-referencia/proto-git/lista.py`). Na junção, os caminhos de estado da árvore nova são exatamente os do `HEAD`: senão o avanço seria recusado ou trocaria a sessão aberta. O `.gitignore` e o `info/exclude` não são tocados. O resto de `.scriba/` (configuração, favoritos, tipos, registro de tempo) vai junto.
13. **Conflito de configuração não vira pergunta.** É configuração o que está em `.scriba/` ou `.obsidian*/` e o arquivo com nome começado por ponto que não é `.md`. Só o caminho decide: qualquer outro arquivo oculto (uma nota na `.trash`, por exemplo) pergunta como uma nota visível. A junção usa `-c core.attributesFile=<arquivo nosso, fora do vault>`, com `merge=binary` em todo arquivo oculto do vault e `merge=union` em `**/.scriba/time/*.md`: o registro de tempo dos dois computadores se soma, e um arquivo oculto nunca sai meio de cada (nem a nota que um lado mandou para a `.trash` e o outro mudou: isso pergunta). Em conflito, ela fica com a versão daqui, e a de lá continua no histórico. Limite conhecido: se o outro lado renomeia uma configuração para um nome que aqui já é outro arquivo, a edição daqui no antigo fica só no histórico. Dois nomes no vault que só diferem em maiúsculas param a junção em qualquer sistema, também no Linux: o vault vai para discos que não os distinguem.
14. **Fim de linha.** O Git para Windows vem com `core.autocrlf=true`, que troca o fim de linha das notas recebidas. O repositório criado pelo Scriba recebe `core.autocrlf=false`; num que já existia, vale o que está lá. Com `autocrlf`, o `status` pode acusar mudança numa nota igual, e isso basta para o avanço ser recusado; o `add` limpa. Por isso o `add` roda sempre, e depois dele, sem diferença no índice (`diff --cached --quiet` nos caminhos da decisão 12), não há commit nem erro.

15. **O que quem envia para o repositório pode mandar.** Autorizar o vault confia no `.git` dele, não em todo arquivo que chega. A revisão de segurança achou dois jeitos de um arquivo recebido mandar no computador, e os dois são barrados. (a) Uma pasta com `HEAD`, `objects/` e `refs/` é um repositório para o Git, e o `config` que veio junto passaria a valer num vault que é subpasta: todo comando leva `-c safe.bareRepository=explicit`, e o painel mostra que não deu para ler o repositório. (b) Um link simbólico em `.scriba/` levaria o que o Scriba lê e grava ali para fora do vault: a junção para, e `path_inside` recusa abrir por um link que saia do vault, também num vault que chegou de outro jeito.

## 2. Mapa

| # | Tarefa | Tipo |
|---|---|---|
| 1 | Falar com o `git` | código novo |
| 2 | Estado e diferença | código novo |
| 3 | Guardar, receber e enviar | código novo |
| 4 | Conflitos | código novo |
| 5 | O serviço no app | comportamento |
| 6a | Painel e barra de status | tela, do canvas |
| 6b | Diferença e desfazer | tela, do canvas |
| 6c | Perguntas e avisos | tela, do canvas |
| 7 | Página do plugin e configurações | tela, do canvas |
| 8 | Fechamento | feita à parte |

As Tarefas 1 a 4 não têm janela. Os testes criam repositórios locais numa pasta temporária, com `GIT_CONFIG_GLOBAL` e `GIT_CONFIG_SYSTEM` apontando para arquivos vazios e `GIT_CEILING_DIRECTORIES` na pasta temporária, então não dependem da máquina nem alcançam o repositório do Scriba. **Nenhum teste chama o `git` fora da pasta temporária.**

---

### Tarefa 1: falar com o `git`

**Arquivos:** criar `crates/plugins/git/{Cargo.toml,src/{lib,command,error,find}.rs,src/tests/mod.rs}`; mudar `Cargo.toml`, `Cargo.lock`.

- [x] `Git { program, root, prefix }`; `run(&self, args, Limits) -> Result<Output, GitError>`. Sem janela de console no Windows; `LC_ALL=C`; `-c core.quotepath=false -c core.fsmonitor=false -c core.longpaths=true -c protocol.ext.allow=never -c safe.bareRepository=explicit`; entrada fechada; saída lida em bytes. As variáveis `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY`, `GIT_COMMON_DIR` e `GIT_PREFIX` herdadas de quem abriu o Scriba são tiradas. Todo comando tem a pasta de trabalho dita na chamada. As leituras (`status`, `diff`) levam `GIT_OPTIONAL_LOCKS=0`, para não disputar o `index.lock` com o Git da pessoa. Prazo de 30 s, ou de 10 min com rede (a pessoa pode ter de entrar na conta), no `add` e no `commit`, que pode rodar ganchos e assinatura. Ao vencer, o processo e os filhos são encerrados, sem crate novo (`taskkill /T` no Windows, grupo de processos nos outros). *Visto na 0.2.10:* com a máquina muito carregada, os dois testes que encerram um comando com os filhos falharam uma vez: o filho ainda escreveu por alguns segundos depois do fim. Com a máquina livre, passaram. A causa provável é o `taskkill` demorar ou falhar; não foi confirmada.
- [x] `GitError { NotInstalled, TooOld(String), Offline, Denied, Identity, Busy(Operation), Rejected, Blocked(Vec<String>), Timeout, Other { code, message } }`, decidido pelo código de saída e pela mensagem. A mensagem guardada passa por uma limpeza que troca `usuário:senha@` por `…@`.
- [x] `has_repository(root)`: procura `.git` (pasta ou arquivo) no vault e nas pastas acima, sem executar nada. `find(root)`: programa, versão, raiz do repositório e a pasta do vault dentro dela.
- [x] Testes: versão antiga simulada; vault na raiz, em subpasta e com espaço e acento no caminho; um `git` (ou `git.exe`) dentro do vault não é executado; `GIT_DIR` no ambiente não desvia o comando; `Busy` com `MERGE_HEAD`, `rebase-merge`, sem ramo e `index.lock`; endereço com senha não aparece no erro; prazo vencido encerra o processo.

**Rodar:** `cargo test -p scriba-plugin-git`. **Commit:** `Talk to the installed git`

### Tarefa 2: estado e diferença

**Arquivos:** criar `src/{status,diff}.rs` e testes.

- [x] `status()`: `status --porcelain=v2 -z --branch --untracked-files=all` nos caminhos da decisão 12. Devolve ramo, endereço, à frente e atrás, e as mudanças: `Changed { path: VaultPath, kind: Edited | New | Deleted | Renamed { from } }`. Pastas com ponto, como `.scriba`, contam no total e aparecem juntas numa linha "Configurações do vault".
- [x] `diff(path)`: `diff --no-color --no-ext-diff --no-textconv -U3 HEAD -- <arquivo>`, lido em blocos de linhas com os números dos dois lados e quantas linhas iguais foram puladas. Nota nova: tudo acrescentado. Arquivo que não é texto: `Binary { before, after }`, em bytes.
- [x] Testes: cada tipo de mudança; nome com acento, espaço, aspas e quebra de linha no meio; repositório sem nenhum commit; fim de linha CRLF; `core.autocrlf=true` com nota LF; caminhos de estado fora da lista, rastreados ou não, com o vault na raiz e em subpasta; pasta do vault com `[`, `*` e espaço no nome; arquivo sem quebra no final; 10 mil notas em menos de 1 s.

**Commit:** `Read what changed in the vault`

### Tarefa 3: guardar, receber e enviar

**Arquivos:** criar `src/{sync,create}.rs` e testes.

- [x] `create(root)`: `init -b main`, `core.autocrlf=false` neste repositório e o primeiro commit, sem os caminhos de estado. Vault dentro de um repositório maior não ganha outro: é o caso de autorizar.
- [x] `set_remote(url)`: aceita `https://`, `ssh://`, `git@…:…` e caminho local. Recusa `ext::` e o que começa com `-`.
- [x] `identity()` e `set_identity(nome, e-mail)`, só neste repositório.
- [x] `sync(mode, progress) -> Result<Synced, Stop>`: os passos da decisão 3. `Synced { saved, received, sent }`. `Stop::Conflicts(Vec<Conflict>)`, `Stop::OtherHistory` (o endereço já tem outro histórico; a pessoa aceitou juntar: `merge-tree --allow-unrelated-histories`) e `Stop::Error(GitError)`. Sem endereço, termina depois do commit.
- [x] `fetch` com `--no-recurse-submodules`. No modo automático: `GCM_INTERACTIVE=never`, `GIT_ASKPASS` e `SSH_ASKPASS` vazios.
- [x] A junção segue as decisões 2 e 13, com ou sem conflito. Só do outro lado houve mudança, e em nenhum caminho de estado: `merge --ff-only` direto. Se o avanço for recusado porque um arquivo mudou no meio ("would be overwritten by merge"), numa nota do vault volta ao passo do commit, dentro das mesmas três tentativas do envio, e depois para com `Blocked`; fora do vault, `Blocked` com os arquivos.
- [x] Testes, com um repositório vazio local fazendo o papel do servidor: primeira vez; nada mudou; só enviar; só receber; os dois, em notas diferentes e em linhas diferentes da mesma nota; servidor avança no meio do envio (duas vezes, e quatro vezes); sem servidor; preparado fora do vault continua preparado e fora do commit; outro histórico, recusado e aceito; só `session.json` mudou: nada a guardar; `session.json` já rastreada e mudada dos dois lados: junta sem trocar a daqui, e o outro lado que a acrescenta não a escreve aqui; arquivo que muda a cada tentativa para na terceira; registro de tempo acrescentado dos dois lados fica com as duas linhas; `config.json` mudado dos dois lados fica com o daqui, válido; gancho `pre-commit` que falha vira erro com a mensagem dele.

**Commit:** `Save, receive and send`

### Tarefa 4: conflitos

**Arquivos:** criar `src/conflict.rs` e testes.

- [x] `Conflict { path, ours: Side, theirs: Side }`, `Side = Text | Binary | Deleted`, lido da saída de `merge-tree --write-tree -z --messages` (saída 1 é conflito; as entradas `modo objeto estágio` são o ancestral, a daqui e a de lá), sem tocar no vault.
- [x] `resolve(conflicts, choices)`: `read-tree` da árvore calculada num índice temporário, `update-index --cacheinfo` com o objeto de cada escolha (o modo vem do estágio), `write-tree`, `commit-tree -p HEAD -p <lá>` e `merge --ff-only`. Qualquer falha antes do último passo não mudou nada; o índice temporário sai sempre. Uma nota renomeada dos dois lados com nomes diferentes fica com os dois nomes, sem pergunta. **Cuidado:** nesse caso, e quando um lado renomeia a pasta e o outro o arquivo, o objeto do estágio 2 ou 3 já é uma mistura com marcas `<<<<<<<`, e não o texto daquele lado. O conteúdo de cada escolha vem do commit do lado (`HEAD` ou o de lá), pelo caminho que a nota tem nele; `keep_ours`, em `merge.rs`, já faz isso para arquivo oculto. Conflito de outra forma (pasta contra arquivo, submódulo) para com `Other` e a mensagem do Git, sem mudar nada. Antes de começar confere que os dois lados ainda são os mesmos da pergunta; se mudaram, devolve os conflitos novos.
- [x] Testes: as três escolhas; "guardar as duas" com o nome já usado; apagada de um lado e mudada no outro; imagem mudada nos dois lados; renomeada dos dois lados, com a mesma linha mudada; pasta renomeada lá e nota renomeada aqui, com a mesma linha mudada; pasta contra arquivo; falha em cada passo deixa o vault e o `HEAD` como estavam; nenhum arquivo do vault chega a ter `<<<<<<<`; **propriedade:** para textos aleatórios, com "guardar as duas", toda linha dos dois lados existe em algum arquivo depois.

**Commit:** `Resolve conflicts without losing text`

### Tarefa 5: o serviço no app

**Arquivos:** criar `src/service.rs`, `crates/scriba-app/tests/git.rs`; mudar `scriba-app/src/{main,lib}.rs`, `scriba-shell` (um pedido para gravar todas as abas e saber quando terminou, se não houver).

- [x] Um por vault: relê o estado 2 s depois da última gravação e ao voltar o foco. Uma operação por vez; pedido repetido durante uma sincronização é ignorado.
- [x] Autorização da decisão 1 em `settings.git.vaults`, uma lista de caminhos.
- [x] Comandos `git.sync`, `git.panel` e `git.diff`. Sem atalho de fábrica.
- [x] Sincronização automática da decisão 7.
- [x] As notas trocadas pela junção chegam às abas pelo caminho de hoje para mudança externa, sem pergunta quando a aba não tem edição nova.
- [x] Quando a junção mexe em `.scriba/`, o `VaultStore` relê configuração, favoritos, tipos e áreas de trabalho do disco, sem tocar na sessão aberta: hoje ele só lê ao abrir o vault, e a próxima gravação devolveria os valores velhos por cima dos recebidos. O registro de tempo aberto também relê.
- [x] Fechar o app durante o envio espera até 5 s e depois encerra o processo; o que foi guardado está no commit.
- [x] Testes: vault que é repositório sem autorização não executa o `git` (um programa de mentira que registra as chamadas); digitar durante a sincronização não perde texto; trocar de vault no meio; desligar o plugin no meio; favorito e configuração recebidos valem na hora e sobrevivem à próxima gravação; trocar de aba não deixa nada para enviar.

**Rodar:** `cargo test -p scriba-app --test git`, `T-app shell`. **Commit:** `Sync the vault from the app`

### Tarefa 6a: painel e barra de status

- [x] Vista `git` à esquerda, ícone `GitBranch`, como em `Git-painel`, com os estados da coluna 1 de `Git-estados`. Lista virtual, teclado como nos outros painéis.
- [x] Barra de status: os quatro textos da coluna 2. Vault sem autorização ou sem repositório não mostra nada na barra.
- [x] Testes de cada estado com o serviço de mentira.

**Commit:** `Git panel and status`

### Tarefa 6b: diferença e desfazer

- [x] Aba da diferença, como em `Git-painel`: rolagem virtual, copiar texto, "Abrir a nota" na linha escolhida. Atualiza quando a nota muda.
- [x] Desfazer: abre a nota e troca o texto por uma edição, então Ctrl+Z funciona. Nota nova: vai para a lixeira. Nota apagada: volta. A pergunta diz qual dos três vai acontecer.
- [x] Testes: os três casos; Ctrl+Z; nota com edição não gravada; imagem.

**Commit:** `See and undo what changed in a note`

### Tarefa 6c: perguntas e avisos

- [x] Conflito, outro histórico, quem assina, e os avisos da coluna 3, com os textos do canvas. A nota em conflito pode estar numa pasta oculta, como a `.trash`: mostrar a pasta. "Ver a resposta" mostra a mensagem do Git, já limpa, com botão de copiar.
- [x] Sincronização automática nunca abre pergunta nem repete o mesmo aviso até o estado mudar.
- [x] Testes de cada um.

**Commit:** `Git questions and warnings`

### Tarefa 7: página do plugin e configurações

- [x] `About`: grupo "Para fora do Scriba", o primeiro; ícone `GitBranch`; resumo "Guarda e sincroniza o vault num repositório seu"; "Usa o Git instalado no computador. O histórico fica na pasta do vault, e só vai para o endereço que você informar."; traz "Painel Git", "Diferença por nota", "Comando Sincronizar agora". Ao desligar: "O painel some e nada mais é enviado nem recebido. O repositório e o histórico continuam na pasta do vault."
- [x] Configurações, seção "Git", por vault: as linhas do canvas, mais nome e e-mail de quem assina. Sair do Git neste vault tira a autorização, sem apagar nada. Diferença do canvas: a ajuda de "Ao abrir o vault" diz "Recebe as mudanças de lá e envia as daqui", porque abrir o vault faz a sincronização inteira.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`. **Commit:** `Git joins the Plugins page`

## Tarefa 8: fechamento

- [x] Código, GP1 a GP5 e revisão (G7), como nas versões anteriores. Mais `/security-review` no crate `git`.
- [x] **De ponta a ponta:** dois vaults e um repositório local entre eles, no app de verdade, com notas trocadas e um conflito de cada tipo.
- [ ] **Depende de uma pessoa:** sincronizar com um servidor de verdade, com a conta dela. Se ninguém tiver testado até a tag, as notas da versão dizem isso.
- [x] **Telas:** por outro agente, contra o canvas, nos dois temas. Diferença do canvas: as contagens dizem "4 mudanças para enviar" e "1 arquivo em conflito", não "notas", porque uma imagem ou uma nota apagada também conta. Com o arquivo apagado de um lado, a pergunta oferece só "Manter o arquivo" e "Apagar o arquivo", e a que apaga nunca vem escolhida. "Usar em todas" não aparece nessa pergunta, e uma resposta dada para todas ainda pergunta antes de apagar um arquivo.
- [x] Spec, README com uma seção "Sincronizar com Git" e o que sai do computador. Versão `0.2.8`, push, CI verde, tag.

## 3. Riscos

| Risco | O que fazer |
|---|---|
| Perder texto numa junção | `merge-tree` antes de tocar em arquivo, volta total em falha, teste de propriedade |
| Vault de terceiros executar programa | Autorização por vault, guardada fora dele |
| Mensagens do Git mudam entre versões | `LC_ALL=C`, saídas feitas para programas, `Other` com a mensagem inteira |
| Arquivos de estado do Scriba em conflito a cada vez | Decisões 12 e 13: fora do que é guardado, somados ou com a versão daqui |
| Vault grande deixa o estado lento | Fora da thread da interface, com espera; medido com 10 mil notas |

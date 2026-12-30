# Scriba 1.0.0 — Plugins da comunidade

> **Estado:** aprovado pelo usuário em 2026-12-29, com a API do §3 e o motor `wasmi`. Em andamento, na branch `feature/plugins-comunidade`.
> **De onde vem:** é a etapa que o [plano de plugins](plano-plugins.md) chamava de 0.3.0. O usuário a renumerou em 2026-12-29. O que ele já decidiu continua: WASM isolado, sem webview, ligar e desligar na hora. As telas são as do canvas, linha "Plugins da comunidade".

**Objetivo:** qualquer pessoa publica um plugin, e instalar um não põe o vault em risco.

**Pronto quando:** um plugin escrito só com o modelo e o guia é publicado, instalado e atualizado, e nenhum dos plugins maliciosos trava a janela ou lê o que não devia.

## 1. O que o protótipo mostrou

Os dois motores rodaram o mesmo plugin em Rust (114 KB), com a mesma troca de mensagens e os mesmos abusos. Medido em 2026-12-29, em release, 2 jobs, com a máquina em uso.

| | `wasmi` 2.0.6 (interpreta) | `wasmtime` 52.0.1 (compila) |
|---|---|---|
| Crates novos no Scriba | 5 | 38 (44 com componentes) |
| Aumento do executável | 1,4 MB | 9,8 MB |
| Compilar nesta máquina | cerca de 2 min | 13 min |
| Carregar um plugin | 2 a 3 ms | 181 ms |
| Carregar cinco | 5 a 9 ms | 797 ms |
| Contar as palavras de 100 KB de texto | 3 a 4 ms | 0,4 ms |
| Gráfico de 50 barras em SVG | 0,5 a 0,8 ms | menos de 0,1 ms |
| Ordenar 300 mil números | 64 a 79 ms | 8 ms |
| Parar um laço sem fim, com prazo de 1 s | 1,00 s | 1,01 s |

**Os 14 abusos** foram barrados pelos dois motores: laço sem fim, memória sem fim, recursão sem fim, pânico, encher a memória em laço, resposta fora da memória, resposta gigante, pedido fora da memória, pedidos sem fim ao Scriba, pedir funções do sistema, laço ao carregar, 4 GB de memória inicial, tabela enorme e arquivo inválido.

**A escolha é o `wasmi`.** O plano original preferia o `wasmtime`, se o peso coubesse. O que ele ganha em velocidade não aparece no uso: um bloco leva poucos milissegundos nos dois. O que ele custa aparece em todo build, no tamanho do programa e na abertura. O `wasmi` também não gera código de máquina, o que deixa menos por onde escapar do isolamento.

O `wasmi` não tem relógio próprio. O protótipo roda o plugin em fatias e confere a hora entre elas, e foi assim que o laço parou em 1,00 s.

**Atualizado em 2026-12-29, ao escrever o motor:** por padrão, o `wasmi` conta com uma otimização que o compilador não garante. Numa compilação sem ela, um laço do plugin estourou a pilha e derrubou o programa inteiro. O Scriba usa o modo que não depende disso (`portable-dispatch`), cerca de 2,5 vezes mais lento: 9 ms para contar as palavras de 100 KB e 163 ms para ordenar 300 mil números. Continua folgado para um bloco.

A revisão do plano achou dois furos, reproduzidos no protótipo:

- Um arquivo com 21 memórias de 62 MB passava pelo limite de 64 MB, porque o limite vale por memória. Com uma memória só por plugin, é recusado.
- Um plugin honesto que não devolve o espaço das respostas esgota a memória na 276ª resposta grande. A API do §3 trata disso.

Código: `target-referencia/proto-motor/` (fora do git).

## 2. Decisões

| # | Decisão | Motivo |
|---|---|---|
| C1 | O motor é o **`wasmi`** 2.0.6. | §1 |
| C2 | Plugin e Scriba trocam **mensagens em JSON**, e não uma interface WIT. O crate `scriba-plugin-api` esconde isso de quem escreve em Rust. | Um campo novo não quebra plugin antigo, e o motor pode ser trocado sem mudar a API |
| C3 | O plugin compila para `wasm32-unknown-unknown`. Qualquer importação que não seja do módulo `scriba` é recusada. | Esse alvo não pede nada do sistema. Quem escreve só precisa do Rust e de um `rustup target add` |
| C4 | Cada plugin roda na sua thread, uma chamada por vez. Um pedido que precisa da janela (editar, abrir) entra numa fila: um por plugin a cada quadro. | Um plugin lento atrasa a si mesmo, e não a janela |
| C5 | Uma falha descarta a memória do plugin. A chamada seguinte começa do zero. | Não sobra estado pela metade |
| C6 | O id é `[a-z0-9-]`, de 3 a 40 letras. Por dentro ele leva o prefixo `community.`. Uma linguagem de bloco que já é do Scriba, ou comum em notas (`json`, `bash`), é recusada. Um atalho sugerido começa com Ctrl, Alt ou uma tecla de função, e só vale se estiver livre. | Um plugin da comunidade não se passa por um oficial nem toma o lugar dele |
| C7 | O endereço do catálogo e a chave pública são configuração da compilação, como na atualização. | Tudo se testa com um catálogo local e uma chave de teste, sem depender do repositório público |
| C8 | As permissões aceitas ficam fora do pacote, com o id, a versão e a origem. São comparadas a cada carga, também na instalação por pasta. | Um manifesto alterado não ganha permissão sozinho |
| C9 | Um plugin da comunidade sem escolha gravada fica desligado. | Hoje, nos oficiais, sem escolha quer dizer ligado |

## 3. A API 1.0

É a parte difícil de mudar depois de publicada: a 1.x só cresce.

### 3.1 O arquivo WASM

Exporta `memory` (uma só), `scriba_alloc(tamanho) -> endereço` e `scriba_call(endereço, tamanho) -> u64`, com o endereço da resposta na metade alta e o tamanho na baixa. A resposta vale até a chamada seguinte, e o plugin reaproveita o espaço dela.

Importa só `scriba.host_call(endereço, tamanho) -> tamanho da resposta` e `scriba.host_read(endereço)`, que copia a resposta.

### 3.2 O Scriba chama o plugin

| Mensagem | Quando | Resposta |
|---|---|---|
| `start` | A cada memória nova (ao ligar, depois de uma falha) e a cada troca de vault | nada |
| `command` | A pessoa usou o comando | nada |
| `block` | Desenhar um bloco: linguagem, corpo, largura e tema | conteúdo |
| `panel` | Desenhar um painel ou uma aba | conteúdo |
| `event` | Clique ou mudança num campo do conteúdo, no painel ou no bloco | conteúdo novo |
| `status` | Texto do indicador na barra | texto curto ou nada |
| `saved` | Uma nota foi gravada | nada |

**Toda mensagem leva o contexto:** versão da API, idioma, nome do vault, opções do plugin e de onde veio. Com `notes:read`, leva também o caminho da nota ativa, se ela não está numa pasta excluída.

**O que faz desenhar de novo:** o corpo ou o tema (bloco), o texto da nota em que o bloco está, a nota ativa (painel e indicador) e o pedido `refresh`. Mudanças seguidas são juntadas, com uma pausa de 300 ms.

### 3.3 O conteúdo

Uma lista de partes: `text`, `markdown`, `svg` (com rótulo para o leitor de tela), `list`, `table`, `button`, `input`, `checkbox`, `select` e `link`. O Scriba desenha com o tema em uso. Teto de 256 KB, 2.000 linhas e 50 colunas por conteúdo; o que passa é cortado, com um aviso. O `markdown` de um plugin não desenha blocos de plugins.

### 3.4 O plugin pede ao Scriba

| Pedido | Permissão |
|---|---|
| `notes.list`, `notes.read`, `notes.search` | `notes:read` |
| `notes.create`, `notes.edit`, `notes.trash`, `notes.daily` | `notes:write` |
| `http`: `GET` e `POST`, só HTTPS, porta 443 | `network:<endereço>` |
| `store.get`, `store.set`: até 1 MB, só dele | nenhuma |
| `open`: só uma nota, e só em resposta a um comando ou clique | nenhuma |
| `notice`, `refresh`, `log`, `now`, `random` | nenhuma |

- `notes:write` inclui ler. A tela de instalação diz "lê e altera".
- `notes.edit` manda o texto que o plugin leu e o novo. Se a nota mudou no meio, devolve `conflict` e nada é gravado.
- `notes.create` devolve o caminho criado, com as pastas na grafia do disco: é o que vale nos pedidos seguintes.
- **Desenhar não grava.** Num bloco, num painel ou no indicador, os pedidos que gravam devolvem `denied`: abrir uma nota não pode mudar outra, e um bloco que mudasse a própria nota se desenharia sem parar. Vale gravar ao iniciar, num comando, num clique e em `saved`.
- `notes.daily` devolve o caminho da nota do dia, na pasta e no formato do vault, e a cria se for pedido.
- `now` traz a data local e o fuso. Ele e o `random` existem porque o relógio e o sorteio do Rust não funcionam nesse alvo.
- `notice` aceita um aviso por chamada, com o nome do plugin no título. `open` abre uma nota por chamada.
- `refresh` também é recusado durante um desenho: pedir outro ali não acabaria nunca.
- `saved` pede `notes:read`, porque conta o nome da nota. Vale para o que o Scriba grava; o que chega de fora (Git, outro programa) não conta.
- O texto do indicador tem até 40 letras.
- Um endereço da web só abre pela parte `link`, com o clique da pessoa e o destino à vista.
- Não há temporizador na 1.0: um plugin age ao iniciar, num comando, num desenho, num clique ou quando uma nota é gravada.

### 3.5 O manifesto

```json
{
  "id": "contador-de-leitura",
  "version": "1.2.0",
  "api": "1.0",
  "name": { "pt-BR": "Contador de leitura", "en": "Reading counter" },
  "summary": { "pt-BR": "Tempo de leitura num bloco leitura", "en": "Reading time in a block" },
  "author": "fulano",
  "license": "MIT",
  "repository": "https://github.com/fulano/contador-de-leitura",
  "icon": "book-open-check",
  "permissions": ["notes:read"],
  "contributes": {
    "blocks": ["leitura"],
    "commands": [{ "id": "count", "title": { "pt-BR": "Contar", "en": "Count" }, "keys": "ctrl-alt-l" }],
    "panels": [{ "id": "words", "title": { "pt-BR": "Palavras", "en": "Words" }, "place": "right" }],
    "status": true,
    "saved": false,
    "options": [{ "id": "ppm", "type": "number", "default": 220, "title": { "pt-BR": "Palavras por minuto", "en": "Words per minute" } }]
  }
}
```

- `place` é `left`, `right` ou `tab`. Uma opção é `text`, `number`, `toggle` ou `choice`.
- `en` é obrigatório nos textos; os outros idiomas são opcionais.

### 3.6 Como a API cresce

1. O Scriba só manda as mensagens que o manifesto declarou.
2. Um campo desconhecido é ignorado dos dois lados.
3. Uma parte de conteúdo desconhecida aparece como um aviso, sem derrubar o resto.
4. Um pedido desconhecido devolve `unsupported`. Os erros são uma lista fechada: `denied`, `not_found`, `conflict`, `invalid`, `too_large`, `offline`, `limited` e `unsupported`.
5. Em Rust, o que o Scriba devolve pode ganhar campos. Uma parte de conteúdo que já existe não ganha: a novidade vem como parte nova.
6. Um plugin que pede uma API mais nova que a do Scriba não instala, e a tela diz por quê.

### 3.7 Limites

| O quê | Valor |
|---|---|
| Memória, tabela | 64 MB, uma de cada |
| Tempo do plugin por chamada | 5 s, sem contar a espera por um pedido |
| Tempo total por chamada, com os pedidos | 30 s |
| Pedidos por chamada | 1.000, dos quais 100 que gravam |
| Arquivo WASM | 10 MB |
| Resposta de uma chamada | 4 MB |
| Rede | 5 MB para receber, 1 MB para enviar |
| Registro de mensagens | as últimas 500 linhas |

## 4. Riscos que o plano original não tratava

| Risco | Como fica |
|---|---|
| **SVG que derruba o Scriba.** Um SVG feito de propósito ainda fecha o app (problema conhecido da 0.2.9). Na exportação, o SVG de um bloco entra na página como veio | Lista de elementos e de atributos permitidos: formas, caminhos, texto e grupos. Máscara, filtro, padrão, recorte, imagem, estilo e script são recusados. No máximo 4 camadas de transparência, com teto de nós e de pixels. Na tela e na exportação vai o SVG reescrito pelo Scriba, nunca o texto do plugin. O SVG do problema conhecido vira teste |
| **Pasta excluída lida por outro nome.** No Windows, `Secreta./x.md` abre `Secreta/x.md`, e a exclusão de hoje compara só o texto. Hoje isso não quebra promessa nenhuma, porque excluir só tira da busca; para os plugins, a tela promete que eles não veem | Um plugin só alcança um caminho idêntico a um da lista do índice, já sem as excluídas e as ocultas, e só `.md`. Para criar, vale a pasta real. O mesmo filtro cobre `saved`, a nota ativa e a gravação |
| **Vazar notas sem ter internet** | Nenhum pedido abre um endereço da web. O link mostra o destino e espera o clique. O app não baixa imagem da rede, e a exportação já troca imagem externa por link |
| **Vazar por uma nota gravada.** Um plugin que altera notas pode escrever nelas uma imagem externa, que outro programa baixaria ao abrir o vault | Não dá para barrar sem mexer no texto. A tela de instalação de `notes:write` diz isso, e o aviso de notas com internet vale também para ele |
| **Ctrl+Z não desfaz tudo.** A tela aprovada diz "Ctrl+Z desfaz o que ele escrever". Isso só vale para nota aberta: uma nota fechada é gravada direto | Antes de mexer numa nota fechada, o Scriba guarda a versão anterior. O aviso "alterou 3 notas" traz "Desfazer", que deixa como está a nota que mudou depois. O texto da tela muda para dizer isso |
| **Laço de gravação.** Um plugin que grava ao receber `saved` se chamaria sem parar | Uma gravação feita por plugin não gera `saved` para nenhum plugin |
| **Rede interna.** Um endereço permitido pode apontar para o roteador ou para a própria máquina | Endereço interno é recusado depois de resolver o nome, e a conexão usa o mesmo endereço conferido. Sem redirecionamento, e com lista de cabeçalhos permitidos, sem `Host`. Com um proxy configurado no computador, a rede dos plugins fica desligada, com um aviso, porque a conferência não valeria |
| **Bloqueio escondido.** Alguém na rede poderia repetir um índice velho, bem assinado | O índice tem um número que só cresce e uma validade de 30 dias, os dois assinados. Vencido, nada instala nem atualiza, e a tela avisa. O CI do catálogo assina de novo toda semana |
| **Plugin bloqueado que continua rodando** | Com algum plugin do catálogo instalado, a lista é consultada ao abrir o Scriba e a cada 6 h. O bloqueio encerra a chamada em curso, descarta a memória e impede religar aquela versão |
| **Assinatura trocada de lugar.** A mesma rotina assina as atualizações do Scriba | O texto assinado do catálogo começa diferente (`scriba-catalog-v1`), além de a chave ser outra |
| **O catálogo compila código de desconhecidos** | Compila num trabalho sem segredos, um plugin por vez. Dali só sai o `plugin.wasm`: compilar roda código do autor, que poderia trocar o manifesto pelo de outro plugin. O manifesto e o README vêm do commit revisado, e o id tem de ser o que se mandou compilar |
| **Um bloco como saída.** Um plugin com internet e sem ler notas recebe o texto dos blocos dele | A pergunta diz quais blocos e para onde. Uma versão nova com outro bloco espera a pessoa |

## 5. Onde o código mora

```
crates/
  scriba-plugin-api/     mensagens e ajudantes: usado pelo Scriba e por quem escreve plugins
  scriba-community/      motor, pacote, permissões e catálogo, sem GPUI
  plugins/community/     blocos, comandos, painéis e a aba Comunidade
```

O `scriba-shell` continua sem conhecer nenhum deles, mas muda:

- Os registros de comando e de vista e a lista de plugins eram feitos uma vez, ao abrir. Passam a aceitar funções criadas com o app aberto e a tirar tudo o que é de um dono (`scriba_shell::guests`), porque um plugin é instalado e removido sem reiniciar. Os de bloco, indicador e página de configurações ficam como estão: ali entra um item só, da `plugins/community`, que decide o que mostrar.
- Os textos de um plugin ficam numa tabela só dele: na de hoje, uma chave repetida troca o texto do Scriba.
- O resultado de um bloco (`BlockResult`, no `scriba-core`) ganha um caso para o conteúdo do §3.3, e a exportação passa a dizer de que nota é o bloco.

## 6. Tarefas

Uma por commit, com o teste escrito antes. Um cargo por vez.

Cinco plugins de prova acompanham o trabalho: **tempo de leitura** (bloco), **barras** (SVG), **palavras repetidas** (painel da nota ativa), **nota ao acaso** (comando) e **citação do dia** (rede e nota do dia). A API só é dada por fechada depois que os cinco funcionam.

- [x] **0. Protótipo do motor** (§1).
- [x] **1. Registros que mudam com o app aberto** (§5). Os plugins oficiais não mudam de comportamento.
- [x] **2. `scriba-plugin-api`:** as mensagens do §3 e os ajudantes para Rust.
- [x] **3. Motor:** carregar, chamar, os limites, os 14 abusos do §1, o das várias memórias e 10 mil chamadas seguidas sem crescer.
- [x] **4. Pacote:** o manifesto, o `.zip` e `scriba plugin check <pasta>`.
- [x] **5. Carregar de uma pasta,** ainda sem tela, com as permissões aceitas guardadas à parte (C8).
- [x] **6. Blocos,** no Live, na Leitura e na exportação, com o SVG restrito. Provas: tempo de leitura e barras.
- [x] **7. Notas:** ler, buscar, criar, alterar, nota do dia e lixeira, com o filtro de caminhos e o "Desfazer" de notas fechadas.
- [x] **8. Comandos, atalhos, indicador e `saved`.** Três falhas seguidas desligam o plugin. Prova: nota ao acaso.
- [x] **9. Painéis e abas.** Cada um também é um comando na paleta; os da direita ficam num menu ao lado das abas do Scriba, onde os títulos não caberiam. Prova: palavras repetidas.
- [x] **10. Rede,** com as recusas do §4. O proxy que conta é o das variáveis de ambiente (`HTTPS_PROXY` e parecidas). Um pedido espera no máximo 20 s, para o plugin ainda poder dizer que não deu. Prova: citação do dia.
- [x] **11. Opções:** a página gerada a partir do manifesto, uma por plugin ligado, num grupo só delas nas configurações. O valor padrão não é gravado, para acompanhar o de uma versão nova. **Aqui a API fecha,** com os cinco plugins de prova funcionando.
- [x] **12. Aba Comunidade, parte local:** liberar, instalados, instalar de uma pasta, recarregar e ver o registro. Instalar já liga o plugin, e instalar por cima mantém as opções. Desinstalar apaga as opções e o que ele guardou, nunca a pasta de quem o escreve. O plugin recarrega pelo botão e quando um arquivo da pasta muda. Se passa a pedir mais, ele para e o cartão traz "Ver o que ele pede". Fora do canvas: "Desligar plugins da comunidade", a pergunta de desinstalar e as seções "Pasta" e "Registro". Revisada por outro agente contra o canvas.
- [x] **13. Catálogo:** índice assinado, instalar, atualizar, perguntar quando a versão nova quer mais permissões, e bloquear. A versão nova que não pede mais nada se instala sozinha; a que pede espera, com a antiga funcionando. Cada versão tem o seu arquivo, e a antiga só sai do disco depois que o registro aponta para a nova. O último índice aceito fica guardado, e os bloqueios dele valem sem internet e mesmo vencido. Testado com um servidor local.
- [x] **14. Aba Comunidade, parte do catálogo:** explorar, buscar, README e as perguntas do canvas. O README só é baixado quando a pessoa escolhe o plugin, e o pacote, só depois da resposta. Uma versão bloqueada some da lista; com o catálogo vencido, a lista aparece sem o botão de instalar. Fora do canvas: a linha que diz por que o catálogo não respondeu, com “Tentar de novo”, e os plugins que pedem um Scriba mais novo. Revisada por outro agente contra o canvas.
- [ ] **15. Para quem escreve plugins:** repositório modelo, o guia, o CI do catálogo e dois dos plugins de prova publicados. Feito o que não depende do repositório: o [guia](plugins-da-comunidade.md), a ferramenta `scriba-catalog` e o conteúdo do `scriba-plugins` (workflow, modelo e notas de revisão), num repositório só local, em `D:\Projetos Pessoais\scriba-plugins`. Cada passo do workflow foi rodado à mão, com um GitHub de mentira: dois plugins publicados, a assinatura semanal e a falta de resposta. No GitHub, ainda não. O estado do catálogo é o próprio índice: cada entrada diz o commit de onde veio, e só o que mudou é compilado, um plugin por vez. Falta: criar o repositório e a chave, a tag `v1.0.0` (o modelo depende dela) e listar `tempo-de-leitura` e `palavras-repetidas`.
- [ ] **16. Fechamento:** Spec e README, desempenho com zero e com cinco plugins, revisão de segurança, e revisão visual por outro agente. Feito: Spec, README e a revisão de segurança, por outro agente, com os nove achados corrigidos. O executável passou de 97,1 para 101,6 MB; a memória com o vault de 10 mil notas aberto fica igual sem plugins e sobe cerca de 19 MB com os cinco. Falta: medir abertura e digitação com a máquina livre, e a revisão visual dos textos de permissão que mudaram.

As tarefas 1 a 14 não dependem do repositório público nem da chave.

## 7. O que depende do usuário

1. ~~Aprovar este plano, em especial a API do §3.~~ Aprovado em 2026-12-29.
2. Criar o repositório público `scriba-plugins`, autorizar a geração da chave do catálogo e guardá-la como segredo dele. Faz falta a partir da tarefa 15.
3. Dizer quem revisa os plugins enviados. Sem resposta, é ele.
4. Autorizar push, PR para a `main` e release.

## 8. Fora da 1.0.0

- Desenhar livremente na tela ou mudar o editor.
- Um plugin falar com outro.
- Ferramentas de plugin para agentes (MCP).
- Modelo pronto para outras linguagens. A API permite, mas o guia só cobre Rust.
- Avaliações e número de downloads.

# Scriba 0.2.9 — Quadro Excalidraw: plano de implementação

> **Para quem executa:** use o workflow `scriba-versao`, uma tarefa por vez. Os passos usam caixas (`- [ ]`).

**Objetivo:** desenhar num quadro dentro do Scriba, e abrir, editar e devolver os desenhos do Excalidraw e do plugin do Obsidian sem perder nada.

**Arquitetura:** plugin novo no crate `scriba-plugin-draw`, em `crates/plugins/draw`. O arquivo vira uma cena em memória. Um só desenhista transforma a cena em SVG, e o `resvg` transforma o SVG em imagem: é o mesmo caminho para a aba, para a nota, para o PNG e para o HTML exportado. Os gestos são uma máquina de estados sem janela, testada sozinha.

**De onde vem:** [plano de plugins](plano-plugins.md), §6 (0.2.9). Telas: artboards `Quadro` e `Quadro-estados` de https://claude.ai/artifact/UbMCgrd1egzxzHdsXSLUs2, com cópias locais em `target-referencia/canvas/telas/` (`.png` para ver, `.html` para medidas e textos exatos). Valem as regras do [plano da 0.2.4](plano-0.2.4.md), §1.

> **O que foi conferido.** Li os tipos, as constantes, a geração de formas e o encaixe de setas do Excalidraw (ramo `master`, 2026-12-26, MIT), o formato que o plugin do Obsidian grava, os crates abaixo e o `SvgRenderer` do GPUI. O protótipo da Tarefa 1 está feito, em `target-referencia/proto-quadro`: o traço, a cena de 500 elementos e a janela com os gestos. O resto do código não foi compilado.

---

## 1. Decisões

1. **Dois formatos.** `.excalidraw` é o JSON do excalidraw.com. `.excalidraw.md` é uma nota com a cena dentro, como o plugin do Obsidian grava. Vale o final do nome; uma nota comum com `excalidraw-plugin` nas propriedades continua a ser nota.
2. **Desenho novo é `.excalidraw.md`,** com a cena sem compactar. Por ser nota, o texto do desenho aparece na busca, os links contam nos backlinks e o Git mostra a diferença. "Exportar" gera um `.excalidraw` para abrir no site.
3. **Um `.excalidraw` puro não entra nos backlinks,** porque o índice só lê notas. O clique no link funciona nos dois. É uma diferença em relação ao plano geral.
4. **O que o Scriba não conhece fica no arquivo.** Cada elemento guarda o JSON que veio. Ao gravar, só os elementos mudados são reescritos, e neles só os campos mudados. Um tipo desconhecido aparece como uma caixa tracejada com o nome do tipo; dá para mover e apagar.
5. **Abrir não altera.** Sem gesto, nenhum byte muda, nem `version`, nem `updated`.
6. **Um desenhista só.** `scene → SVG → resvg`. O `resvg` 0.49 já está no `Cargo.lock` por causa do GPUI. O `SvgRenderer` do GPUI não serve aqui, porque só enxerga as fontes do sistema e duas fontes fixas.
7. **Traço à mão, igual ao do Excalidraw.** As formas usam um porte nosso do `rough.js` 4.6.4 (MIT), num arquivo só (`rough.rs`, 500 linhas), com o mesmo gerador de números e a mesma ordem de sorteios. A mesma semente dá a mesma linha: 864 formas comparadas com a biblioteca original, nenhuma diferente. O `roughr` do plano anterior saiu: usa outro gerador, então o desenho mudaria ao passar de um programa para o outro, e ainda traz `rand`, `palette`, `euclid` e `derive_builder`. O traço livre usa `perfect_freehand` 0.1.1 (MIT, sem dependências).
8. **Fontes.** Excalifont e Virgil vão no executável (OFL-1.1, com o aviso de licença), 354 KB as duas. São os `.woff2` oficiais descomprimidos para `.ttf`, sem outra mudança, o que a licença permite. As duas têm todos os acentos do português e não têm setas (→): esses sinais caem na fonte do sistema. As outras seis famílias caem na fonte do sistema mais parecida, e o número da família no arquivo não muda.
9. **Tema escuro** muda só o que se vê, como no Excalidraw. O arquivo guarda as cores originais.
10. **O texto do arquivo segue a cena.** 300 ms depois do último gesto, e sempre antes de salvar, trocar para o texto, fechar ou desligar o plugin, a cena é escrita no documento aberto. O salvamento, o aviso de conflito e o Git são os que já existem.
11. **Desfazer** no quadro é do quadro: uma lista de mudanças da cena. No modo de texto, é o do editor.
12. **Ficam de fora:** colaboração, biblioteca de formas, IA, molduras novas, notas adesivas novas e a rota automática de setas em cotovelo. O que já existir no arquivo aparece e é mantido.

## 2. Mapa

| # | Tarefa | Tipo |
|---|---|---|
| 1 | Protótipo | medida, sem código no app |
| 2 | Ler e gravar o arquivo | código novo |
| 3 | Cena para SVG e imagem | código novo |
| 4 | Tipo de arquivo com nome composto | comportamento |
| 5 | Ver o desenho na aba, na nota e na exportação | tela, do canvas |
| 6 | Selecionar, mover, redimensionar e girar | código novo |
| 7 | Ferramentas de desenho | tela, do canvas |
| 8 | Texto no quadro e dentro das formas | tela, do canvas |
| 9 | Estilo, camadas e grupos | tela, do canvas |
| 10 | Desfazer, copiar, colar e imagens | comportamento |
| 11 | Setas presas às formas | código novo |
| 12 | Link de um elemento para uma nota | comportamento |
| 13 | Exportar PNG, SVG e `.excalidraw` | comportamento |
| 14 | Desenho novo, página do plugin e primeira abertura | textos |
| 15 | Fechamento | feita à parte |

**Corte possível.** Se o protótipo mostrar que desenhar não cabe, as Tarefas 2 a 5 saem sozinhas como 0.2.9: abrir e ver.

---

### Tarefa 1: protótipo

Fora do repositório, com o mesmo `gpui-kit` do Scriba, na sessão principal.

- [x] Uma cena gerada com 500 elementos: 200 formas com preenchimento hachurado, 150 setas, 100 textos, 50 traços livres de 200 pontos.
- [x] Comparar dois modos de pintar:
  - **A:** uma imagem por elemento, refeita quando ele muda ou quando o zoom para;
  - **B:** três imagens da janela inteira: o que está atrás do que se move, o que se move e o que está na frente.
- [x] Medir quadros por segundo ao arrastar um elemento, arrastar 50, deslocar e dar zoom; memória de vídeo; tempo da primeira pintura.
- [x] Conferir o texto em Excalifont com acentos, e o mesmo desenho lado a lado com o SVG exportado pelo excalidraw.com.
- [x] Contar pacotes novos, tamanho do executável e licenças.
- [x] Abrir um `.excalidraw` de 5 MB, com imagens, no `NoteView` escondido: tempo e memória.

**Resultado (2026-12-26). Passa, no modo A.** Um elemento, uma imagem. Janela de 1850 × 1000, os 500 elementos:

| Medida | Zoom que mostra tudo | 100% |
|---|---|---|
| Parado, deslocar, arrastar 1, arrastar 50, zoom | 60 quadros por segundo; nenhum acima de 20 ms | igual |
| Processador por quadro | 1,1 a 2,9 ms | 0,9 a 1,9 ms |
| Primeira pintura, com a cena lida do zero | 134 ms | 196 ms |
| Imagens nítidas depois de mudar o zoom | 53 ms | 133 ms |
| Memória das imagens, todas | 24 MB | 122 MB |

- Desenhar os 500 em SVG: 21 ms. Ler o SVG: 59 ms. Virar imagem a 100%, em quatro threads: 42 ms.
- **A memória cresce com o quadrado do zoom:** 490 MB a 200%, se tudo virar imagem. Por isso só o que está à vista, com uma margem de meia janela, tem imagem. O que sai da vista solta a dela depois de 128 MB guardados, como no Mermaid. Um elemento maior que a janela vira imagem só na parte à vista.
- Durante o zoom, a imagem antiga é esticada. As novas entram todas de uma vez, 100 ms depois do último passo.
- O modo B não foi feito: o A não chega perto do limite.
- A janela sem foco é limitada a 30 quadros pelo GPUI. Quem medir de novo passa `inactive_frame_interval: None`.
- Dependências novas: `perfect_freehand`. O `resvg` 0.49 já vem com o GPUI; para imagens dentro do desenho entra o recurso `raster-images` dele.
- Falta, para a Tarefa 15: um `.excalidraw` de 5 MB com imagens no app de verdade.

### Tarefa 2: ler e gravar o arquivo

**Arquivos**
- Criar: `crates/plugins/draw/{Cargo.toml,src/lib.rs}`, `src/scene/{mod,element,json,container,tests}.rs`, `tests/files/`
- Mudar: `Cargo.toml`, `Cargo.lock`, `crates/scriba-core/src/boundaries_tests.rs`

- [ ] **Passo 1: a cena.** `Scene { elements: Vec<Element>, files, app_state, rest }`. `Element { raw: Map<String, Value>, kind: Kind, … }` com os campos comuns já lidos: `id`, `x`, `y`, `width`, `height`, `angle`, cores, `fillStyle`, `strokeWidth`, `strokeStyle`, `roughness`, `roundness`, `opacity`, `seed`, `groupIds`, `boundElements`, `link`, `locked`, `isDeleted`. `Kind`: `Rectangle`, `Diamond`, `Ellipse`, `Line`, `Arrow`, `Freedraw`, `Text`, `Image`, `Frame` e `Unknown`. Um campo ausente recebe o padrão do Excalidraw só na leitura; não é escrito.
- [ ] **Passo 2: o JSON** mantém a ordem dos campos e o recuo do original (`preserve_order` do `serde_json`). `Scene::write(&self, original: &str) -> String` troca só o trecho dos elementos mudados. Um elemento mudado sobe `version`, troca `versionNonce` e `updated`.
- [ ] **Passo 3: a nota.** `container.rs` acha a seção `## Drawing` e a cerca `json` ou `compressed-json` (`lz-str` 0.2, `compress_to_base64`, em blocos de 256 caracteres separados por linha vazia). Grava na mesma forma em que leu. Mantém tudo o que está fora das seções do Excalidraw.
- [ ] **Passo 4: textos e links da nota.** `## Text Elements` (`texto ^id`) e `## Element Links` (`id: [[Nota]]`) acompanham a cena, porque o plugin do Obsidian dá prioridade a eles. `## Embedded Files` (`id: [[imagem.png]]`) diz de onde vêm as imagens.
- [ ] **Passo 5: limites.** Arquivo de até 50 MB, 20 mil elementos, 100 mil pontos por traço. Acima disso, ou com JSON inválido, `Error` com a linha; o arquivo não é tocado.
- [ ] **Passo 6: testes** com arquivos reais dos dois formatos, compactado e não:
  - ler e gravar sem mexer devolve os mesmos bytes;
  - mover um elemento muda só o trecho dele;
  - um tipo e um campo inventados sobrevivem a uma edição;
  - número grande, `null`, emoji, `^id` repetido e seção faltando;
  - entradas ao acaso não derrubam o programa.

**Rodar:** `cargo test -p scriba-plugin-draw`, `T-core`. **Commit:** `Drawing files are read and written`

### Tarefa 3: cena para SVG e imagem

**Arquivos**
- Criar: `src/paint/{mod,shapes,lines,freehand,text,fonts,raster,tests}.rs`, `assets/fonts/` com as licenças

- [ ] **Passo 1:** `svg(scene, elements, theme) -> String`. Formas pelo `rough.rs` do protótipo, com o gabarito de 864 casos reduzido a uma amostra de cada forma em `tests/files/`. Opções do Excalidraw (`shape.ts`, copiado em `target-referencia/proto-quadro/fonte/`): `fillWeight` = metade da espessura, `hachureGap` = 4 vezes, tracejado `[8, 8 + e]`, pontilhado `[1,5, 6 + e]`, `roughness` reduzida em formas pequenas. Cantos arredondados (25% do lado menor, com teto de 32 px no tipo 3), giro, opacidade e recorte de moldura. `ellipse.arc` (fatia de pizza) também.
- [ ] **Passo 2:** linhas e setas, com as pontas `arrow`, `bar`, `circle`, `triangle`, `diamond` e as versões vazadas; as de cardinalidade também.
- [ ] **Passo 3:** traço livre pelo `perfect_freehand`, com a pressão gravada ou simulada: tamanho 4,25 vezes a espessura, `thinning` 0,6, `smoothing` 0,5, `streamline` 0,5 e saída em seno. `strokeOptions.variability: "constant"` desenha com largura fixa, 1,4 vez a espessura.
- [ ] **Passo 4:** texto por linha, com `lineHeight`, alinhamento e quebra já presentes no arquivo. As fontes entram num `fontdb` próprio, carregado fora da thread da interface.
- [ ] **Passo 5:** imagens: `files` (`data:`) ou o caminho do vault, com `crop` e `scale`. SVG embutido passa pelo `usvg`, que não executa script. Nada vem da rede.
- [ ] **Passo 6:** `raster(svg, zoom, recorte) -> Pixels`, com o recorte da parte à vista e teto de 4096 px por lado, e `outline_svg(scene) -> String`, com o texto virado em contorno, para exportar.
- [ ] **Passo 7: testes** por forma, estilo e tema, comparando imagens pequenas guardadas em `tests/files/`, com tolerância; mesma semente, mesmo traço; um SVG malicioso dentro de uma imagem não sai no resultado.

**Rodar:** `cargo test -p scriba-plugin-draw`. **Commit:** `Drawings render to SVG and pixels`

### Tarefa 4: tipo de arquivo com nome composto

**Arquivos**
- Mudar: `crates/scriba-shell/src/workspace/{file_kinds,tabs,file_tree,disabled_file,saving}.rs`, `crates/scriba-app/tests/shell/`

- [ ] **Passo 1:** `FileKind::extension` vira `suffix` ("base", "excalidraw", "excalidraw.md"); entre dois que servem, vale o mais longo. A árvore, a aba e as sugestões de link mostram o nome sem o sufixo.
- [ ] **Passo 2:** um arquivo que é nota e tem tipo continua nota para o índice, a busca e os links.
- [ ] **Passo 3:** `FileView` ganha `flush(&self, cx: &mut App)`, vazio por padrão, chamado antes de salvar, trocar para o texto, fechar a aba, desligar o plugin e sair.
- [ ] **Passo 4: testes** com um tipo de mentira: `a.xyz.md` abre na vista própria e aparece na busca; desligado, mostra o aviso da 0.2.3; `flush` é chamado nos cinco casos; `.base` continua igual.

**Rodar:** `T-shell`, `T-app shell`. **Commit:** `File kinds can end in .md`

### Tarefa 5: ver o desenho na aba, na nota e na exportação

**Arquivos**
- Criar: `src/board/{mod,view,camera}.rs`, `src/{blocks,embed}.rs`, `locales/`
- Mudar: `crates/scriba-app/src/views/mod.rs`, `crates/scriba-features/src/export/`

- [ ] **Passo 1: a aba.** O quadro ocupa a área da nota, com pontos de grade só se o arquivo pedir. Pintura no modo A da Tarefa 1, fora da thread da interface, com as regras de memória de lá; enquanto a imagem nova não chega, a antiga é esticada.
- [ ] **Passo 2: a câmera.** Roda desloca; Ctrl+roda dá zoom no ponteiro (10% a 3000%); Espaço ou botão do meio arrasta; Ctrl+0 volta a 100%; Shift+1 mostra tudo. Na barra de baixo: menos, valor e mais, e "Ver tudo". Abrir mostra o desenho inteiro.
- [ ] **Passo 3: na nota.** `![[desenho.excalidraw]]` usa o embutido por extensão da 0.2.7 e mostra o desenho com largura de até 100% e fundo do tema; `|300` define a largura. Duplo clique abre a aba.
- [ ] **Passo 4: na exportação.** Sai como `BlockResult::Drawing` (0.2.6), com `outline_svg` no tema claro.
- [ ] **Passo 5: erro.** O arquivo que não pode ser lido mostra o motivo, a linha e "Ver como texto".
- [ ] **Passo 6: testes:** abrir e fechar não muda o arquivo; zoom no ponteiro mantém o ponto; o embutido se refaz quando o arquivo muda; `plugin_leaves_and_comes_back`; com o plugin desligado, a nota mostra o texto do embutido.

**Rodar:** `cargo test -p scriba-plugin-draw`, `T-app views`, `T-app export`. **Commit:** `Drawings open in a tab and show in notes`

### Tarefa 6: selecionar, mover, redimensionar e girar

**Arquivos**
- Criar: `src/edit/{mod,hit,select,transform,tests}.rs`; mudar `src/board/view.rs`

- [ ] **Passo 1: a máquina de gestos,** sem GPUI: `Board::pointer(Event, Modifiers) -> Changes`. Estados: parado, laço, movendo, redimensionando, girando, desenhando e editando texto. Esc cancela e devolve a cena de antes.
- [ ] **Passo 2: acertar.** Uma forma sem preenchimento é pega pela borda, com 10 px de folga na tela; preenchida, por dentro também. Um elemento preso (`locked`) não é pego. Um grupo é pego inteiro; duplo clique entra nele.
- [ ] **Passo 3: transformar.** Oito alças e a de giro. Shift mantém a proporção e gira de 15 em 15 graus; Alt redimensiona pelo centro. Vários de uma vez, com os textos e pontos junto. Setas do teclado movem 1 px, e 5 px com Shift.
- [ ] **Passo 4: testes** de cada gesto com eventos simulados, com o quadro girado e com zoom; mover e voltar devolve os mesmos números; elemento desconhecido se move e mantém os campos.

**Rodar:** `cargo test -p scriba-plugin-draw`. **Commit:** `Drawings can be selected and moved`

### Tarefa 7: ferramentas de desenho

**Arquivos**
- Criar: `src/edit/{create,eraser}.rs`, `src/board/toolbar.rs`

- [ ] **Passo 1:** a barra do canvas (`Quadro`): Seleção (V ou 1), Mão (H), Retângulo (R ou 2), Losango (D ou 3), Elipse (O ou 4), Seta (A ou 5), Linha (L ou 6), Traço livre (P ou 7), Texto (T ou 8), Imagem (9), Borracha (E ou 0) e o cadeado, que mantém a ferramenta (Q). As letras valem só com o foco no quadro, então não entram na lista de atalhos.
- [ ] **Passo 1b:** o seletor "Quadro | Texto" do canvas, na barra da aba, sobre `Workspace::toggle_file_source`. Ficou da Tarefa 5: depois de "Ver como texto", ou num desenho que abre bem, hoje a troca só existe pelo comando `base.toggle_source`, do plugin Bases.
- [ ] **Passo 2:** arrastar cria a forma; Shift faz quadrado, círculo e linha em passos de 15 graus. Linha e seta também por cliques, ponto a ponto, com Enter ou duplo clique para terminar. Depois de criar, volta à Seleção com o elemento escolhido.
- [ ] **Passo 3:** o traço livre guarda a pressão da caneta, se houver, e simplifica os pontos ao soltar.
- [ ] **Passo 4:** a borracha apaga o que toca; Alt desmarca. O que vai ser apagado fica com 20% de opacidade até soltar.
- [ ] **Passo 5: testes:** cada ferramenta grava um elemento que o Excalidraw aceita, com todos os campos obrigatórios (conferidos por uma lista tirada de `types.ts`); um clique sem arrastar não cria forma de tamanho zero.

**Rodar:** `cargo test -p scriba-plugin-draw`, `T-app views`. **Commit:** `Shapes, lines and freehand can be drawn`

### Tarefa 8: texto no quadro e dentro das formas

**Arquivos**
- Criar: `src/edit/text.rs`, `src/board/text_edit.rs`

- [ ] **Passo 1:** clicar com a ferramenta Texto, ou duplo clique no vazio, abre um campo no lugar, com a fonte, o tamanho e a cor do elemento e o zoom em uso. Esc ou clicar fora grava; vazio apaga.
- [ ] **Passo 2:** duplo clique ou Enter numa forma escreve dentro dela: `containerId` no texto, `boundElements` na forma, quebra pela largura, centro nos dois eixos, 5 px de margem. A forma cresce em altura se o texto não couber.
- [ ] **Passo 3:** em setas, o texto fica no meio, e a linha é interrompida atrás dele.
- [ ] **Passo 4:** grava `text` (com a quebra), `originalText`, `rawText` se já existir, e a lista `## Text Elements`.
- [ ] **Passo 5: testes:** quebra, crescimento, redimensionar a forma refaz a quebra, apagar a forma apaga o texto, acento por tecla morta e colar várias linhas.

**Rodar:** `cargo test -p scriba-plugin-draw`, `T-app views`. **Commit:** `Drawings hold text`

### Tarefa 9: estilo, camadas e grupos

**Arquivos**
- Criar: `src/board/style_panel.rs`, `src/edit/{style,order}.rs`

- [ ] **Passo 1:** o painel do canvas, à esquerda, só com algo escolhido ou uma ferramenta de desenho ativa: cor do traço e do fundo (as cinco do Excalidraw e um campo hexadecimal), preenchimento (hachura, cruzado, sólido), espessura (1, 2, 4), estilo (sólido, tracejado, pontilhado), traçado (0, 1, 2), cantos, pontas da seta, fonte, tamanho (16, 20, 28, 36), alinhamento e opacidade. Mostra só o que serve para o que está escolhido; valores diferentes ficam sem marca.
- [ ] **Passo 2:** o último estilo vale para o próximo elemento, enquanto a aba estiver aberta.
- [ ] **Passo 3:** camadas (Ctrl+[ e Ctrl+], com Shift para o fundo e a frente), agrupar (Ctrl+G) e desagrupar (Ctrl+Shift+G), duplicar (Ctrl+D ou Alt+arrastar), prender (Ctrl+Shift+L) e alinhar. `index` recebe uma chave entre as vizinhas, no formato do Excalidraw.
- [ ] **Passo 4: testes:** mudar a cor de vários é uma mudança só no desfazer; a ordem no arquivo bate com a da tela; duplicar um grupo troca todos os ids e mantém as ligações de dentro.

**Rodar:** `cargo test -p scriba-plugin-draw`, `T-app views`. **Commit:** `Drawings have style, order and groups`

### Tarefa 10: desfazer, copiar, colar e imagens

**Arquivos**
- Criar: `src/edit/{history,clipboard}.rs`

- [ ] **Passo 1:** `History` guarda o antes e o depois de cada elemento mudado. Um gesto é um passo. Desfazer sobe `version`, como no Excalidraw. Se o arquivo mudar por fora, a cena é relida e a lista é esvaziada.
- [ ] **Passo 2:** copiar grava no formato `excalidraw/clipboard`, que o site também lê; colar aceita esse formato, texto (vira elemento de texto) e imagem. Colar cai no ponteiro.
- [ ] **Passo 3:** uma imagem colada, solta ou escolhida vai para a pasta de anexos e fica em `## Embedded Files`; num `.excalidraw`, entra em `files` como `data:`, com aviso acima de 2 MB.
- [ ] **Passo 4: testes:** 100 passos para trás e para a frente devolvem os mesmos bytes, fora `version`, `versionNonce` e `updated`; colar no Scriba o que foi copiado do site, com um arquivo de exemplo; mudança por fora com o quadro aberto.

Limite aceito: apagar um texto que não é o último de `## Text Elements` e desfazer devolve o item no fim da lista. Nada se perde; muda só a ordem no arquivo.

**Rodar:** `cargo test -p scriba-plugin-draw`, `T-app views`. **Commit:** `Drawings undo, copy and paste`

### Tarefa 11: setas presas às formas

**Arquivos**
- Criar: `src/edit/{binding,outline}.rs`

- [ ] **Passo 1:** soltar a ponta de uma seta a até 10 px de uma forma prende: `startBinding` ou `endBinding` com `elementId`, `fixedPoint` e `mode: "orbit"`, e a seta em `boundElements` da forma. A forma ganha um contorno enquanto a ponta está perto. Ctrl impede. Bindings antigos (`focus` e `gap`) são lidos e só reescritos se a ponta mudar.
- [ ] **Passo 2:** mover, girar ou redimensionar a forma leva a ponta até o contorno, com 5 px de distância, para retângulo, losango, elipse, texto e imagem.
- [ ] **Passo 3:** apagar a forma solta a seta; duplicar os dois refaz a ligação entre as cópias.
- [ ] **Passo 4:** uma seta em cotovelo mantém os trechos retos: a ponta anda, e o ponto vizinho anda no eixo dela.
- [ ] **Passo 5: testes:** cada forma, girada e não; seta presa nos dois lados; ligação para um id que não existe é ignorada e mantida no arquivo.

**Rodar:** `cargo test -p scriba-plugin-draw`. **Commit:** `Arrows follow the shapes they touch`

### Tarefa 12: link de um elemento para uma nota

- [ ] **Passo 1:** Ctrl+K no elemento escolhido abre a sugestão de notas que já existe. O link é `[[Nota]]`, gravado em `link` e em `## Element Links`. Aceita também `https://`.
- [ ] **Passo 2:** o elemento com link mostra um ícone no canto superior direito. Clicar nele abre a nota; um endereço abre no navegador, só `http`, `https` e `mailto`.
- [ ] **Passo 3:** renomear a nota atualiza o link num `.excalidraw.md`, pelo caminho que já existe para notas; se o quadro estiver aberto, a cena é relida.
- [ ] **Passo 4: testes:** backlinks da nota mostram o desenho; renomear; `javascript:` não abre; link em texto (`[[Nota]]` dentro do texto) também abre.

**Arquivos:** `src/board/link.rs`, `src/scene/container.rs`, testes em `crates/scriba-app/tests/views/`.
**Rodar:** `cargo test -p scriba-plugin-draw`, `T-app views`. **Commit:** `Drawing elements link to notes`

### Tarefa 13: exportar PNG, SVG e `.excalidraw`

- [ ] **Passo 1:** no menu da aba, "Exportar desenho…" abre o diálogo do canvas (`Quadro-estados`): formato, só a seleção, fundo, tema e escala (1x, 2x, 3x), com a prévia. Copiar como PNG fica ao lado de Salvar.
- [ ] **Passo 2:** PNG por `raster`, SVG por `outline_svg`, e `.excalidraw` com as imagens dentro.
- [ ] **Passo 3: testes:** o SVG não tem script nem endereço externo; o `.excalidraw` gerado a partir da nota, lido de novo, dá a mesma cena; gravar por cima pergunta.

**Arquivos:** `src/export.rs`, `src/board/export_dialog.rs`, `locales/`.
**Rodar:** `cargo test -p scriba-plugin-draw`, `T-app views`. **Commit:** `Drawings export to PNG, SVG and Excalidraw`

### Tarefa 14: desenho novo, página do plugin e primeira abertura

- [ ] **Passo 1:** comando `draw.new`, "Novo desenho", sem atalho: cria `Desenho AAAA-MM-DD HHmm.excalidraw.md` na pasta da nota atual e abre com a ferramenta Seleção. Com uma nota em foco, "Inserir desenho" cria e põe `![[…]]` no cursor.
- [ ] **Passo 2:** `Plugin` `draw`: título "Quadro", resumo "Desenhos do Excalidraw em arquivos do vault", ícone `Shapes`, grupo Notas, `arrives_off`. Traz: "Aba de desenho", "Desenhos dentro das notas", "Comando Novo desenho". Ao desligar: "Os desenhos continuam no vault e abrem como texto. Nas notas, aparece o nome do arquivo."
- [ ] **Passo 3:** na primeira abertura, entra na lista de um a um e nas duas opções prontas, como o Mermaid.
- [ ] **Passo 3b:** registrar com `register_command`, com nomes nos dois locales, os comandos do quadro que hoje são atalhos fixos (camadas, agrupar, desagrupar, duplicar, prender, alinhar, zoom, letras das ferramentas e "Exportar desenho…"), sem Ctrl+Shift+G encobrir o Grafo; e o "Menu do elemento" do canvas `Quadro-estados` (botão direito: Duplicar, Agrupar, Prender no lugar).
- [ ] **Passo 4: testes:** `every_plugin_has_its_texts`; `each_plugin_leaves_and_comes_back` com o quadro aberto e algo por salvar; `draw.new` na raiz, numa pasta e com nome repetido.

**Arquivos:** `src/{lib,commands}.rs`, `crates/scriba-app/src/views/mod.rs`, `locales/`, testes.
**Rodar:** `T-app shell`, `T-app locales`. **Commit:** `Drawings can be created`

---

## Tarefa 15: fechamento

- [ ] **Código:** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`.
- [ ] **Ida e volta de verdade:** um desenho feito no excalidraw.com, editado no Scriba e reaberto lá, elemento por elemento. O mesmo com um `.excalidraw.md` do Obsidian; sem o Obsidian à mão, o teste usa os arquivos de exemplo e as notas da versão dizem isso.
- [ ] **Telas:** um agente que não escreveu o código compara com o canvas, nos dois temas, e as telas antigas com a 0.2.8.
- [ ] **Desempenho:** a cena de 500 elementos, com os alvos da Tarefa 1; o vault de 10 mil notas com o plugin ligado e desligado; o tamanho do executável.
- [ ] **Segurança:** SVG malicioso em imagem, JSON enorme e recursivo, `link` com esquema estranho.
- [ ] **Revisão (G7):** `/code-review` sobre o que mudou desde a 0.2.8.
- [ ] **Documentos:** Spec, README com um print, licenças das fontes, `plano-plugins.md`.
- [ ] **Versão:** `0.2.9`, commit `Version 0.2.9`, push, PR para a `main` com CI verde, tag `v0.2.9`.

## 3. Riscos

| Risco | O que fazer |
|---|---|
| Perder dados de um desenho feito em outro programa | Só o elemento mudado é reescrito; ida e volta testada com arquivos reais |
| O formato do Excalidraw muda | O que é novo cai em `Unknown` e fica no arquivo |
| Um desenho grande com zoom alto gasta muita memória | Só o que está à vista vira imagem, com teto |
| Uma forma absurda (1 milhão de px) prende a hachura | O porte para a varredura em 100 mil linhas |
| O tremido do traço muda ao editar | A semente é do elemento e não muda; o porte dá a mesma linha do site |
| Escrever o arquivo inteiro a cada gesto | Pausa de 300 ms, e só o trecho mudado |
| O executável cresce com as fontes | Medido no protótipo; Virgil sai se passar de 1 MB no total |

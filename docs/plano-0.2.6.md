# Scriba 0.2.6 — Mermaid: plano de implementação

> **Para quem executa:** use o workflow `scriba-versao`, uma tarefa por vez. Os passos usam caixas (`- [ ]`).

**Objetivo:** um bloco ` ```mermaid ` vira diagrama no Live, na Leitura e na exportação, com as cores do tema.

**Arquitetura:** plugin novo no crate `scriba-plugin-mermaid`, em `crates/plugins/mermaid`. O `merman` gera o SVG numa tarefa de segundo plano, o `SvgRenderer` do GPUI o transforma em imagem, e o editor só lê o cache.

**De onde vem:** [plano de plugins](plano-plugins.md), §6 (0.2.6). Telas: artboards `Mermaid-nota` e `Mermaid-estados` de https://claude.ai/artifact/UbMCgrd1egzxzHdsXSLUs2, com cópias locais em `target-referencia/canvas/telas/` (`Mermaid-nota`, `Mermaid-estados` e `Plugins-estados`, em `.png` para ver e `.html` para as medidas exatas). Valem as regras do [plano da 0.2.4](plano-0.2.4.md), §1.

> **O que foi conferido.** Li o código do Scriba, do GPUI (`gpui-fast` 0.1.22) e do `merman` 0.14.0. Nada foi compilado: a Tarefa 1 é o protótipo que confirma, e as outras só começam depois dela.

---

## 1. Decisões

1. **Versão travada:** `merman = "=0.14.0"`, recursos padrão (`all-diagrams`, `svg`, `layout-shoal`, `native-compact`) mais `parity-svg`. Nunca `layout-elk` nem `layout-mermaid-legacy`: trazem código EPL-2.0. Um teste confere o `Cargo.lock`.
2. **Texto medido pelo mesmo desenhista.** O `merman` recebe `with_line_width_measurer`, que chama `SvgRenderer::measure_text_width` do GPUI. Sem isso, a caixa pode sair menor que o texto.
3. **Cores do tema.** Um documento de tema v2 do `merman`, que estende `studio`, é montado com as cores do app, inclusive as que a pessoa mudou. A tabela está no fim da Tarefa 1. A aparência (`light` ou `dark`) é a do tema em uso.
4. **Com o cursor dentro do bloco,** o código aparece em cima e o desenho embaixo. É a única mudança no editor da base, e vale só para quem pedir: `query`, `tasks` e `base` continuam como hoje.
5. **Erro:** diz a linha e o trecho. A frase é nossa, em português; a do `merman`, que é em inglês, fica na dica de quem passar o mouse. O último desenho bom daquele bloco continua à vista, apagado, só enquanto o cursor está nele.
6. **Limites:** corpo de até 100 KB; desenho interrompido depois de 5 s (`OperationControl`); até 64 desenhos guardados por janela, com a memória de vídeo devolvida ao sair do cache.
7. **Segurança:** links e `click` do Mermaid não fazem nada, nem na nota nem no HTML exportado. O SVG exportado não tem `<script>`, `on*=`, `javascript:` nem endereço externo.
8. **Chegada:** quem atualiza recebe o Mermaid desligado, com a etiqueta "Novo" (PL10). Instalação nova: ligado nas duas opções da primeira abertura.

## 2. Mapa

| # | Tarefa | Tipo |
|---|---|---|
| 1 | Protótipo | medida, sem código no app |
| 2 | Plugin que chega numa atualização | comportamento |
| 3 | O crate e o desenho, sem janela | código novo |
| 4 | O bloco com o código e o desenho juntos | editor |
| 5 | O desenho na nota | tela, do canvas |
| 6 | Exportação | comportamento |
| 7 | Página do plugin e primeira abertura | textos |
| 8 | Fechamento | feita à parte |

---

### Tarefa 1: protótipo

Fora do repositório, numa pasta própria, com o mesmo `gpui-kit` do Scriba. É feita na sessão principal, antes do workflow.

- [ ] Contar os crates que entram no `Cargo.lock` do Scriba e o tempo de compilação do zero e incremental.
- [ ] Gerar os seis diagramas do "Pronto quando" (fluxograma, sequência, classes, estados, ER, Gantt), com acentos, nos dois temas, e ver a imagem do `SvgRenderer`.
- [ ] Medir: primeiro desenho, seguintes, e um fluxograma de 300 nós. Alvo: abaixo de 100 ms fora da thread da interface.
- [ ] Conferir o tamanho do executável antes e depois.
- [ ] `cargo deny` ou leitura à mão: nenhuma licença copyleft nova.

**Resultado (2026-12-26, `merman` 0.14.0, `gpui-kit` 0.13.0, release).** Passa.

- Os seis do "Pronto quando", mais pizza e mapa mental, saem legíveis e com acentos nos dois temas. O primeiro desenho levou até 34 ms e os seguintes cerca de 1 ms; a imagem, de 3 a 16 ms.
- 300 nós: 89 ms na primeira vez e 8 ms nas seguintes. Sem guardar as larguras já medidas eram 190 ms, então **o medidor guarda** (texto, família, tamanho, peso).
- O pedido vem de `renderer.default_svg_request()`. `SvgRequest::default()` pede outro perfil e falha com `MissingCapability(ParitySvg)`. O mesmo acontece com `SvgPipeline::resvg_safe()`: **não passar pipeline**; o perfil compacto já sai sem `foreignObject`.
- O tema precisa de `"form":{"elevation":"flat"}`. A sombra do `studio` tira fluxo, sequência, classes, estados e ER do perfil compacto.
- Erros: o `span` do diagnóstico dá a linha e o trecho, inclusive com CRLF. Tipo inexistente e corpo vazio vêm com o mesmo código (`merman.parse.no_diagram_detected`), sem `span`: a diferença é nossa.
- 46 crates novos. Licenças: MIT, Apache-2.0 e BSL-1.0, mais três MPL-2.0 (`cssparser`, `cssparser-macros`, `dtoa-short`), usados sem alteração, como o `dwrote` e o `option-ext`, que o Scriba já traz.
- Também desenham: `<br>`, subgrafos, `classDef` e `style`, `%%{init}%%`, ícones, `loop`/`alt`/`autonumber`, gitGraph, journey, timeline, quadrantChart, xychart e C4.
- **`parity-svg` entra.** Com ele desenham também o cabeçalho com `title`, o texto em Markdown (`` "`**a**`" ``) e os diagramas com `click`, e o `SvgRenderer` aceita o SVG. Custa 6 MB no executável do protótipo (43 para 49) e nenhum crate novo. Os oito tipos principais continuam no perfil compacto, com o mesmo desenho.
- **Antes de desenhar, o corpo é limpo**, sem mudar o número das linhas: as linhas `click …`, `link …` e `links …` ficam vazias, e as marcas `<b>`, `</b>`, `<i>`, `</i>`, `<strong>`, `<em>`, `<u>` e os seus fechos saem (sem isso aparecem escritas no diagrama). `<br>` fica.
- **Depois de desenhar, o SVG é conferido:** todo `href` ou `xlink:href` que não comece com `#` sai, e `url(` só vale com `#`. No teste malicioso, `click … href` deixava um `<a xlink:href="https://…">`; `<script>` e `onclick` saíam só como texto, escapados.
- Sem `rough-svg`, `look: handDrawn` responde `MissingCapability`: o erro diz "Este recurso do Mermaid ainda não é desenhado".
- O tamanho do executável do Scriba antes e depois é medido no fechamento.

**Cores conferidas no protótipo**, nos dois temas, com os 8 tipos principais e 16 exemplos reais. `mistura(a, b, t)` é `a·t + b·(1−t)` por canal. O contraste baixo só gera aviso no `merman`, então uma cor escolhida pela pessoa nunca impede o desenho.

| No `merman` | De onde vem no app |
|---|---|
| `seed.canvas` | `background` |
| `seed.surface`, `surface.node`, `surface.emphasis` | `popover`; se for igual ao `background` (tema claro), `sidebar` |
| `surface.container` | mistura(caixa, `background`, 0,5) |
| `seed.callout`, `surface.callout` | `accent` (o fundo de passar o mouse) |
| `stroke.border` | mistura(`muted_foreground`, `background`, 0,57) |
| `stroke.connector` | `muted_foreground` |
| `stroke.guide` | `input` |
| `seed.ink`, `text.primary`, `text.title`, `text.callout`, `text.on_emphasis`, `data.fill_ink` | `foreground` |
| `text.muted` | `secondary_foreground` |
| `seed.accent` | `link` |
| `status.info`, `.success`, `.warn`, `.danger` | `info`, `success`, `warning`, `danger` |
| `data.ink` (10) | `muted_foreground`, `link`, `info`, `success`, violeta, `warning`, rosa, ciano, lima, magenta |
| `data.fill` (10) | mistura(cor de `data.ink`, `background`, 0,38 no escuro e 0,30 no claro) |

Violeta, rosa, ciano, lima e magenta são fixos: `#a78bfa #fb7185 #38bdf8 #a3e635 #e879f9` no escuro e `#7c3aed #be123c #0369a1 #4d7c0f #a21caf` no claro.

O documento, com `seed`, `roles` e `data` dentro da aparência (no nível de cima, `data` é recusado):

```json
{"schema_version": 2, "extends": "studio",
 "form": {"elevation": "flat", "radius": 6, "container_radius": 8, "stroke_width": 1, "connector_width": 1.25, "chart": {"pie_opacity": 1}},
 "typography": {"sans": ["<fonte do editor>", "Segoe UI", "Noto Sans", "sans-serif"], "base_size_px": 14, "label_weight": 400, "title_weight": 600},
 "appearances": {"dark": {"seed": {}, "roles": {}, "data": {"ink": [], "fill": [], "fill_ink": ""}}}}
```

O protótipo está em `target-referencia/proto-mermaid/`: `src/main.rs` (o medidor com a tabela de larguras, o pedido, a leitura dos erros), `cores.py` (a tabela acima) e `out/par.png` e `out/par-real.png` (como deve ficar). O `SvgRenderer` devolve a imagem com o dobro do tamanho natural (`scale_factor` 1).

**Passa se:** os seis ficam legíveis e o custo cabe em G5. **Se não passar:** repetir com o `mermaid-rs-renderer` (MIT) e reescrever as decisões 1 a 3.

### Tarefa 2: plugin que chega numa atualização

**Arquivos**
- Mudar: `crates/scriba-shell/src/{plugins,settings_page/plugins,workspace/first_run/choice}.rs`, os `Plugin`, `locales`, testes

- [ ] **Passo 1:** `Plugin` ganha `pub arrives_off: bool`, falso nos 14. `is_on` de um plugin ausente do mapa vale `!arrives_off`.
- [ ] **Passo 2:** `pub fn is_new(cx: &App, id: &str) -> bool`: `arrives_off` e ausente do mapa.
- [ ] **Passo 3:** a linha do plugin mostra a etiqueta "Novo" do canvas (`target-referencia/canvas/telas/Plugins-estados.png` e `.html`, "Plugin que chegou numa atualização"). Ao sair da página, os novos são gravados como desligados, e a etiqueta não volta. Não há chave nova no `settings.json`.
- [ ] **Passo 4:** a primeira abertura grava todos os plugins, ligados ou não, então ninguém que passa por ela vê "Novo".
- [ ] **Passo 5: testes** com um plugin de mentira que chega desligado: ausente vale desligado e novo; sair da página o torna visto; ligar o tira de novo; um `settings.json` da 0.2.1 e um da 0.2.5 mantêm os 14 ligados.

**Rodar:** `T-shell`, `T-app shell`. **Commit:** `Plugins can arrive turned off`

### Tarefa 3: o crate e o desenho, sem janela

**Arquivos**
- Criar: `crates/plugins/mermaid/{Cargo.toml,src/{lib,diagram,palette,error}.rs,src/tests.rs,locales/{pt-BR,en}.json}`
- Mudar: `Cargo.toml`, `Cargo.lock`, `crates/scriba-core/src/boundaries_tests.rs`

- [ ] **Passo 1: a função central**, sem GPUI além do tipo de medida:

```rust
/// As cores com que um diagrama é desenhado.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Palette { pub dark: bool, pub canvas: Rgb, pub node: Rgb, pub callout: Rgb,
    pub guide: Rgb, pub connector: Rgb, pub text: Rgb, pub muted: Rgb, pub accent: Rgb,
    pub info: Rgb, pub success: Rgb, pub warning: Rgb, pub danger: Rgb }

pub enum Failure {
    Empty,
    /// O tipo de diagrama não existe.
    Unknown { word: String },
    /// Linha do corpo, a partir de 1, e o trecho.
    Syntax { line: usize, excerpt: String, detail: String },
    TooLarge,
    /// Um recurso que o `merman` não desenha sem `rough-svg`.
    Unsupported,
    Other(String),
}

/// A largura de um texto de uma linha: texto, família, tamanho, peso, estilo.
pub type Measure = Arc<dyn Fn(&str, &Font) -> Option<f64> + Send + Sync>;

pub fn draw(body: &str, palette: &Palette, measure: &Measure) -> Result<String, Failure>;
```

  `Rgb` é um `[u8; 3]`. `Font` é a tradução do `TextStyle` do `merman`. `palette.rs` faz as misturas e monta o documento de tema da Tarefa 1; a leitura das cores do app fica na Tarefa 5, que é quem tem `cx`.
- [ ] **Passo 2: erros.** `RenderError::Parse` dá `terminal_diagnostic_details()`: `span` em bytes vira linha (sem contar a cerca) e trecho de até 40 caracteres; `ResourceLimitExceeded` e `Cancelled` viram `TooLarge`; `NoDiagram` e tipo desconhecido viram `Unknown` com a primeira palavra.
- [ ] **Passo 3: limites e limpeza.** O corpo é limpo antes e o SVG é conferido depois, como na Tarefa 1. `OperationControl` com prazo de 5 s; corpo acima de 100 KB nem chega ao `merman`.
- [ ] **Passo 4: testes.** Os seis diagramas de exemplo saem sem erro, com `<svg`, com os acentos e com a cor do texto do tema; cada `Failure`, com a linha certa; linha em arquivo com CRLF; corpo só com espaços é `Empty`; `click A "javascript:alert(1)"`, `href` externo e rótulo com `<script>` não deixam nada executável nem endereço externo no SVG; `<b>` some do rótulo; `title` no cabeçalho e texto em Markdown desenham; `look: handDrawn` é `Unsupported`; tema claro e escuro dão SVGs diferentes.
- [ ] **Passo 5: licença.** Teste em `boundaries_tests.rs`: `Cargo.lock` sem `merman-elk-layered`.

**Rodar:** `cargo test -p scriba-plugin-mermaid`, `T-core`. **Commit:** `Mermaid diagrams become SVG`

### Tarefa 4: o bloco com o código e o desenho juntos

**Arquivos**
- Mudar: `crates/scriba-shell/src/editor/{config,resources}.rs`, `editor/render/{code_view,mod}.rs`, `workspace/blocks.rs`, `crates/scriba-shell/tests/editor/code_view.rs`

- [ ] **Passo 1:** `CodeBlock` ganha `pub unit: usize` (a posição do bloco na nota, que não muda enquanto se digita dentro dele) e `pub editing: bool` (o cursor está nele).
- [ ] **Passo 2:** o registro por linguagem guarda também se o desenho acompanha a digitação: `set_code_renderer(language, renderer)` continua como é, e `set_live_code_renderer(language, renderer)` liga o acompanhamento.
- [ ] **Passo 3:** em `render_content`, um bloco revelado no Live com renderizador que acompanha é desenhado como hoje, com o desenho embaixo, a 12 px. No modo Fonte, só o código. `parts` não muda: a única folha de texto continua sendo a do código, então cursor, seleção e busca ficam iguais.
- [ ] **Passo 4: testes:** revelado, o renderizador que acompanha é chamado com `editing` e o corpo de agora, e `displayed_texts` traz o código; o que não acompanha não é chamado; no modo Fonte, nenhum é; `unit` é o mesmo antes e depois de digitar uma linha nova no bloco; as setas atravessam o bloco como antes.

**Rodar:** `cargo test -p scriba-shell --test editor`. **Commit:** `A code block can show its drawing while edited`

### Tarefa 5: o desenho na nota

**Arquivos**
- Criar: `crates/plugins/mermaid/src/{blocks,view}.rs`, `crates/scriba-app/tests/mermaid.rs`
- Mudar: `crates/plugins/mermaid/src/lib.rs`, `crates/scriba-app/src/{main,lib}.rs`, `Cargo.toml` do `scriba-app`, `theme/metrics.rs`

- [ ] **Passo 1: `Diagrams`**, um por janela, `BlockHost` da linguagem `mermaid`. Cache por (corpo, `Palette`): `Drawing`, `Ready { svg: Arc<ParsedSvg>, size, image }` ou `Failed(Failure)`. Quando sai do cache, a imagem vai para `retired` e é devolvida com `window.drop_image`, como em `views/graph/draw.rs`.
- [ ] **Passo 2: pedido.** Fora do bloco, desenha na hora. Com `editing`, espera 300 ms sem mudança. O trabalho roda em `cx.background_executor()`; ao voltar, um corpo que ninguém mostra mais é descartado.
- [ ] **Passo 3: último desenho bom**, por (aba, `unit`), só com `editing`. Sai quando o cursor sai do bloco.
- [ ] **Passo 4: tamanho.** Tamanho natural até a largura do texto; mais largo, encolhe até 60%; daí em diante, 60% com rolagem horizontal. A imagem é gerada na resolução da tela (`SvgSize::ExactSize`), e muda com o zoom e com o monitor.
- [ ] **Passo 5: estados do canvas:** abrir `target-referencia/canvas/telas/Mermaid-estados.png` e `Mermaid-nota.png`; as medidas e os textos exatos estão nos `.html` de mesmo nome. O "desenhando" só aparece depois de 200 ms, para não piscar. Clicar no desenho põe o cursor na primeira linha do corpo; dentro de um embed, não faz nada.
- [ ] **Passo 6: leitor de tela:** o desenho tem papel de imagem e, como nome, o tipo do diagrama e o `title` ou `accTitle` dele.
- [ ] **Passo 7: testes** em `tests/mermaid.rs`: o desenho aparece no Live, na Leitura e num embed; digitar mantém o anterior até o novo ficar pronto; erro mostra a linha e mantém o último desenho só com o cursor dentro; mudar o tema redesenha; 70 blocos diferentes deixam 64 no cache; desligar o plugin devolve o código, e religar redesenha.

**Rodar:** `cargo test -p scriba-plugin-mermaid`, `cargo test -p scriba-app --test mermaid`, `cargo test -p scriba-shell --test editor`. **Commit:** `Mermaid blocks show the diagram`

### Tarefa 6: exportação

**Arquivos**
- Mudar: `crates/scriba-core/src/blocks.rs`, `crates/scriba-features/src/export/{results,css,tests}.rs`, `crates/plugins/mermaid/src/blocks.rs`, `crates/scriba-app/tests/export.rs`

- [ ] **Passo 1:** `BlockResult::Drawing { svg: String, label: String }`, com a documentação de que quem o monta garante um SVG sem script nem endereço externo.
- [ ] **Passo 2:** sai como `<figure class="drawing" role="img" aria-label="…">` com o SVG dentro; `max-width: 100%` e `break-inside: avoid` na impressão. Vários diagramas na mesma página não repetem `id`.
- [ ] **Passo 3:** o exportador do Mermaid usa sempre as cores do tema claro, como o resto do HTML. Erro vira `Unavailable` com a frase da tela.
- [ ] **Passo 4: testes:** o HTML tem o SVG e não tem a cerca; dois diagramas, `id` distintos; nenhum `http` fora do `xmlns`; com o plugin desligado, sai como código, igual à 0.2.5.

**Rodar:** `T-core`, `cargo test -p scriba-features export`, `T-app export`. **Commit:** `Exported notes carry their diagrams`

### Tarefa 7: página do plugin e primeira abertura

- [ ] `About`: grupo "Notas", depois de Bases; ícone `Workflow`; resumo "Diagramas em blocos mermaid"; "Fluxogramas, sequências, classes, estados, cronogramas e outros diagramas escritos em texto, dentro da nota."; traz "Blocos `mermaid` nas notas" e "Diagramas no HTML e no PDF". Ao desligar: "Os blocos `mermaid` voltam a aparecer como código. Nada é apagado das suas notas."
- [ ] Primeira abertura: "Só notas" passa a citar "diagramas". "Um a um" ganha a linha.
- [ ] Testes: 15 plugins, na ordem; "15 de 15 ligados" numa instalação nova e "14 de 15" numa atualização.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`. **Commit:** `Mermaid joins the Plugins page`

## Tarefa 8: fechamento

- [ ] **Código:** `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`.
- [ ] **GP1 a GP4**, agora com 15.
- [ ] **GP5:** abrir o vault de 10 mil notas não fica mais lento que na 0.2.5; uma nota com 20 diagramas abre sem travar a digitação.
- [ ] **Telas:** por outro agente, contra `Mermaid-nota` e `Mermaid-estados`, nos dois temas, e as telas de sempre contra a 0.2.5. O traçado dos diagramas é o da biblioteca: compara-se o arranjo em volta.
- [ ] **PDF:** os seis exemplos legíveis.
- [ ] **Revisão (G7):** `/code-review` sobre o que mudou desde a 0.2.5.
- [ ] **Documentos:** Spec (D32: Mermaid entra; LaTeX continua fora), README, avisos de licença do `merman`.
- [ ] **Versão:** `0.2.6`, push, CI verde, tag.

## 3. Riscos

| Risco | O que fazer |
|---|---|
| Diagrama malicioso trava ou consome memória | Limites do `merman`, prazo de 5 s, tamanho máximo |
| Memória de vídeo cresce com a digitação | Só o último desenho bom por bloco; teste do cache |
| Fonte do SVG difere da do app | Mesma medida e mesma família do editor; protótipo confere |
| `merman` muda rápido | Versão travada; só `diagram.rs` conhece a API dele |

# Scriba 0.2.7 — Notas de áudio: plano de implementação

> **Para quem executa:** use o workflow `scriba-versao`, uma tarefa por vez. Os passos usam caixas (`- [ ]`).

**Objetivo:** gravar pelo microfone para dentro da nota e ouvir ali mesmo.

**Arquitetura:** plugin novo no crate `scriba-plugin-audio`, em `crates/plugins/audio`. Gravar e tocar ficam atrás de duas interfaces (`Input` e `Output`), com o `rodio` de verdade no app e versões de mentira nos testes. A base ganha uma coisa só: um arquivo embutido na nota pode ser desenhado por um plugin.

**De onde vem:** [plano de plugins](plano-plugins.md), §6 (0.2.7). Telas: `Audio-nota` e `Audio-estados` de https://claude.ai/artifact/UbMCgrd1egzxzHdsXSLUs2, com cópias locais em `target-referencia/canvas/telas/` (`.png` para ver, `.html` para medidas e textos exatos). Valem as regras do [plano da 0.2.4](plano-0.2.4.md), §1.

> **O que foi conferido.** Li o código do Scriba, do `rodio` 0.23.0 e do `flacenc` 0.5.1. Nada foi compilado: a Tarefa 1 é o protótipo.

---

## 1. Decisões

1. **Crates:** `rodio = "=0.23.0"` sem os padrões, com `playback`, `flac`, `mp3`, `mp4`, `vorbis` e `wav`; `flacenc = "=0.5.1"`. O `symphonia`, que decodifica, é MPL-2.0: compatível com a Apache-2.0 do Scriba quando usado sem alteração, com o aviso de licença junto.
2. **Formato gravado:** FLAC, mono, 16 bits, 16 kHz, com o filtro próprio do protótipo. Microfone que já entrega 16 kHz ou menos fica na taxa dele.
3. **Nada se perde.** O som vai para um WAV temporário a cada meio segundo, fora do vault, na pasta de dados do Scriba (`recordings/<id>.wav`, com `<id>.json` dizendo vault, nota, posição e início). Só depois de o FLAC estar no vault e o texto na nota os dois são apagados.
4. **Onde entra:** na posição do cursor no começo da gravação, que acompanha as edições feitas enquanto isso. No meio de uma frase, entra depois da linha; dentro de lista, citação, código ou tabela, depois do bloco inteiro. Se a nota foi fechada, mudou por fora ou sumiu: no fim dela, ou numa nota nova com o nome da gravação.
5. **Nome:** `Gravação 2026-12-22 14.30.flac`, na pasta de anexos do vault, com número se já existir.
6. **Um de cada vez:** uma gravação e um áudio tocando no app inteiro. Gravar pausa o que toca.
7. **Velocidade sem mudar o tom** da voz, de 0,75× a 2×. O `rodio` só acelera mudando o tom, então entra um esticador próprio (WSOLA), num arquivo só.
8. **Fora:** transcrição, forma de onda, edição do áudio e áudio dentro do HTML exportado, que continua levando o nome do arquivo.
9. **Linux:** a `libasound` passa a ser exigida para abrir o Scriba, mesmo com o plugin desligado, porque o `cpal` a liga no executável. O instalador confere e avisa. O protótipo mede se dá para evitar.
10. **Chegada:** desligado para quem atualiza, com "Novo"; ligado em instalação nova. O microfone só é aberto pelo comando de gravar.
11. **Testes sem aparelho de som:** nenhum teste abre o microfone nem a saída de som de verdade, porque rodam na máquina de quem desenvolve e em CI sem placa de som. `Input` e `Output` de mentira entram pelo `install` do plugin, e o app só liga os de verdade no `main`.

## 2. Mapa

| # | Tarefa | Tipo |
|---|---|---|
| 1 | Protótipo | medida, sem código no app |
| 2 | Arquivo embutido desenhado por plugin | editor |
| 3 | Gravar, sem tela | código novo |
| 4 | Tocar, sem tela | código novo |
| 5 | O tocador na nota | tela, do canvas |
| 6 | Gravar pelo app | tela, do canvas |
| 7 | Recuperar, fechar e avisos | tela, do canvas |
| 8 | Página do plugin, configuração e pacotes | textos |
| 9 | Fechamento | feita à parte |

---

### Tarefa 1: protótipo

Na sessão principal, fora do repositório.

- [ ] Crates que entram, tempo de compilação e tamanho do executável, antes e depois.
- [ ] FLAC contra WAV num minuto de fala de verdade: tamanho e tempo de compactação. O número entra no README.
- [ ] 48 kHz para 16 kHz pelo conversor do `rodio`: comparar o espectro com o de um filtro próprio; escolher.
- [ ] Erro que o Windows devolve com o microfone bloqueado nas configurações de privacidade e com nenhum microfone.
- [ ] No Linux (CI): o executável abre sem `libasound`? Se não, confirmar a decisão 9.

**Resultado (2026-12-26, `rodio` 0.23.0, `cpal` 0.18.2, `flacenc` 0.5.1).** Passa. Código em `target-referencia/proto-audio/src/main.rs`.

- 65 crates compilam do zero em 1 min 37 s, com 2 tarefas. O executável do protótipo tem 2,5 MB.
- **O conversor de taxa do `rodio` não serve:** um tom de 9 a 15 kHz volta inteiro como ruído audível. O filtro próprio (`Resampler`, polifásico, janela de Blackman, 48 passagens por lado na taxa de saída) preserva até 7 kHz e derruba o que passa de 9 kHz a 0,4%. Vale para 48 kHz e 44,1 kHz; 86 s de voz levam 0,7 s. No app ele roda em blocos, guardando o fim do bloco anterior.
- **FLAC:** 86 s de voz sintética em 16 kHz caem de 2.690 KB (WAV) para 1.283 KB (48%), 0,9 MB por minuto, em 0,17 s. A codificação vai quadro a quadro com `encode_fixed_size_frame`, sem o arquivo inteiro na memória. A volta é idêntica, e o `ffmpeg` aceita o arquivo.
- **O cabeçalho precisa de um acerto:** o `flacenc` escreve no STREAMINFO o tamanho do último bloco como mínimo, e o `symphonia` responde "end of stream". Depois de todos os quadros, `info.set_block_sizes(bloco, bloco)` e `set_total_samples`; o cabeçalho é regravado no fim.
- Abrir com `Decoder::try_from(File)`: dá a duração sem decodificar. Pular para 40 s cai na amostra certa.
- **O microfone é lido pelo `rodio::cpal`, não pelo `rodio::microphone`.** O do `rodio` guarda só 100 ms, descarta o que não couber e encerra a gravação para sempre em qualquer aviso, até numa falha passageira (`Xrun`). No nosso: a função do `cpal` só copia para uma fila de 10 s; `Xrun`, `DeviceChanged` e `RealtimeDenied` seguem gravando; `DeviceNotAvailable`, `StreamInvalidated` e `BackendError` encerram com `Lost`.
- **Microfone bloqueado no Windows:** o `cpal` devolve `BackendError` com "(os error -2147024891)" na mensagem (`E_ACCESSDENIED`), então `Denied` é isso ou `ErrorKind::PermissionDenied`. Lido no código, não testado: bloquear o microfone mudaria uma configuração da máquina.
- Linux: o `cpal` liga a `libasound` direto. A decisão 9 fica.

### Tarefa 2: arquivo embutido desenhado por plugin

**Arquivos**
- Mudar: `crates/scriba-shell/src/editor/{config,resources}.rs`, `editor/render/{media,mod}.rs`, `workspace/blocks.rs`, `crates/scriba-app/tests/editor/`

- [ ] **Passo 1:** `EmbedRenderer = Rc<dyn Fn(&EmbedFile, &mut Window, &mut App) -> AnyElement>`; `EmbedFile { path: Option<VaultPath>, target: String, label: String, interactive: bool }`. O editor guarda por extensão, em minúsculas: `set_embed_renderer(extension, renderer)`.
- [ ] **Passo 2:** `BlockHost` ganha `fn extensions(&self) -> &'static [&'static str]`, vazio por padrão. O registro com dono é o mesmo dos blocos, então ligar e desligar já funciona.
- [ ] **Passo 3:** em `render_image`, um alvo com extensão registrada vai para o renderizador, com `path: None` se o arquivo não existe. Imagens e notas continuam no caminho de hoje.
- [ ] **Passo 4: testes:** `![[a.xyz]]` registrado chama o renderizador no Live, na Leitura e num embed (`interactive` falso); sem registro, o texto de hoje; `![[a.xyz|rótulo]]` passa o rótulo; clicar em volta põe o cursor na linha; o alvo com `%20` e com pasta é resolvido.

**Rodar:** `T-app editor`. **Commit:** `Plugins can draw embedded files`

### Tarefa 3: gravar, sem tela

**Arquivos**
- Criar: `crates/plugins/audio/{Cargo.toml,src/{lib,input,recorder,resample,flac,pending}.rs,src/tests/}`
- Mudar: `Cargo.toml`, `Cargo.lock`

- [ ] **Passo 1: `Input`:** `fn open(&self, device: Option<&str>) -> Result<Box<dyn Stream>, InputError>`; `Stream` entrega blocos de amostras, a taxa e os canais. `InputError { NoDevice, Denied, Lost, Other(String) }`. A versão de verdade usa o `rodio::cpal`, como descrito na Tarefa 1.
- [ ] **Passo 2: `Recorder`:** numa thread própria. Junta os canais, reduz a taxa, grava o WAV temporário e informa duração e nível (0 a 5) quatro vezes por segundo. `pause`, `resume` e `stop`. O cabeçalho do WAV é reescrito a cada meio segundo, então o arquivo é válido a qualquer momento.
- [ ] **Passo 3: `flac::encode(wav, dest)`**, em segundo plano, por blocos, sem ler o arquivo inteiro para a memória. Grava em arquivo temporário e renomeia.
- [ ] **Passo 4: `pending`:** lista as gravações que sobraram, com nota, início e duração. Um `.json` ilegível ainda deixa recuperar o WAV.
- [ ] **Passo 5: testes** com uma entrada de mentira (um tom de 440 Hz em 48 kHz, dois canais): duração com erro menor que 10 ms; o FLAC decodificado tem a mesma frequência; pausa não entra; a entrada que some no meio devolve `Lost` e guarda o que veio; cortar o WAV em qualquer ponto ainda dá uma gravação válida; disco cheio (escritor que falha) para e guarda.

**Rodar:** `cargo test -p scriba-plugin-audio`. **Commit:** `Record the microphone to FLAC`

### Tarefa 4: tocar, sem tela

**Arquivos**
- Criar: `crates/plugins/audio/src/{output,player,stretch}.rs`

- [ ] **Passo 1: `Player`:** `play(path)`, `pause`, `resume`, `seek(Duration)`, `set_speed(f32)`; estado com posição e duração. Um por app. A posição é a do que já saiu, não a do que foi lido.
- [ ] **Passo 2: `stretch`:** WSOLA em mono e estéreo, janelas de 30 ms, busca de 10 ms. Em 1× devolve as amostras sem tocar nelas.
- [ ] **Passo 3: duração** pelo cabeçalho, sem decodificar tudo; MP3 sem cabeçalho de duração é contado em segundo plano.
- [ ] **Passo 4: testes** com uma saída de mentira: 1,5× de um tom de 440 Hz dura dois terços e continua em 440 Hz; pular e pausar dão a posição certa; trocar de áudio para o anterior; arquivo corrompido e formato desconhecido dão erro, sem parar a thread. Amostras pequenas dos cinco formatos em `tests/fixtures`, geradas por nós.

**Rodar:** `cargo test -p scriba-plugin-audio`. **Commit:** `Play audio files at any speed`

### Tarefa 5: o tocador na nota

**Arquivos**
- Criar: `crates/plugins/audio/src/{blocks,view}.rs`, `crates/scriba-app/tests/audio.rs`
- Mudar: `crates/scriba-app/src/{main,lib}.rs`, `theme/metrics.rs`

- [ ] Extensões `flac`, `wav`, `mp3`, `m4a` e `ogg`. Aparência e textos de `Audio-estados`, coluna 1. O nome mostrado é o rótulo, se houver, ou o nome do arquivo.
- [ ] Teclado, na Leitura: Tab chega ao tocar, à barra e à velocidade; na barra, setas pulam 5 s; Espaço toca e pausa. Em Live, Tab é do texto: o tocador recebe o foco por clique.
- [ ] A velocidade vale para todos e fica em `settings.audio.speed`.
- [ ] O áudio continua se a nota sair da tela; fechar a aba, desligar o plugin ou apagar o arquivo o para.
- [ ] Testes: os três estados; pular pela barra; só um toca; arquivo ausente; desligar no meio.

**Rodar:** `cargo test -p scriba-app --test audio`. **Commit:** `Embedded audio has a player`

### Tarefa 6: gravar pelo app

**Arquivos**
- Criar: `crates/plugins/audio/src/{service,status}.rs`
- Mudar: `crates/scriba-shell/src/editor/` (a posição que acompanha edições, se ainda não existir), `workspace/attachments.rs`, testes

- [ ] Comandos `audio.record` (começa; se já grava, para), `audio.pause`. Sem atalho de fábrica. Precisam de uma nota aberta em Live ou Fonte.
- [ ] `editor.anchor()` devolve uma posição que acompanha as edições e some com o editor.
- [ ] Barra de status e avisos de `Audio-estados`, coluna 2.
- [ ] Ao parar: compacta em segundo plano, grava pela mesma função dos anexos colados e insere `![[…]]` numa linha própria, numa edição só, que Ctrl+Z desfaz sem apagar o arquivo.
- [ ] Testes: a posição depois de editar antes e depois dela; trocar de nota e de vault gravando; nota fechada; nota apagada; dois `stop` seguidos; Ctrl+Z.

**Rodar:** `cargo test -p scriba-app --test audio`, `T-app editor`. **Commit:** `Record into the open note`

### Tarefa 7: recuperar, fechar e avisos

- [ ] Fechar a janela, sair e trocar de vault param e salvam antes, sem perguntar, com espera de até 10 s; passando disso, a gravação fica para recuperar.
- [ ] Ao abrir o vault, uma gravação que sobrou mostra a pergunta de `Audio-estados`, coluna 3. "Apagar" manda o WAV para a lixeira do sistema.
- [ ] Os quatro avisos da coluna 3. No Windows, "Abrir configurações" abre `ms-settings:privacy-microphone`; no Linux, o aviso não tem botão.
- [ ] Desligar o plugin gravando pergunta "Parar a gravação e desligar?", pelo mesmo caminho das perguntas da 0.2.4.
- [ ] Testes de cada caso com entrada de mentira.

**Rodar:** `cargo test -p scriba-app --test audio`, `T-app shell`. **Commit:** `A recording survives closing and crashes`

### Tarefa 8: página do plugin, configuração e pacotes

- [ ] `About`: grupo "Notas", depois de Mermaid; ícone `Mic`; resumo "Gravar pelo microfone e ouvir dentro da nota"; "Grava o que o microfone ouve, guarda em FLAC na pasta de anexos e põe um tocador na nota."; traz "Comando Gravar áudio", "Tocador para flac, wav, mp3, m4a e ogg", "Tempo da gravação na barra de status". Ao desligar: "Os áudios continuam no vault, e a nota mostra só o nome deles."
- [ ] Configurações, seção "Notas de áudio": microfone, com a lista lida ao abrir a página.
- [ ] `packaging/linux/ci-deps.sh` com `libasound2-dev`; `install.sh` confere a `libasound.so.2` e diz o pacote a instalar; `test-install.sh` cobre.
- [ ] Avisos de licença do `symphonia` (MPL-2.0) no que é distribuído.

**Rodar:** `T-shell`, `T-app shell`, `T-app locales`. **Commit:** `Audio notes join the Plugins page`

## Tarefa 9: fechamento

- [ ] Código, GP1 a GP5 e revisão (G7), como nas versões anteriores.
- [ ] **De ponta a ponta, sem microfone de verdade:** uma entrada de mentira de 10 minutos, ligada por variável de ambiente só em compilação de teste, entra na nota e toca. O FLAC é conferido por outro decodificador.
- [ ] **Depende de uma pessoa:** ouvir uma gravação feita num microfone de verdade. Se ninguém tiver testado até a tag, as notas da versão dizem isso.
- [ ] **Telas:** por outro agente, contra `Audio-nota` e `Audio-estados`, nos dois temas.
- [ ] Spec, README. Versão `0.2.7`, push, CI verde, tag.

## 3. Riscos

| Risco | O que fazer |
|---|---|
| O driver de áudio trava ou some | Gravação e saída em threads próprias; o app nunca espera por elas |
| Reduzir a taxa piora a voz | Protótipo compara; 24 kHz de reserva |
| `libasound` ausente impede de abrir no Linux | Conferida no instalador e dita no README |
| Testes de áudio instáveis no CI | Nenhum teste usa dispositivo de verdade |

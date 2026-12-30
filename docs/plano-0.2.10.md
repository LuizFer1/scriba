# Scriba 0.2.10 — Transcrição de áudio: plano de implementação

> **Para quem executa:** use o workflow `scriba-versao`, uma tarefa por vez. Os passos usam caixas (`- [ ]`). Começa só depois da 0.2.9 publicada.

**Objetivo:** um botão no tocador transforma o áudio em texto na nota, no próprio computador, com um de dois modelos que a pessoa baixa nas configurações.

**Arquitetura:** continua no plugin `scriba-plugin-audio`. O `transcribe-cpp` roda num processo separado (`scriba transcribe`), que lê o áudio, manda o texto em partes e termina. O app cuida do download, da fila e da nota.

**De onde vem:** pedido de 2026-12-27 e a [pesquisa de modelos](transcricao.md). Valem as regras do [plano da 0.2.4](plano-0.2.4.md), §1.

> **O que foi conferido.** Li o código do Scriba, do `transcribe-cpp` 0.6.0 e as páginas dos dois modelos. Tamanho e SHA-256 vêm do Hugging Face e batem com os arquivos medidos. O consumo foi medido pelo Python, não pelo Rust. Nada foi compilado: a Tarefa 1 é o protótipo.

**É a versão que o usuário chama de 0.2.9.5.** O número gravado é 0.2.10: o Cargo e o atualizador só aceitam três números. A 0.2.10 fica no mesmo lugar, depois da 0.2.9 e antes da 0.3.0.

---

## 1. Decisões

1. **Dois modelos,** escolhidos pelo usuário. São os arquivos `Q4_K_M`, sempre desta revisão:

| | Leve (padrão) | Preciso |
|---|---|---|
| Modelo | Cohere Transcribe 2 Nano | Cohere Transcribe 2 |
| Repositório | `handy-computer/cohere-transcribe-2.0-nano-gguf` | `handy-computer/cohere-transcribe-2.0-gguf` |
| Revisão | `e964315c3683c5c767418452ccce0819f455ac11` | `c5ee570b152bafdede71a08da15a10526d889209` |
| Bytes | 334.728.224 | 1.404.711.296 |
| SHA-256 | `96685bb54510d43e6cd7c729d02931a232466721cc4de3cec5d5d4f3438bcf81` | `27ce7f9d9a69bf00353e8d69a17a4a79f070fad993a3e836ab76514589da8890` |
| Memória, no pico | 713 MB | 1.807 MB |
| Velocidade, 2 threads | 8,0× | 1,45× |
| 10 min de áudio | 1 a 3 min | 7 a 9 min |
| Palavras erradas, fala lida | 2,7% | 2,0% |
| Palavras erradas, conversa | 12,8% | 10,0% |
| Licença | Apache-2.0 | Apache-2.0 |

2. **O Scriba não distribui modelo.** Ele baixa do Hugging Face, do endereço com a revisão fixa, só quando a pessoa clica em "Baixar". A linha do modelo mostra autor, licença e um link para a página dele.
3. **Tudo local.** O áudio e o texto não saem do computador. A única conexão é o download.
4. **Só quando a pessoa pede.** Gravar não transcreve sozinho. Nada é carregado na memória antes do clique.
5. **Processo separado.** A memória volta inteira ao terminar, cancelar encerra na hora, e uma falha no C++ não derruba o Scriba nem a nota aberta.
6. **Em blocos de cerca de 30 s,** cortados no ponto mais silencioso. O motor não informa progresso; com blocos, a barra anda, uma hora de áudio não vai inteira para a memória e o que já saiu não se perde.
7. **Uma transcrição por vez** no app; as outras esperam na fila. Metade dos núcleos, no mínimo 2, em prioridade abaixo do normal. Gravar continua possível.
8. **Onde entra o texto:** logo abaixo do áudio, como texto comum em parágrafos, numa edição só, que Ctrl+Z desfaz. Entra no fim, não aos poucos, para não disputar o cursor. Se a nota fechou ou mudou de nome, o texto vai para ela do mesmo jeito. *Mudou na revisão do código:* se a nota sumiu, ou não tem mais aquele áudio, o texto não é escrito em lugar nenhum e espera para ser copiado; pôr no fim, como na gravação, podia atingir outra nota com o mesmo nome.
9. **Memória.** Com menos memória livre do que o pico do modelo mais 500 MB, o Scriba avisa e deixa a pessoa escolher entre continuar, usar o Leve (se baixado) e cancelar.
10. **Processador.** O programa é compilado para um mínimo fixo, nunca para a máquina do CI: o padrão do `ggml` ajusta ao computador que compila e quebraria em outros. Proposta: AVX2. Sem ele, a seção explica que a transcrição não funciona naquele computador, e o resto do Scriba segue igual.
11. **Idioma:** o do app, com escolha entre os 14 do modelo. Sem idioma, o modelo pode responder em outro.
12. **Fora desta versão:** transcrever enquanto grava, separar quem fala, tempo por palavra, placa de vídeo, outros modelos e transcrever vários áudios de uma vez.

## 2. A seção "Transcrição"

Em Configurações → Notas de áudio, abaixo de "Gravação". O texto é definitivo, a menos que o canvas mude:

> **Transcrição**
> Transforma o áudio em texto neste computador. O áudio não é enviado para nenhum lugar.
>
> ◉ **Leve** · recomendado  [Baixar · 335 MB]
> Usa cerca de 700 MB de memória enquanto transcreve. 10 minutos de áudio levam de 1 a 3 minutos. Erra cerca de 13 em cada 100 palavras numa conversa.
> Cohere Transcribe 2 Nano · Apache-2.0 · Ver página do modelo
>
> ○ **Preciso**  [Baixar · 1,4 GB]
> Usa cerca de 1,8 GB de memória enquanto transcreve. 10 minutos de áudio levam de 7 a 9 minutos. Erra cerca de 10 em cada 100 palavras numa conversa. Melhor com 8 GB de memória ou mais.
> Cohere Transcribe 2 · Apache-2.0 · Ver página do modelo
>
> **Idioma do áudio** [Português ▾]
>
> A memória só é usada durante a transcrição. Os tempos variam com o computador.

Estados de cada linha: não baixado; baixando (porcentagem, MB e "Cancelar"); conferindo; pronto ("Apagar", com o espaço que libera); falhou ("Tentar de novo", com o motivo); sem espaço em disco. Os números da tela são os da Tarefa 1, se mudarem.

## 3. Mapa

| # | Tarefa | Tipo |
|---|---|---|
| 1 | Protótipo | medida, sem código no app |
| 2 | Telas no canvas | desenho, com aprovação do usuário |
| 3 | Baixar e guardar os modelos | código novo |
| 4 | O processo que transcreve | código novo |
| 5 | A seção nas configurações | tela, do canvas |
| 6 | Botão, progresso e texto na nota | tela, do canvas |
| 7 | Pacotes, licenças e CI | empacotamento |
| 8 | Fechamento | feita à parte |

A correção do seletor de microfone sai nesta versão, junto com a transcrição (decisão do usuário em 2026-12-27). Já está feita e testada, no commit `63dd499` do ramo `fix/microphone-list`; entra antes da Tarefa 3, depois de a 0.2.9 ser publicada.

---

### Tarefa 1: protótipo

**Feita em 2026-12-28.** Com o mínimo AVX2, em blocos de 20 a 35 s, 2 threads e a máquina livre, os 66 trechos juntos (560 s, 1.266 palavras) dão os números da decisão 1. Com o processador 60% ocupado por outros programas, o Leve cai para 4,5× e o Preciso, medido só em trechos soltos, para 1,2×; os tempos da tela vão de um caso ao outro. Nada se perde nos cortes: saem 1.248 e 1.254 palavras. O Leve passou de 3×, então não há biblioteca por tipo de processador. `Clean` e `Verbatim` empatam em velocidade (8,2× e 8,0×) e em erro (8,3% e 8,4%). Silêncio digital faz o modelo inventar uma frase em laço: blocos sem som não vão ao motor. Chiado, ruído e música deram texto vazio. O motor soma 4,3 MB. **Falta:** a máquina virtual de 4 GB.

Fora do repositório, em `target-referencia/proto-transcribe-rs`. **É a tarefa que decide se o resto segue como está.**

- [x] `transcribe-cpp = "=0.6.0"`, sem os padrões, ligado de forma estática no Windows (MSVC) e no Linux. Precisa de CMake, que não está no `PATH` desta máquina. Medir tempo de compilação e quanto o executável cresce.
- [x] Mínimo do processador, por `TRANSCRIBE_CMAKE_ARGS`: `GGML_NATIVE=OFF` com AVX2, FMA, F16C e BMI2. Medir de novo os dois modelos, com a máquina livre: os números atuais vêm de um programa que podia usar AVX-512. **Se o Leve ficar abaixo de 3×,** comparar com `dynamic-backends`, que leva uma biblioteca por tipo de processador.
- [x] Blocos de 30 s contra o áudio inteiro, nos mesmos 66 clipes e numa gravação de 20 min: erro, tempo e pico. Conferir que nenhuma palavra some ou se repete no corte. *Medido nos 66 trechos emendados (9 min), não em 20 min.*
- [x] Estilo `Clean` (tira hesitações e repetições) contra `Verbatim`: erro e leitura. O usuário escolhe o padrão com exemplos na mão.
- [x] Silêncio, música e fala em outro idioma: o que sai. Tratar `OutputRepetition` e `OutputTruncated`. *Fala em outro idioma não foi medida.*
- [ ] **Não feito** (as notas da versão dizem): uma máquina virtual com 4 GB e 2 núcleos: os dois modelos, com o Scriba aberto. **Se o Preciso não couber,** a linha dele diz "Precisa de 8 GB".

### Tarefa 2: telas no canvas

- [x] Artboards `Transcricao-config` (a seção, com todos os estados) e `Transcricao-nota` (botão, progresso, fila, avisos), nos temas claro e escuro. O usuário aprova antes das Tarefas 5 e 6.

### Tarefa 3: baixar e guardar os modelos

**Arquivos:** criar `crates/plugins/audio/src/transcribe/{mod,models,download}.rs`; mudar `Cargo.toml` do plugin.

- [x] `models.rs`: a tabela da decisão 1, numa constante. `Model { id, url, bytes, sha256, peak_memory, .. }`.
- [x] `Source`: interface com `fetch(url, from) -> Read`, com versão de mentira nos testes. A de verdade usa o `ureq`, só `https`. **Não reaproveita o cliente do atualizador:** ele corta em 15 min, e 1,4 GB a 10 Mb/s leva 19. Aqui o prazo é de 30 s sem receber nada.
- [x] Guarda em `models/` na pasta de dados do Scriba, fora do vault. Baixa para `<id>.part`, continua de onde parou com `Range`, confere tamanho e SHA-256 e só então renomeia. Se o servidor ignora o `Range`, recomeça.
- [x] Confere o espaço em disco antes. Cancelar guarda o `.part`; "Apagar" tira os dois.
- [x] Testes: continuar após queda; soma errada apaga e avisa; servidor sem `Range`; arquivo maior que o esperado; disco cheio; cancelar; duas janelas pedindo o mesmo modelo.

**Commit:** `Download transcription models`

### Tarefa 4: o processo que transcreve

**Arquivos:** criar `transcribe/{worker,chunks,client}.rs`; mudar `crates/scriba-app/src/{main,cli}.rs`.

- [x] `scriba transcribe`: comando interno, fora da ajuda. Recebe pela entrada um JSON com áudio, modelo, idioma e threads; responde uma linha JSON por evento (`loaded`, `progress`, `text`, `done`, `error`). Não abre janela, não lê configuração e não conta como instância.
- [x] Lê os cinco formatos do tocador com o decodificador que já existe, em mono e 16 kHz, bloco a bloco.
- [x] `chunks.rs`: corta entre 20 e 35 s no trecho de menor energia. Função pura, testada sozinha.
- [x] `client.rs`: abre o processo sem console no Windows, em prioridade abaixo do normal. Cancelar, fechar o Scriba e desligar o plugin encerram o processo; se o Scriba cair, o processo percebe a entrada fechada e sai.
- [x] `Transcriber`: interface, com versão de mentira nos testes. **Nenhum teste baixa ou carrega um modelo de verdade.** Um teste manual, fora do CI, roda com os dois.
- [x] Testes: cortes em silêncio, em fala contínua e em áudio curto; processo que morre no meio; cancelar; arquivo ausente ou corrompido.

**Commit:** `Transcribe audio in a separate process`

### Tarefa 5: a seção nas configurações

**Arquivos:** mudar `crates/plugins/audio/src/settings.rs`, `crates/scriba-shell/src/settings/audio.rs`, `locales/{pt-BR,en}.json`.

- [x] `settings.audio.transcription { model, language }`. Valor desconhecido volta ao padrão e é mantido no arquivo.
- [x] A seção do §2, com todos os estados. O download segue com a página fechada e aparece na barra de status.
- [x] Escolher um modelo não baixado não o baixa sozinho. Apagar o escolhido passa para o outro, se estiver pronto.
- [x] Sem AVX2: a seção mostra só o aviso, sem botões.
- [x] Testes de cada estado, nos dois idiomas; a busca das configurações acha "transcrição".

**Commit:** `Choose a transcription model`

### Tarefa 6: botão, progresso e texto na nota

**Arquivos:** mudar `crates/plugins/audio/src/{view,service,status,notices,lib}.rs`; criar `crates/scriba-app/tests/audio/transcribe.rs`.

- [x] Botão "Transcrever" no tocador e comando `audio.transcribe`, para o áudio sob o cursor. Só em Live e Fonte.
- [x] Sem modelo baixado, o clique abre a escolha entre os dois, com o mesmo texto do §2. Depois de baixar, transcreve sem outro clique.
- [x] No tocador: "Transcrevendo… 40%" e "Cancelar"; na fila, "Na fila". Na barra de status, o mesmo resumo.
- [x] O texto entra como na decisão 8. Cancelar ou falhar no meio oferece "Pôr o que já saiu na nota".
- [x] Se já existe texto logo abaixo do áudio, o novo entra entre os dois; nada é substituído.
- [x] Áudio sem fala: aviso "Nenhuma fala encontrada", sem mudar a nota.
- [x] Aviso de pouca memória (decisão 9). Fechar o Scriba transcrevendo pergunta antes; desligar o plugin também.
- [x] Testes: Ctrl+Z; editar, trocar de nota, fechar e apagar a nota durante a transcrição; o mesmo áudio em duas notas; fila; cada aviso.

**Commit:** `Transcribe a recording into the note`

### Tarefa 7: pacotes, licenças e CI

- [x] CMake em `packaging/linux/ci-deps.sh`; conferir que já existe na imagem do Windows. Fixar `TRANSCRIBE_CMAKE_ARGS` num lugar só, usado no CI, no release e em casa.
- [x] `THIRD-PARTY-NOTICES.txt` com o `transcribe.cpp`, o `ggml` e o que mais o crate traz.
- [x] No release, um teste que abre `scriba transcribe` com um modelo inexistente e espera um erro claro: pega biblioteca faltando.
- [x] README, privacidade: o download do modelo entra na lista de conexões, só quando a pessoa pede.

**Commit:** `Ship the transcription engine`

### Tarefa 8: fechamento

- [x] Medir digitação, abertura do vault, memória parada e tamanho do executável contra a 0.2.9. *Iguais, menos o executável, que foi de 91,6 para 96,1 MB. Do zero, com o app do release: baixar o Leve e transcrever 1 min 43 s de conversa funcionou.*
- [x] As notas da versão citam a correção da lista de microfones.
- [x] Revisão visual por outro agente; capturas; `transcricao.md` com as medidas novas; Spec; notas da versão.
- [x] CI verde, tag `v0.2.10`. A primeira montagem parou no teste do motor (o script mandava um BOM no console UTF-8, corrigido em `dae5393`) antes de publicar; a tag passou para o commit corrigido.

### O que fica de fora, visto nas revisões

- Na coluna mais estreita possível (janela mínima com os dois painéis abertos), o botão "Pôr na nota o que já saiu" passa 3 px da borda.
- Fechar, escolher "Pôr o que já saiu e fechar" e voltar na segunda pergunta tira da fila os pedidos que ainda não tinham começado. Nenhum texto se perde.
- No Linux com Wayland e sem um gerenciador de área de transferência, o texto copiado ao fechar some com o app, como em qualquer programa.
- Com dois áudios em linhas seguidas, "Ver na nota" deixa o cursor na linha do segundo, que aparece como `![[…]]`.

## 4. Pronto quando

Numa instalação limpa, a pessoa grava, clica em "Transcrever", baixa o Leve e vê o texto embaixo do áudio, sem internet depois do download. Cancelar, fechar ou ficar sem memória nunca muda a nota nem perde o áudio.

## 5. Riscos

| Risco | Como o plano trata |
|---|---|
| Sem AVX-512, o Leve fica lento | A Tarefa 1 mede antes de tudo; há a saída por `dynamic-backends` |
| Computador antigo sem AVX2 | Aviso na seção; o resto do Scriba não muda |
| O CMake complica o build e aumenta o tempo do CI | Medido na Tarefa 1; a compilação em C++ fica no cache |
| O arquivo some do Hugging Face | Revisão e soma fixas; o erro é claro, e quem já baixou não é afetado |
| 1,7 GB trava um computador de 4 GB | Leve como padrão, aviso antes, processo separado |
| O texto sai errado e a pessoa confia nele | A taxa de erro aparece na escolha, e o áudio continua acima do texto |

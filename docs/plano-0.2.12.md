# Scriba 0.2.12 — A transcrição da reunião separada por fala

> **Estado:** aprovado em 2026-12-29, numa versão só, com o horário em cada fala. As telas foram aprovadas no mesmo dia (canvas, linha "0.2.12 Reunião por fala") e estão no código. Lançado no mesmo dia.

**Objetivo:** cada fala da reunião vira um parágrafo, com o nome de quem falou.

## 1. O problema

A 0.2.11 junta num parágrafo todas as falas seguidas do mesmo lado. Como "Participantes" é um lado só, a troca entre duas pessoas não abre parágrafo.

Numa reunião real, com 44,5 min de som dos participantes:

| | Parágrafos | O maior |
|---|---|---|
| 0.2.11 | 8 | 5.014 palavras |
| Um por trecho enviado ao motor (até 35 s) | 111 | 114 palavras, com pessoas misturadas |
| Um por fala, com a separação de vozes | cerca de 340 | 57 s de fala |

O segundo caminho não resolve: o corte cai numa pausa ou no tempo máximo, e não na troca de pessoa.

A última linha foi calculada sobre os tempos já medidos, com a regra do §3. O texto por fala ainda não foi gerado.

## 2. O que muda para a pessoa

```
**Eu** (0:12): Conseguiu olhar o relatório?

**Participante 1** (0:15): Olhei ontem, falta só a parte de custos.

**Participante 2** (0:21): Eu termino essa parte hoje.
```

- O horário é a posição no áudio.
- "Participante 1" é trocado pelo nome uma vez, e vale para a transcrição toda.
- Dá para juntar dois participantes ou passar uma fala para outra pessoa.
- Sem o modelo de vozes baixado, o texto sai como "Participantes", mas com parágrafos curtos.

## 3. Como funciona

1. **Separar as vozes** só no canal dos participantes. O microfone já é "Eu".
2. **Montar as falas.** Fala nova quando muda a pessoa, quando há mais de 2 s de pausa ou quando passa de 60 s. Um "aham" de menos de 1 s por cima de quem fala não parte a fala do outro.
3. **Transcrever cada fala** com o modelo já escolhido (Leve ou Preciso). Falas com mais de 35 s vão em partes e voltam para o mesmo parágrafo.
4. **Um modelo por vez na memória:** o de vozes sai antes de o de texto entrar.

**Modelo:** Nemotron 3 Diarization, Q8_0, de `handy-computer/Nemotron-3-Diarization-gguf`, já escolhido pelo usuário.

| | Medido |
|---|---|
| Download | 109 MB (108.664.384 bytes) |
| SHA-256 do arquivo testado | `8bb6dbb3de10c94f2b413e83e0219f6a7c4a86e3a9be3074e2b46e17b9770028` |
| Memória, no pico | 274 MB (o limite é 1 GB) |
| Tempo, 2 threads | 283 s para 44,5 min de som |
| Vozes por reunião | 8, no máximo |
| Revisão no Hugging Face | `dfb4385f5adcd8a108821404b787dbf3835b4590` |
| Licença | OpenMDW 1.1, sem cadastro para baixar |
| Concordância com um segundo modelo, falas de 0,8 s ou mais | 242 de 254 |

O `transcribe-cpp` 0.6.0, que o Scriba já usa, separa vozes também em Rust (`Model::diarize_session`). Não entra biblioteca nova.

## 4. Tarefas

Uma por commit, com o teste escrito antes. Testes com vozes de mentira: nenhum carrega um modelo.

- [x] **0. Protótipo.** Gerar o texto por fala da reunião de teste e comparar com o atual. Falas curtas têm menos contexto: medir o erro nos 56 trechos de `docs/transcricao.md`. **Se passar de 11,4%** (o erro dos blocos comuns), juntar falas vizinhas da mesma pessoa antes de seguir.
- [x] **1. Parágrafos sem o modelo.** Em `ticket.rs`, `say` abre parágrafo numa pausa de mais de 2 s ou, passados 60 s, no fim de uma frase. O evento `Said` passa a levar o começo da fala.
- [x] **2. Horário** no começo de cada parágrafo.
- [x] **3. Modelo de vozes** em `models.rs`, com revisão fixa e o mesmo download dos outros: continua de onde parou e confere a soma.
- [x] **4. Separar as vozes** no processo `scriba transcribe`, com progresso e cancelamento. Se falhar, a transcrição segue como "Participantes" e um aviso diz por quê.
- [x] **5. Falas por pessoa** (§3, item 2): função pura em arquivo próprio, ao lado de `sides.rs`.
- [x] **6. Configurações:** "Separar os participantes", com o tamanho, a memória e o limite de 8 vozes.
- [x] **7. Trocar o nome, juntar e corrigir.** Uma edição só, que Ctrl+Z desfaz.
- [x] **8. Ponta a ponta no app,** com a reunião de teste, e revisão visual por outro agente.

Na tarefa 8, o Scriba de verdade, numa pasta isolada, separou e transcreveu a conversa de teste com os dois modelos e trocou o nome de uma voz. Outro agente comparou as telas com o canvas, no escuro, no claro, em inglês e em 960x720; o que ele apontou foi corrigido e reconferido. Os avisos do Scriba desceram para o canto inferior direito, como no canvas; com um alarme aberto, que ocupa esse canto, eles sobem.

**Medido na tarefa 0:**

| Áudio | Erro |
|---|---|
| 56 trechos num canal só, 8 vozes separadas | 10,5% (o limite era 11,4%) |
| O canal dos participantes da conversa de teste | 4,9% (4,8% na 0.2.11) |

**Medido no processo pronto** (modelo Leve):

| | Conversa de teste, 8,5 min | Reunião real, cerca de 90 min, metade em silêncio |
|---|---|---|
| Separar as vozes | 44 s | 8 min 35 s |
| Total | 1 min 41 s | 15 min 32 s |
| Memória, no pico | 568 MB | 653 MB |
| Erro | 9,3% (8,8% na 0.2.11) | sem referência |
| Parágrafos | 51 | 369, o maior com 189 palavras |

O modelo corta as pontas das falas. Sem corrigir isso, o segundo erro era de 6,3%; por isso cada fala se estica até o som vizinho que ninguém marcou.

As telas das tarefas 6 e 7, e os avisos do microfone mudo, passam pelo canvas e pela aprovação do usuário antes do código. O que o canvas acrescentou:

- **"Quem falou"** no tocador, no lugar de "Transcrever", quando o texto com nomes já está embaixo do áudio. Ouve cada voz e troca o nome; o mesmo nome em duas linhas junta as duas.
- **"Trocar quem falou"**, um comando, corrige a fala do cursor.
- **Na primeira reunião,** pergunta se é para baixar o modelo de vozes. Sem ele, dá para seguir sem separar.

O horário passa de uma hora (`1:02:15`). O texto se reconhece pela forma `**nome** (horário):`, e não pelos nomes.

## 5. Defeitos vistos na mesma reunião

- [x] **Áudio colado no texto.** `![[audio.flac]]` logo abaixo de uma frase, sem linha em branco, aparece como imagem quebrada. Deve virar tocador.
- [x] **Fala repetida.** Uma mesma fala saiu como "Participantes" e como "Eu", provavelmente porque o microfone ouviu o alto-falante. Quando os dois lados dizem o mesmo no mesmo instante, fica só "Participantes".
- [x] **Microfone mudo.** O Scriba avisa quando falta o som do computador, mas não quando o microfone só entrega silêncio absoluto. Usar o mesmo aviso.

## 6. Riscos

- **Troca de nome no meio de uma fala longa.** Aconteceu uma vez: 27 s de uma pessoa saíram com o nome de outra. A tarefa 7 corrige à mão.
- **Falas de menos de 0,8 s:** a conferência não foi conclusiva (42 de 58).
- **Duas pessoas ao mesmo tempo:** 5,7% da fala na reunião medida. O texto dessas partes pode misturar palavras das duas.
- **Mais de 8 pessoas:** alguém divide o número com outra.
- **Mais tempo:** cerca de 6,5 min a mais por hora de reunião.

## 7. Decisões do usuário

1. **Uma versão só:** a 0.2.12 leva tudo, a separação das vozes, o horário e os defeitos do §5.
2. **Horário em cada fala:** sim.

## 8. Fora

Reconhecer a mesma pessoa em reuniões diferentes, sugerir nomes pelo que foi dito, e mais de 8 vozes.

## 9. Material

`target-referencia/proto-quem-fala/` (fora do git): o modelo, os tempos das falas da reunião de teste e os scripts da medição.

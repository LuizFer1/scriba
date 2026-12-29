# Transcrição de áudio: modelos que cabem num computador fraco

Pesquisa de 2026-12-27, pedida durante a 0.2.7. Dela saíram os dois modelos da 0.2.10: Cohere Transcribe 2 Nano (*Leve*) e Cohere Transcribe 2 (*Preciso*).

## Alvo

Metade de um computador médio, com 4 GB de RAM. O i5-1035G1 usado na medição faz [7.098 pontos](https://www.cpubenchmark.net/cpu.php?cpu=Intel+Core+i5-1035G1+%40+1.00GHz&id=3558) no PassMark; um [i5-1335U](https://www.cpubenchmark.net/cpu.php?cpu=Intel+Core+i5-1335U&id=5294) faz 13.706 e um [Ryzen 5 7530U](https://www.cpubenchmark.net/cpu.php?cpu=AMD+Ryzen+5+7530U&id=5126), 14.811. A máquina de teste tem 11,7 GB; os 4 GB foram julgados pelo pico de memória, não por um teste numa máquina de 4 GB.

## Medição

Processador, 2 threads, prioridade baixa. 66 trechos, 9 min: 20 frases lidas ([FLEURS pt_br](https://huggingface.co/datasets/google/fleurs)) e 46 trechos de entrevista ([CORAA-MUPE](https://huggingface.co/datasets/nilc-nlp/CORAA-MUPE-ASR)). Erro = palavras erradas, sem pontuação nem maiúsculas e com números por extenso; entre colchetes, intervalo de 95% por reamostragem. A referência da fala espontânea guarda repetições e hesitações, o que aumenta o erro de todos. O pico inclui o Python do medidor, menos no Whisper.

| Modelo | Baixar | Pico | Velocidade | Erro, lida | Erro, espontânea | Pontua | Licença |
|---|---|---|---|---|---|---|---|
| [Cohere Transcribe 2 Nano](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf), Q4 | 335 MB | 594 MB | 9,0× | 3,2% [2-5] | 13,2% [10-16] | sim | Apache-2.0 |
| [Parakeet Ultra](https://huggingface.co/moondream/parakeet-ultra), int8 | 488 MB | 1.133 MB | 11,6× | 3,6% [2-6] | 15,5% [13-18] | sim | CC-BY-4.0 |
| Parakeet Ultra, [Q4](https://huggingface.co/handy-computer/parakeet-ultra-gguf) | 486 MB | 1.052 MB | 7,7× | 3,6% [2-6] | 16,7% [14-20] | sim | CC-BY-4.0 |
| [Parakeet Redux](https://huggingface.co/moondream/parakeet-redux), int2 | 178 MB | 769 MB | 4,3× | 5,4% [3-8] | 22,1% [18-27] | sim | CC-BY-4.0 |
| Parakeet Redux, int4 | 182 MB | 900 MB | 7,0× | 5,2% [3-8] | 22,8% [19-27] | sim | CC-BY-4.0 |
| [FastConformer PT](https://huggingface.co/nvidia/stt_pt_fastconformer_hybrid_large_pc), int8 | 107 MB | 456 MB | 29,5× | 7,9% [5-11] | 25,0% [21-29] | sim | CC-BY-**NC**-4.0 |
| [Whisper small](https://huggingface.co/ggerganov/whisper.cpp), Q5 | 190 MB | 534 MB | 2,6× | 5,9% [4-9] | 27,0% [22-33] | sim | MIT |
| [Kroko PT](https://huggingface.co/Banafo/Kroko-ASR) 128L, int8 | 154 MB | 334 MB | 10,9× | 6,7% [4-9] | 27,8% [23-32] | sim | CC-BY-SA (a cópia usada diz Apache-2.0) |
| [Bem-te-vi](https://huggingface.co/marcelolx/bemtevi) | 52 MB | 650 MB | 30,2× | 11,2% [8-14] | 34,9% [29-41] | não | Apache-2.0 |
| Whisper base, Q5 | 60 MB | 254 MB | 8,4× | 12,8% [9-17] | 38,1% [33-45] | sim | MIT |

- **Sem AVX-512**, com o compilador rodando ao mesmo tempo: Cohere Nano 4,5×, Parakeet Ultra Q4 4,4×. Os do `sherpa-onnx` não foram medidos assim.
- O Whisper trabalha em janelas de 30 s: em clipes curtos cai para 2,9× (base) e 0,7× (small).
- O Kroko transcreve enquanto a pessoa fala; os outros, depois.
- **Fora:** [Moonshine](https://github.com/moonshine-ai/moonshine) não transcreve português. O Cohere Nano em int8 não roda no `sherpa-onnx` 2.0.4.

## Medição da 0.2.10

O motor que vai no Scriba: `transcribe-cpp` compilado para AVX2, sem AVX-512, com o áudio cortado em blocos de 20 a 35 s no trecho mais quieto. Mesmos 66 trechos, emendados, 2 threads, em 2026-12-28.

| Modelo | Pico | Velocidade | Com a máquina 60% ocupada | Erro, lida | Erro, espontânea |
|---|---|---|---|---|---|
| Cohere Transcribe 2 Nano, Q4 | 713 MB | 8,0× | 4,5× | 2,7% | 12,8% |
| Cohere Transcribe 2, Q4 | 1.807 MB | 1,45× | não medido em blocos | 2,0% | 10,0% |

O erro por tipo de fala vem do alinhamento do texto inteiro com a referência. Uma máquina de 4 GB não foi testada.

## Medição da reunião (0.2.11)

Cortar nas pausas de cada lado gera trechos menores que os blocos de 20 a 35 s. Com o Cohere Nano, 56 dos trechos acima numa conversa de dois lados (8 min 29 s, 1.055 palavras), em 2026-12-28:

| Caminho | Erro | Eu | Participantes |
|---|---|---|---|
| Um canal, em blocos | 11,4% | | |
| Por lado, nas pausas | 8,8% | 13,8% | 4,8% |
| Cada lado sozinho, em blocos | | 12,5% | 6,9% |

Oito respostas de 0,4 a 0,9 s ("Sim", "Ok", "Isso") saíram todas; "Aham" virou "Uh-huh". Um minuto de chiado e teclado não gerou texto.

## Separar quem fala (0.2.12)

[Nemotron 3 Diarization](https://huggingface.co/handy-computer/Nemotron-3-Diarization-gguf), Q8_0, 109 MB, no mesmo `transcribe-cpp`, com 2 threads. Ouve só o canal dos participantes e sai da memória antes de o Cohere Nano entrar. Medido em 2026-12-29 no processo do Scriba:

| | Conversa de teste, 8,5 min | Reunião real, cerca de 90 min, metade em silêncio |
|---|---|---|
| Separar as vozes | 44 s | 8 min 35 s |
| Total | 1 min 41 s | 15 min 32 s |
| Pico de memória | 568 MB | 653 MB |
| Erro | 9,3% (8,8% na 0.2.11) | sem referência |

- Com as 56 falas num canal só e 8 vozes, o erro foi de 10,5%, contra 11,4% em blocos.
- O modelo corta as pontas das falas. Cada fala se estica até o som vizinho que ninguém marcou; sem isso, o erro no canal dos participantes era de 6,3%, e com isso é de 4,9%.
- Um segundo modelo concordou em 242 de 254 falas de 0,8 s ou mais, e em 42 de 58 das mais curtas.

## Como entra no Scriba

- [`transcribe-cpp`](https://crates.io/crates/transcribe-cpp) 0.6.0, MIT, compila C++ com CMake: Cohere, Parakeet Ultra, Whisper.
- [`sherpa-onnx`](https://crates.io/crates/sherpa-onnx) 2.0.4, Apache-2.0, cerca de 6,5 MB de biblioteca no Windows: Parakeet, FastConformer, Kroko.
- A 0.2.10 usa o `transcribe-cpp`. O modelo é baixado quando a pessoa pede e nunca vai no instalador. Transcrever num processo separado devolve a memória ao terminar.

Código da medição: `target-referencia/proto-transcricao/` (fora do git).

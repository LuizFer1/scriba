# Relatório da noite de 2026-12-15 para 2026-12-16

Escrito às 07h20 de 2026-12-16, antes de desligar a máquina. O desligamento foi pedido para as 4h. Nessa hora a 0.1.6 estava rodando, e a máquina esperou ela parar (07h15).

## Onde parou

**0.1.6 — Editor: callouts, dobras e Properties.** Das 29 tarefas, **T01 a T24 estão feitas** (42 commits desde `fa56bbd`, o último é `65372f2`). Faltam:

| Tarefa | O quê |
|---|---|
| T25 | Opções do editor: chaves, página, modo padrão e visibilidade das Properties |
| T26 | Recuo com tabulação ou espaços |
| T27 | Fechamento automático de pares |
| T28 | Números de linha no modo Fonte |
| T29 | Spec e README da 0.1.6, versão 0.1.6 no `Cargo.toml` |

Depois disso vêm os portões (fmt, clippy, testes do workspace, limite de linhas) e a revisão final da versão inteira. O `Cargo.toml` ainda diz 0.1.5. A 0.1.6 **não tem tag**.

**Por que parou na T24 (teclado nas propriedades).** O revisor recusou a terceira rodada por um achado: o campo `Field.key` ficou sem leitura e quebraria o clippy. Corrigi à mão no `65372f2`. No mesmo commit corrigi um import sem uso (`frontmatter/index.rs`) e um tempo de vida desnecessário no teste. Depois disso o `clippy --workspace --all-targets -D warnings` passa, os 28 testes de propriedades passam e os 351 do core também.

## Como retomar

A cópia do workflow desta execução já aceita a T24 corrigida. Retomar com:

```
Workflow({
  scriptPath: "C:\\Users\\luisf\\.claude\\projects\\D--Projetos-Pessoais-Textus\\9a68fa05-3a87-4ba9-a8a8-0120a6eb2561\\workflows\\scripts\\scriba-versao-wf_373e011c-88d.js",
  resumeFromRunId: "wf_373e011c-88d",
  args: { version: "0.1.6", accept: ["T24"] }
})
```

As tarefas T01 a T24 vêm do cache, e a execução segue da T25. Se o cache não estiver mais disponível (outra sessão), rode `scriba-versao` com `{ version: "0.1.6" }`: o planejador lê o código atual e deve achar a Parte 1 e a maior parte da Parte 2 prontas. Depois, como nas outras versões: push, CI verde, tag `v0.1.6` e a 0.1.7.

## O que foi publicado nesta noite

| Versão | Tag | Observação |
|---|---|---|
| 0.1.3 | `v0.1.3` | Casa em ordem (já estava fechada no código) |
| 0.1.4 | `v0.1.4` | Navegação, links e marcação. Parei na T26 e corrigi à mão; depois do workflow corrigi três achados menores (comentário dentro de realce, leitura do Markdown em nota grande, zoom no painel de tarefas e nos cabeçalhos) |
| 0.1.5 | `v0.1.5` | Links inteligentes. O CI falhou num teste que esperava o texto em português (o CI roda em inglês); corrigido no `fa56bbd` |

As três saíram como release estável depois do CI verde.

## O que não foi feito

- **Nenhuma verificação manual** (G8 e V1 a V3: desempenho em release, telas contra o protótipo, temas, zoom a 50% e 200%). Foi decisão do usuário. As três releases chegaram às cópias instaladas sem essa conferência.
- **Achados menores das revisões finais** que ficaram abertos:
  - 0.1.4: o histórico de navegação com notas apagadas fora do app e com divisão de painel; o calendário não acompanha o zoom; `%%` dentro do frontmatter; o tooltip de link sem destino não aparece dentro de embeds; o grafo e a busca refazem trabalho a cada mudança do store.
  - 0.1.5: veja o resultado da revisão final no histórico do workflow (`add_block_id` sem chamador fora dos testes, entre outros).

  Nenhum desses é bloqueador.
- **Mudança no plano, sem código ainda:** na 0.2.0 o MCP passou a permitir apagar (para a lixeira), renomear e mover com reescrita de links (`fc8e929`, §8.3 M7).

## Lembretes para a 0.2.0

- O workflow lê a seção `### <versão>`, mas a 0.2.0 está em `## 8`. É preciso adaptar antes de rodá-lo.
- O merge na `main` e a tag da 0.2.0 pedem a confirmação do usuário (P13).
- A verificação manual de Windows e Linux (§8.8) precisa ser decidida com o usuário.

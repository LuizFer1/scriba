# Handoff — 2026-12-11

Estado do trabalho para continuar numa thread nova. Apague este arquivo quando a 0.1.3 começar.

## O que foi feito

1. **Mapa Obsidian × Scriba.** Recursos do núcleo do Obsidian (1.9 a 1.14) que o Scriba não tem, publicados como artefato com protótipo clicável por item: [Mapa Obsidian para Scriba](https://claude.ai/artifact/XWuNYokfK9WMssJ7HaA7RA) (slug `f71f0115-1599-4293-b063-74c1c8eb5ec9`). As decisões ficam no banco do artefato, coleção `decisions`.
2. **Decisões do usuário:** 32 aprovadas, 3 recusadas (recuperação de arquivo, nota única e aleatória, forças do grafo). Resultado em `docs/obsidian-recomendacoes.md`.
3. **Plano de implementação** (escrito pelo Fable): `docs/plano-v0.2.md`. Versões 0.1.3 a 0.1.18 e depois 0.2.0 (Scriba como app padrão para `.md`). Portões de qualidade em §5, as 13 decisões respondidas em §6 (todas pela recomendação, menos P1: **release estável a cada 0.1.x**).
4. **Workflow de desenvolvimento:** `.claude/workflows/scriba-versao.js` (descrito no plano, §5.7). Sonnet com esforço baixo codifica, Opus com esforço alto revisa; tudo sequencial, um cargo por vez com `CARGO_BUILD_JOBS=2`. Testado só com agentes simulados; nunca rodou de verdade. Não faz push nem tag.

## Estado do repositório

- Branch `v0.1-scaffold`, último commit `ff4b035` (versão 0.1.2). Releases v0.1.0 a v0.1.2 publicadas; secret `SCRIBA_SIGNING_KEY` existe.
- **Sem commit:** `docs/` (recomendações, plano, este arquivo) e `.claude/workflows/`.
- Identidade do git no repositório: Luiz Fernando, e-mail pessoal. `gh` logado como `LuizFer1`.
- Disco com ~15 GB livres; `target/` tem 17 GB e há pastas `target-a` a `target-e` (a `target-a` tem 564 MB) que parecem sobras. Conferir antes de apagar.

## Próximos passos

1. Commitar `docs/` (menos este arquivo, se preferir) e `.claude/workflows/` e dar push.
2. Rodar o workflow para a 0.1.3: `Workflow({ name: "scriba-versao", args: { version: "0.1.3" } })`. A 0.1.3 só divide os 16 arquivos com mais de 800 linhas (lista no plano, §5.5).
3. Ao terminar: push, esperar o CI verde em Windows e Ubuntu, tag `v0.1.3` e release (§5.6). Antes da tag, as verificações que exigem o app aberto (G8, V1 a V3) ficam com o usuário.

## Conta

O usuário quer usar outra conta do Claude. Esta thread rodou na conta empresarial (`claude auth status` ainda mostrava ela). Na thread nova, confirmar a conta antes de rodar o workflow.

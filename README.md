# Scriba

Editor e leitor de Markdown para Windows e Linux, escrito em Rust com GPUI. Junta notas, tarefas, rastreio de tempo, pomodoro, alarmes, calendário e grafo num só aplicativo, trabalhando sobre uma pasta de arquivos `.md` compatível com vaults do Obsidian.

**Estado:** início do desenvolvimento da v0.1. Ainda não há versão para baixar.

A especificação completa, com as decisões tomadas, as fases previstas e os riscos, está em [Spec.md](Spec.md).

## Desenvolvimento

Requer Rust estável e, no Windows, as ferramentas de build do Visual Studio com o SDK do Windows.

```
cargo test -p scriba-core
cargo run -p scriba-app -- caminho/da/nota.md
```

## Licença

Apache-2.0. Veja [LICENSE](LICENSE).

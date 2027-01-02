# Como escrever um plugin da comunidade

Um plugin da comunidade é um arquivo WebAssembly com um manifesto. Ele roda isolado: não vê o disco, a rede nem os outros plugins, e só alcança o que pede no manifesto e a pessoa aceita. Este guia usa Rust. Vale para a API 1.0, a partir do Scriba 1.0.0.

Os [cinco exemplos](../examples/plugins/) são plugins completos e pequenos:

| Exemplo | Mostra como |
|---|---|
| [tempo-de-leitura](../examples/plugins/tempo-de-leitura/) | desenhar um bloco, ler a nota e ter uma opção |
| [barras](../examples/plugins/barras/) | desenhar um SVG com as cores do tema |
| [palavras-repetidas](../examples/plugins/palavras-repetidas/) | ter um painel que acompanha a nota aberta |
| [nota-ao-acaso](../examples/plugins/nota-ao-acaso/) | ter um comando com atalho |
| [citacao-do-dia](../examples/plugins/citacao-do-dia/) | buscar na internet e gravar na nota do dia |

## 1. Começar

Você precisa do [Rust](https://rustup.rs) estável e do alvo dele para WebAssembly:

```sh
rustup target add wasm32-unknown-unknown
```

Copie a pasta `modelo` do repositório [scriba-plugins](https://github.com/LuizFer1/scriba-plugins) e troque `meu-plugin` pelo seu nome no `Cargo.toml` e no `manifest.json`.

Compile e ponha o arquivo ao lado do manifesto, com o nome `plugin.wasm`:

```sh
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/meu_plugin.wasm plugin.wasm
scriba plugin check .
```

O `check` lista tudo o que há de errado no manifesto e experimenta o arquivo.

O instalador do Windows não põe o `scriba` no `PATH`. No PowerShell, use o caminho completo; a resposta pode aparecer um instante depois, já abaixo da linha de comando:

```powershell
& "$env:LocalAppData\Programs\Scriba\scriba.exe" plugin check .
```

No Linux, se o terminal não achar o `scriba`, ele está em `~/.local/bin/scriba`.

Para usar, abra *Configurações → Plugins → Comunidade*, escolha **Liberar plugins da comunidade** e depois **Instalar de uma pasta**. O Scriba recarrega o plugin quando um dos três arquivos da pasta muda: basta compilar e copiar de novo. As mensagens de `app::log` e os erros aparecem em *Registro*, no cartão do plugin.

## 2. O manifesto

`manifest.json`:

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

- **Ids:** letras minúsculas sem acento, números e `-`. O do plugin não muda mais depois de publicado.
- **Textos:** `en` é obrigatório; os outros idiomas são opcionais. O nome tem até 60 letras e o resumo, até 200.
- **`icon`:** o nome de um ícone do [Lucide](https://lucide.dev/icons). Um nome desconhecido vira o ícone de plugin.
- **`blocks`:** as linguagens de bloco de código que o plugin desenha. As do Scriba (`query`, `tasks`, `base`, `mermaid` e `excalidraw`) e as que já se usam em notas, como `json`, `bash` e `text`, não podem.
- **`keys`:** o atalho sugerido. Começa com Ctrl, Alt ou uma tecla de função, e só vale se estiver livre.
- **`place`:** `left`, `right` ou `tab`. Cada painel também vira um comando na paleta.
- **`options`:** `text`, `number`, `toggle` ou `choice`. A de `choice` traz `choices`, uma lista de `{ "value", "title" }`. O Scriba monta a página de configurações.

### Permissões

| Permissão | O que libera |
|---|---|
| `notes:read` | listar, ler e buscar notas, saber qual está aberta e qual foi gravada |
| `notes:write` | o mesmo, e criar, alterar e mandar para a lixeira |
| `network:api.exemplo.com` | falar com este endereço, só por HTTPS |

Peça só o que usa: a pessoa lê a lista antes de instalar. Uma versão nova que pede mais só entra depois que ela aceita; de quem usa a internet, um bloco novo também conta. As pastas que ela excluiu nas configurações não existem para o plugin.

## 3. O código

Um plugin é um tipo com `Default` que implementa `Plugin`. Escreva só as funções do que o manifesto declara:

| Função | Quando é chamada | O que devolve |
|---|---|---|
| `start` | ao ligar, depois de uma falha e ao abrir um vault; sem vault, não vem | nada |
| `command` | a pessoa usou o comando | nada |
| `block` | desenhar um bloco | conteúdo |
| `panel` | desenhar um painel ou uma aba | conteúdo |
| `event` | clique ou campo mudado no conteúdo do plugin | o conteúdo novo |
| `status` | o texto da barra de status, com até 40 letras | texto ou `None` |
| `saved` | uma nota foi gravada no Scriba | nada |

Todas recebem um `Context`: idioma, nome do vault, nota, opções e as cores do tema. O idioma é `pt-BR` ou `en`.

A memória do plugin pode ser descartada a qualquer momento. O que precisa durar vai para `store`.

### O que ele mostra

`Content` é uma lista de partes: `Text`, `Markdown`, `Svg`, `List`, `Table`, `Button`, `Input`, `Checkbox`, `Select` e `Link`. O Scriba desenha cada uma com o tema em uso.

- **Botões e campos** têm um `id`, que volta em `event.part`. O valor vem em `event.value`.
- **SVG:** formas, caminhos, texto e grupos. Estilo, filtro, máscara, imagem e script são recusados. Use as cores de `context.theme`.
- **`Link`** abre uma nota, ou um endereço `https://` depois que a pessoa vê o destino e clica.
- **Limites:** 256 KB, 2.000 linhas e 50 colunas por conteúdo. O que passa é cortado, com um aviso.

### O que ele pede

| Módulo | Funções |
|---|---|
| `notes` | `list`, `read`, `search`, `create`, `edit`, `trash`, `daily` |
| `store` | `get`, `set`: até 1 MB, só do plugin |
| `http` | `get`, `send` |
| `app` | `open`, `notice`, `refresh`, `log`, `now`, `random`, `pick` |

Cada pedido devolve um `Result`. O `ErrorKind` diz o que houve: `Denied`, `NotFound`, `Conflict`, `TooLarge`, `Offline`, `Limited`, `Unsupported` ou `Invalid`. Com `?`, o erro aparece no lugar do conteúdo.

O que costuma surpreender:

- **Desenhar não grava.** Em `block`, `panel` e `status`, gravar nota devolve `Denied`. Grave em `command`, `event`, `saved` ou `start`.
- **`notes::edit` não passa por cima da pessoa.** Se a nota mudou enquanto o plugin trabalhava, volta `Conflict` e nada é gravado.
- **`notes::create` devolve o caminho criado.** Use esse nos pedidos seguintes: as pastas ficam escritas como já estavam no vault.
- **O relógio e o sorteio do Rust não funcionam ali.** Use `app::now` e `app::random`.
- **`notes::search`** aceita até 256 letras; mais que isso devolve `TooLarge`.
- **Não há temporizador.** O plugin só age quando é chamado.
- **`app::open` e `app::notice`** valem uma vez por chamada, e `open` só num comando ou num clique.
- **Um `saved` nunca vem de um plugin:** gravar dentro dele não chama ninguém de novo.

### Limites

| O quê | Valor |
|---|---|
| Memória | 64 MB |
| Tempo do plugin por chamada | 5 s, sem contar a espera pelos pedidos |
| Tempo total por chamada | 30 s |
| Pedidos por chamada | 1.000, dos quais 100 que gravam |
| Arquivo `plugin.wasm` | 10 MB |
| Rede | 5 MB para receber, 1 MB para enviar, 20 s de espera |

Passar da memória ou do tempo, ou um `panic`, conta como falha. Três seguidas desligam o plugin. Um erro devolvido com `Result` não conta; os pedidos além do limite só devolvem `Limited`.

## 4. Testar sem o Scriba

`cargo test` roda o plugin no seu computador. `testing::with_host` responde no lugar do Scriba:

```rust
#[test]
fn it_counts_the_note() {
    let mut context = Context::default();
    context.note = Some("a.md".into());
    let host = |request| match request {
        Request::NotesRead { .. } => Answer::Ok("uma nota curta".into()),
        other => panic!("{other:?}"),
    };
    let shown = testing::with_host(host, || {
        ReadingTime.block(&Block::new("leitura", ""), &context)
    });
    assert_eq!(shown, Ok(Content::markdown("**1 min** read · 3 words")));
}
```

## 5. Publicar

O catálogo é o repositório [scriba-plugins](https://github.com/LuizFer1/scriba-plugins). Ele guarda só o endereço do seu código; quem compila é o próprio catálogo, para o arquivo instalado ser o do código que se pode ler.

1. Deixe o código num repositório público do GitHub, com a licença e o `Cargo.lock` no commit.
2. Escreva um `README.md` ao lado do manifesto. É o que a pessoa lê antes de instalar. Para mostrar um bloco de código dentro dele, use uma cerca de quatro crases em volta.
3. Abra um pull request que cria `plugins/<id>.json`:

   ```json
   {
     "repository": "https://github.com/fulano/contador-de-leitura",
     "commit": "0123456789abcdef0123456789abcdef01234567"
   }
   ```

   O commit vai inteiro, com 40 dígitos. Se o plugin não está na raiz do repositório, diga a pasta em `folder`.

O CI compila, passa o `scriba plugin check` e mostra as permissões a quem revisa. Depois de aceito, o plugin aparece na aba Comunidade em até seis horas.

**Uma versão nova** é outro pull request, que troca o commit. O `version` do manifesto tem de aumentar. Quem já usa o plugin recebe a atualização sozinho, se ela não pede nada a mais.

**Um plugin que faz mal** é bloqueado: para de rodar em todos os computadores e a pessoa vê o motivo. Avise se encontrar um, numa issue do catálogo.

## 6. Outras linguagens

Qualquer linguagem que gere WebAssembly sem importar nada além de `scriba.host_call` e `scriba.host_read` serve. As mensagens são JSON; o formato está em [`scriba-plugin-api`](../crates/scriba-plugin-api/src/) e as funções a exportar, no [plano da 1.0.0](plano-1.0.0.md#31-o-arquivo-wasm).

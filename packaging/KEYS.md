# Chaves das atualizações

O Scriba só aplica um pacote assinado com a chave privada cuja pública foi embutida na compilação (ed25519, D27). A privada fica num secret do GitHub Actions; a pública, em [`update-public-key.txt`](update-public-key.txt).

Enquanto aquele arquivo disser `PLACEHOLDER`, o aplicativo responde "atualizações não configuradas" e o workflow de release falha de propósito.

## Criar o par (uma vez)

Faça numa máquina sua, com o repositório clonado. A chave privada nunca entra no repositório nem numa conversa.

1. Gere a chave num arquivo **fora** do repositório. O comando recusa sobrescrever um arquivo que exista e mostra a pública:

   ```sh
   cargo run -p scriba-core --example scriba-sign -- keygen "$HOME/scriba-signing.key"
   ```

2. Troque a linha `PLACEHOLDER` de `packaging/update-public-key.txt` pela pública (64 dígitos hexadecimais) e faça o commit.

3. Guarde a privada no secret que o workflow lê:

   ```sh
   gh secret set SCRIBA_SIGNING_KEY < "$HOME/scriba-signing.key"
   ```

4. Faça uma cópia da chave privada num lugar seguro e offline (gerenciador de senhas), e apague o arquivo.

## Se a chave for perdida ou vazar

As instalações só aceitam a chave pública com que foram compiladas. Não há troca automática:

- **Perdida:** gere outro par. Quem já instalou precisa baixar a versão nova à mão uma vez.
- **Vazada:** apague o secret, gere outro par, publique a versão nova e avise nas notas do release para baixá-la à mão. Quem controlar a chave antiga **e** o GitHub Releases do projeto ainda poderia atualizar instalações antigas.

## Publicar

Com a versão em `Cargo.toml` (`[workspace.package]`) já no commit:

```sh
git tag v1.2.3
git push origin v1.2.3
```

A tag precisa ser `v` seguido exatamente dessa versão.

## Assinar à mão

```sh
SCRIBA_SIGNING_KEY="$(cat caminho/da/chave)" sh packaging/sign.sh target/dist/*.zip target/dist/*.tar.gz
```

## Onde o aplicativo procura

A versão mais nova sai do redirecionamento de `https://github.com/LuizFer1/scriba/releases/latest`, e o pacote e a assinatura vêm de `releases/download/v<versão>/`. A API do GitHub não é usada: sem autenticação ela aceita 60 pedidos por hora por IP. Os nomes dos arquivos são os que `packaging/` gera; mudá-los quebra a atualização das versões já instaladas.

## Execuções de desenvolvimento

Não consultam, baixam nem aplicam nada:

- compilações de depuração;
- qualquer execução com `SCRIBA_CONFIG_DIR` (configurações isoladas);
- qualquer execução com `SCRIBA_DISABLE_UPDATES=1`.

Ao abrir à mão uma compilação de release para testar, medir ou tirar capturas, defina `SCRIBA_DISABLE_UPDATES=1`.

`SCRIBA_UPDATE_URL` troca a página de releases por um servidor local (`http://127.0.0.1:<porta>/releases`), e vale também em depuração. Ele responde `<url>/latest` com um 302 para `<url>/tag/v<versão>` e serve os arquivos em `<url>/download/v<versão>/`. A assinatura continua sendo exigida.

## Catálogo de plugins da comunidade

O índice do catálogo é assinado com **outra** chave. A pública fica em [`catalog-public-key.txt`](catalog-public-key.txt); enquanto o arquivo disser `PLACEHOLDER`, nada é consultado e só se instala de uma pasta. O texto assinado começa com `scriba-catalog-v1`, e o das atualizações com `scriba-update-v1`: uma assinatura não serve no lugar da outra.

O aplicativo lê `index.signed` e os pacotes em `https://github.com/LuizFer1/scriba-plugins/releases/download/catalog/`. As mesmas execuções de desenvolvimento de cima não consultam o catálogo. `SCRIBA_CATALOG_URL` troca o endereço por um servidor local, e `SCRIBA_CATALOG_PUBLIC_KEY`, na compilação, troca a chave.

A ferramenta que monta e assina o índice é `crates/scriba-catalog`; quem a chama é o workflow do repositório `scriba-plugins`.

### Criar a chave do catálogo (uma vez)

1. Gere o par, fora dos dois repositórios, e copie a pública para `packaging/catalog-public-key.txt`:

   ```sh
   cargo run -p scriba-core --example scriba-sign -- keygen "$HOME/scriba-catalog.key"
   ```

2. No repositório `scriba-plugins`, crie o ambiente `catalog`, só para a branch `main`, e guarde nele a privada:

   ```sh
   gh secret set SCRIBA_CATALOG_KEY --repo LuizFer1/scriba-plugins --env catalog < "$HOME/scriba-catalog.key"
   ```

3. Faça uma cópia offline da privada e apague o arquivo.
4. Depois de publicar a versão do Scriba que traz a chave pública, rode o workflow *Catálogo* à mão com `first` marcado. Ele cria o release `catalog` com um índice vazio. Da segunda vez em diante, `first` fica desmarcado: marcado, ele esvaziaria o catálogo.

Se a chave vazar, o caminho é o de cima: outro par, outra versão do Scriba.

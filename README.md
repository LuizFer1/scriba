<img alt="Scriba mostrando uma nota Resumo da semana em Live preview, com a árvore de arquivos à esquerda" src="docs/readme/nota-criada-por-agente.png" width="100%">

<p align="center">
  <b>Notas em Markdown, rápidas e locais. E a sua IA só entra se você deixar.</b><br>
  Editor e leitor com tarefas, cronômetro, calendário e grafo, sobre uma pasta de arquivos <code>.md</code>.<br>
  Escrito em Rust com GPUI, para Windows e Linux, sem navegador embutido.
</p>

<p align="center">
  <a href="https://github.com/LuizFer1/scriba/releases/latest"><img alt="Última versão" src="https://img.shields.io/github/v/release/LuizFer1/scriba?label=vers%C3%A3o&labelColor=232326&color=e8590c"></a>
  <img alt="Windows 10 e 11, x64, e Linux x86_64" src="https://img.shields.io/badge/Windows_10%2F11_%7C_Linux-x64-3d3d44?labelColor=232326">
  <img alt="Compatível com vaults do Obsidian" src="https://img.shields.io/badge/vaults-compat%C3%ADvel_com_Obsidian-3d3d44?labelColor=232326">
  <img alt="Servidor MCP para agentes de IA" src="https://img.shields.io/badge/MCP-incluso-3d3d44?labelColor=232326">
  <a href="LICENSE"><img alt="Licença Apache-2.0" src="https://img.shields.io/badge/licen%C3%A7a-Apache--2.0-3d3d44?labelColor=232326"></a>
</p>

<p align="center">
  <a href="https://github.com/LuizFer1/scriba/releases/latest"><img alt="Baixar para Windows" src="https://img.shields.io/badge/Baixar_para_Windows-E8590C?style=for-the-badge&logo=windows11&logoColor=white"></a>
  <a href="https://github.com/LuizFer1/scriba/releases/latest"><img alt="Baixar para Linux" src="https://img.shields.io/badge/Baixar_para_Linux-232326?style=for-the-badge&logo=linux&logoColor=white"></a>
  <br>
  <sub>Feito por uma pessoa só. Versão 0.2.12, em desenvolvimento ativo.</sub>
</p>

> [!WARNING]
> **O Windows pode mostrar "O Windows protegeu o computador" ao abrir o instalador.** O Scriba ainda não tem certificado de código, então o SmartScreen não conhece o arquivo. Clique em *Mais informações* e depois em *Executar assim mesmo*. No Windows 11 com o Smart App Control ativo o programa não abre: veja [os detalhes](#o-executável-não-tem-certificado-de-código). Baixe o Scriba só da [página de releases](https://github.com/LuizFer1/scriba/releases) deste repositório, onde cada arquivo traz a sua assinatura (`.sig`).

<table>
  <tr>
    <td width="33%" valign="top">
      <b>Seus arquivos, sem formato próprio</b><br>
      Uma nota é um <code>.md</code> numa pasta, compatível com vaults do Obsidian. Sem conta, sem nuvem e sem
      importar nada: abra a pasta que você já tem.
    </td>
    <td width="33%" valign="top">
      <b>IA sob as suas regras</b><br>
      O servidor MCP deixa um agente buscar, ler e escrever nas notas. Por padrão o acesso está
      <b>desligado</b>, e você escolhe <code>read</code> ou <code>write</code> vault a vault.
    </td>
    <td width="33%" valign="top">
      <b>Tudo num só app</b><br>
      Tarefas com subtarefas, cronômetro por tarefa, pomodoro, calendário com eventos que se repetem, relatório
      de tempo e grafo. Já vem pronto, e dá para desligar o que você não usa.
    </td>
  </tr>
</table>

## Veja funcionando

**Um agente de IA escreve no seu vault.** O Claude Code lê as tarefas do projeto e cria a nota, que aparece no Scriba na hora. O Scriba e o agente são os reais; o painel do terminal é desenhado a partir da saída verdadeira do agente (ferramentas chamadas e respostas).

<img alt="Gravação: o Claude Code usa o servidor MCP do Scriba para listar tarefas e criar a nota Resumo da semana, que aparece no Scriba" src="docs/readme/demo-mcp.gif" width="100%">

**Tarefas, tempo e calendário no mesmo lugar.** Cronômetro por tarefa, calendário com eventos e relatório da semana.

<img alt="Gravação: lista de tarefas com cronômetro, calendário do mês e relatório de tempo da semana" src="docs/readme/demo-tudo-num-app.gif" width="100%">

<table>
  <tr>
    <td width="33%"><img alt="Tarefas agrupadas por data, com prioridade, prazo e tempo registrado" src="docs/readme/tarefas.png"></td>
    <td width="33%"><img alt="Calendário do mês com eventos e tarefas com prazo, e o painel do dia" src="docs/readme/calendario.png"></td>
    <td width="33%"><img alt="Relatório de tempo da semana, com total, média por dia e horas por dia" src="docs/readme/relatorio-de-tempo.png"></td>
  </tr>
</table>

<sub>As imagens usam um vault de demonstração, com notas fictícias.</sub>

## O que tem

- **Notas.** Live preview e Leitura, com título editável, propriedades do frontmatter em bloco e links `[[...]]` clicáveis.
- **Tarefas.** Checkbox em qualquer nota, com prazo, prioridade, recorrência e subtarefas. As abas são Todas, Hoje, Próximas, Atrasadas, Sem data e Feitas.
- **Tempo.** Pomodoro, cronômetros, alarmes e um cronômetro na linha de cada tarefa. O relatório mostra o tempo por dia, tarefa, nota e tag.
- **Calendário.** Visões de mês, semana e dia. Eventos são notas, com repetição e lembretes.
- **Busca, tags e grafo.** Busca agrupada por nota, árvore de tags e um grafo de notas, tags e tarefas.
- **Consultas e Bases.** Blocos `query` e `tasks` dentro da nota, e arquivos `.base` como tabela editável.
- **Diagramas.** Um bloco `mermaid` vira diagrama na própria nota, com as cores do tema.
- **Desenhos.** Um quadro no estilo do Excalidraw, com setas presas às formas, que abre e grava os arquivos `.excalidraw` e os do plugin do Obsidian.
- **Notas de áudio.** Grava pelo microfone para dentro da nota e ouve ali mesmo, em qualquer velocidade de 0,75× a 2×. No Windows, grava também uma reunião, com o som do computador. Transforma a gravação em texto no próprio computador.
- **Sincronizar com Git.** O vault num repositório seu, com histórico, diferença por nota e um botão para enviar e receber.
- **Exportar.** Uma nota vira HTML num arquivo único, sem referência à rede, ou PDF.
- **Plugins.** A base é a nota; o resto são dezoito partes que ligam e desligam na hora, em Configurações: Busca, Tags, Backlinks, Estrutura, Links de saída, Diárias e modelos, Grafo, Bases, Mermaid, Quadro, Notas de áudio, Tarefas, Calendário, Tempo por tarefa, Timers, Exportar, Git e Agentes de IA. Suas notas não mudam. Na primeira abertura, você escolhe entre só notas, tudo, ou uma a uma.
- **Plugins da comunidade.** Plugins de outras pessoas, isolados do computador. Cada um diz o que alcança antes de instalar.
- **Linha de comando e `scriba://`.** `scriba open`, `new` e `task add`, e links que abrem notas direto.
- **Agentes de IA.** O servidor MCP, com acesso por vault.
- **Privacidade.** A única conexão que o app faz por conta própria é a consulta de atualizações no GitHub. As notas só saem do computador se você ligar o Git e informar um endereço. O catálogo de plugins da comunidade, também no GitHub, só é consultado depois que você libera esses plugins, e um plugin só acessa os endereços que você aceitou. Um modelo de transcrição só é baixado, do Hugging Face, quando você clica em *Baixar*; o áudio e o texto ficam no seu computador.

<details>
<summary><b>Todos os recursos, em detalhe</b></summary>

- **Notas:** o editor tem Live preview e Leitura. O primeiro título `#` da nota é o título dela e pode ser editado ali mesmo. As propriedades do frontmatter aparecem num bloco editável, e os links `[[...]]` são clicáveis.
- **Navegação:**
  - Uma árvore de arquivos ordenada por nome.
  - Abas.
  - Uma paleta de comandos (`Ctrl+P`), que também abre notas pelo nome.
  - Uma tela inicial que lista os vaults recentes.
- **Painel direito:** Backlinks, Estrutura e Links de saída. Você o abre pela barra de título, e ele volta aberto na sessão seguinte.
- **Busca e tags:** a busca agrupa os resultados por nota, tem filtros e marca os trechos dentro da nota. As tags formam uma árvore ordenada por contagem.
- **Tarefas:** as abas são Todas, Hoje, Próximas, Sem data e Feitas. Próximas separa amanhã, até domingo e depois. As subtarefas ficam sob a tarefa mãe, e a contagem de cada aba inclui as subtarefas.
- **Tempo:**
  - O painel *Timers*, com pomodoro, cronômetros e alarmes.
  - Um cronômetro na linha de cada tarefa.
  - O *Relatório de tempo*, com gráfico por período.
  - Um diálogo que pergunta o que fazer com uma sessão que ficou aberta.
- **Calendário:** visões de mês e de semana com o painel do dia. Os eventos podem se repetir e ter lembretes.
- **Grafo:** mostra notas e tags, com um painel de exibição e cartões de tarefa.
- **Notas diárias e modelos.**
- **Configurações:** uma tela própria com busca, dividida em três grupos.
  - Geral: Aparência (tema claro ou escuro e cor de destaque), Editor e Arquivos.
  - Este vault: Diárias e modelos, Arquivos e links.
  - Aplicativo: Plugins, Atualizações e Atalhos, onde cada atalho pode ser regravado e os conflitos aparecem.
- **Arquivo avulso:** um `.md` fora de um vault abre só com a nota e a árvore da pasta. Não há painel direito nem notas diárias. Abrir um arquivo nunca troca para o último vault usado.

A interface segue o redesenho aprovado da 0.2.0. A 0.2.1 corrige as telas que ainda não estavam iguais ao design.

</details>

## Primeira abertura

Quem abre o Scriba pela primeira vez escolhe com o que começar. Dá para mudar cada parte depois, em *Configurações → Plugins*. Quem atualiza de uma versão anterior não vê a pergunta e continua com tudo que já usava ligado; uma parte nova chega desligada, com a etiqueta “Novo”.

<img alt="Tela Como você quer começar?, com as opções Só notas e Notas, tarefas e tempo, e o link Escolher um a um" src="docs/readme/primeira-abertura.png" width="100%">

## Diagramas

Um bloco de código `mermaid` aparece como diagrama no Live, na Leitura e no HTML ou PDF exportado: fluxograma, sequência, classes, estados, entidade-relacionamento, cronograma e outros tipos do [Mermaid](https://mermaid.js.org/intro/syntax-reference.html). Com o cursor no bloco, o desenho fica embaixo do código e acompanha a digitação. Se o texto tem um erro, uma linha diz onde ele está. Tudo é desenhado no seu computador, sem navegador e sem rede.

<img alt="Nota com um fluxograma e um diagrama de sequência desenhados a partir de blocos mermaid" src="docs/readme/mermaid.png" width="100%">

## Notas de áudio

O comando *Gravar áudio* começa a gravar, e a barra de status mostra o tempo, com pausar e parar. Dá para continuar escrevendo ou trocar de nota. Ao parar, a gravação entra na nota perto de onde o cursor estava, como um arquivo FLAC na pasta de anexos: cerca de 1 MB por minuto de fala. Para gravar com uma tecla só, escolha um atalho em *Configurações → Atalhos*.

Arquivos `flac`, `wav`, `mp3`, `m4a` e `ogg` embutidos com `![[arquivo]]`, sozinhos na linha, ganham um tocador com posição, tempo e velocidade, que não muda o tom da voz. Se o Scriba fechar de repente durante uma gravação, a abertura seguinte oferece recuperar o que foi gravado. Nada sai do seu computador.

<img alt="Nota com dois tocadores de áudio, e a barra de status mostrando uma gravação em andamento" src="docs/readme/audio.png" width="100%">

### Gravar uma reunião

No Windows, o comando *Gravar reunião* grava o microfone e o som do computador ao mesmo tempo: a sua voz e a dos participantes, no Meet ou em qualquer outro programa. Ao parar, entra na nota um arquivo só, `Reunião AAAA-MM-DD HH.mm.flac`. O tocador do Scriba junta os dois lados; em outros programas, você sai no ouvido esquerdo e os participantes, no direito.

- **Use fone.** Com caixas de som, o microfone também ouve os participantes, e as falas deles saem repetidas como suas.
- **Entra tudo o que o computador toca,** também notificações e músicas. Com o Windows sem som, os participantes não são gravados.
- **Outra saída de som.** O Scriba ouve a saída padrão do Windows. Se passar 1 minuto sem som do computador, um aviso oferece *Gravar todas* as saídas, e a gravação continua. Para ouvir sempre todas, ou uma fixa, use *Configurações → Notas de áudio → Som do computador*.
- **Microfone mudo.** Depois de 1 minuto sem nenhum som do microfone, um aviso leva às configurações de som do Windows.
- **Avise quem está na reunião.** O Scriba não avisa ninguém de que está gravando.

### Transcrever

O botão *Transcrever*, no tocador, põe na nota o texto do que foi falado, logo abaixo do áudio. A transcrição roda no seu computador, em outro processo: dá para continuar escrevendo, e Ctrl+Z desfaz. O áudio não é enviado para nenhum lugar.

Na primeira vez, o Scriba pede para escolher e baixar um modelo. Depois disso, funciona sem internet:

| Modelo | Download | Memória, enquanto transcreve | 10 min de áudio | Palavras erradas numa conversa |
|---|---|---|---|---|
| Leve | 335 MB | 700 MB | 1 a 3 min | 13 em 100 |
| Preciso | 1,4 GB | 1,8 GB | 7 a 9 min | 10 em 100 |

Os dois são do [Cohere Transcribe 2](https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf) (Apache-2.0). O modelo, a língua do áudio, entre 14, e a opção de tirar hesitações ficam em *Configurações → Notas de áudio*. O processador precisa ter AVX2, que quase todos têm desde 2013.

Numa reunião gravada pelo Scriba, cada fala vira um parágrafo, com quem falou e a posição no áudio:

```
**Eu** (0:12): Conseguiu olhar o relatório?

**Participante 1** (0:15): Olhei ontem, falta só a parte de custos.

**Participante 2** (0:21): Eu termino essa parte hoje.
```

<img alt="Nota de uma reunião: o tocador com o botão Quem falou e, embaixo, cada fala com o nome e o horário" src="docs/readme/reuniao.png" width="100%">

- **Separar os participantes** usa mais um modelo, de 109 MB ([Nemotron 3 Diarization](https://huggingface.co/handy-computer/Nemotron-3-Diarization-gguf), OpenMDW 1.1). O Scriba pergunta na primeira reunião. São cerca de 300 MB de memória e 1 min a mais por 10 min de áudio, e até 8 vozes. Sem ele, todos saem como "Participantes".
- **Dar nomes.** O botão *Quem falou*, no tocador, toca um trecho de cada voz e troca o nome na transcrição toda. O mesmo nome em duas linhas junta as duas.
- **Corrigir uma fala.** Com o cursor nela, use o comando *Trocar quem falou*. O modelo às vezes erra a pessoa, mais em falas curtas ou quando duas pessoas falam juntas.

<img alt="Nota com duas gravações: a primeira já tem o texto embaixo, e a segunda está sendo transcrita, em 40%" src="docs/readme/transcricao.png" width="100%">

## Desenhos

*Novo desenho* cria um quadro no vault, e *Inserir desenho* cria um e o põe na nota em que você está. As ferramentas, os atalhos e o traço são os do [Excalidraw](https://excalidraw.com): formas, setas que acompanham o que ligam, traço livre, texto, imagens, camadas e grupos.

<img alt="Quadro com um fluxo de lançamento de um site: formas à mão ligadas por setas, a barra de ferramentas no alto e o painel de estilo à esquerda" src="docs/readme/quadro.png" width="100%">

- **Na nota.** `![[desenho.excalidraw]]` mostra o desenho no Live, na Leitura e no HTML ou PDF exportado. Um duplo clique abre o quadro.
- **Ligar a uma nota.** Com o botão direito num elemento, *Ligar a uma nota…* põe um link nele, que conta nos backlinks.
- **Dois formatos.** O desenho novo é `.excalidraw.md`, o mesmo do plugin do Obsidian: por ser uma nota, o texto dele aparece na busca. Um `.excalidraw` do site também abre e é editado.
- **Nada se perde.** O que o Scriba não conhece aparece como uma caixa tracejada e fica igual no arquivo. Abrir sem mexer não muda nenhum byte.
- **Exportar.** PNG, SVG ou `.excalidraw`, no menu da aba.

Ficam de fora a colaboração ao vivo, as bibliotecas de formas e os recursos de IA do Excalidraw. Detalhes em [Spec.md](Spec.md) (D61).

## Sincronizar com Git

O plugin *Git* guarda o histórico do vault num repositório e o mantém igual entre os seus computadores. Ele vem desligado: ligue em *Configurações → Plugins*. Usa o [Git](https://git-scm.com/downloads) 2.38 ou mais novo, instalado no computador, com o acesso que você já configurou nele.

<img alt="Painel do Git com quatro notas alteradas, e ao lado a diferença de uma delas, com as linhas que saíram e entraram" src="docs/readme/git.png" width="100%">

- **Começar.** No painel do Git, *Criar repositório* guarda o histórico só neste computador. *Informar um endereço* liga o vault a um repositório vazio que você criou no GitHub, no GitLab ou no seu servidor. No outro computador, clone o repositório e abra a pasta como vault.
- **Sincronizar agora** guarda as mudanças, recebe as de lá, junta e envia. O Scriba nunca força o envio nem reescreve o histórico. Dá para sincronizar também ao abrir o vault, ou a cada 5, 15, 30 ou 60 minutos.
- **Conflito.** Se as duas cópias mudaram a mesma linha, o Scriba mostra a diferença e pergunta: guardar as duas, ficar com a daqui ou com a de lá. Até você responder, nada muda nas notas.
- **O que sai do computador.** Só com um endereço informado, e só para ele: as notas, os anexos e o que está em `.scriba/` (configuração do vault, favoritos e tempo registrado). As abas abertas e as posições do grafo não vão. Num repositório público, qualquer pessoa lê tudo isso.
- **Vault de outra pessoa.** Um repositório pode mandar o Git executar programas. Num vault que já é um repositório, o Scriba não chama o Git até você autorizar aquele vault.

O Scriba não pede nem guarda senha. Se o acesso for recusado, entre na sua conta pelo Git uma vez e tente de novo. Detalhes em [Spec.md](Spec.md) (D60).

## Plugins da comunidade

Outras pessoas podem escrever plugins para o Scriba: blocos de código que viram conteúdo, comandos, painéis e textos na barra de status. Eles vêm desligados. Para usar, abra *Configurações → Plugins → Comunidade* e escolha *Liberar plugins da comunidade*.

- **Permissões.** Antes de instalar, você vê se o plugin lê ou altera as notas e quais endereços da internet ele acessa. Uma versão nova que pede mais só entra depois que você aceita.
- **Isolamento.** O plugin não vê os arquivos do computador, e quem lê notas não vê as das pastas excluídas. O que ele não pediu é recusado.
- **Desfazer.** Quando um plugin muda uma nota aberta, `Ctrl+Z` desfaz. Nas fechadas, o aviso traz *Desfazer*.
- **Bloqueio.** Um plugin do catálogo que faz mal pode ser bloqueado: ele para de rodar, e o Scriba diz por quê.

Um plugin que lê as notas e usa a internet pode mandá-las para fora. O Scriba avisa antes de instalar; instale só se confia em quem o fez.

O [guia](docs/plugins-da-comunidade.md) mostra como escrever um em Rust.

## Consultas e Bases

Blocos de código `query` (busca) e `tasks` (tarefas) mostram o resultado na nota, no Live e na Leitura. Arquivos `.base` abrem como tabela, com filtros, edição de célula e resumos, e podem ser embutidos numa nota com `![[arquivo.base]]`. O comando *base.new* cria uma base nova. Sem fórmulas por enquanto; cards e lista aparecem como tabela. Detalhes em [Spec.md](Spec.md) (D36 e D50).

## Exportar

O comando *note.export_html* (ou *Exportar* no menu ⋯ do cabeçalho) grava a nota num único arquivo HTML, com o estilo embutido, as imagens dentro do arquivo e sem nenhuma referência à rede. *note.export_pdf* gera o PDF (papel, margem e número de página nas opções do diálogo). O PDF usa um navegador já instalado, sem interface: Edge ou Chrome no Windows, Chromium ou Chrome no Linux. Sem navegador, o Scriba avisa antes de pedir o destino. Comentários `%%` não aparecem, e o frontmatter só entra se você marcar. Nada é gravado no vault sem você escolher o destino. Detalhes em [Spec.md](Spec.md) (D51).

## Linha de comando e links scriba://

```
scriba open <nome ou caminho> [--create] [--vault V]
scriba new <nome> [--content TEXTO] [--vault V]
scriba task add <texto> [--note N] [--due AAAA-MM-DD] [--vault V]
scriba mcp [--vault V]
scriba --help | --version
```

`scriba caminho/da/nota.md` continua abrindo o arquivo; para um arquivo chamado `open`, use `scriba ./open`. Sem `--vault` vale o vault aberto. Saídas: 0 (ok), 1 (erro de execução), 2 (uso errado).

```
scriba open "Projeto Atlas"
scriba://open?vault=Notas&file=Projeto%20Atlas
```

Links `scriba://open`, `new` e `task` exigem `vault=` com o nome de um vault conhecido. `open` de nota existente abre direto; `new` e `task` sempre mostram um diálogo com o vault, a nota e o texto inteiro, e só gravam depois da sua confirmação. A linha de comando, digitada por você, não pergunta. Detalhes em [Spec.md](Spec.md) (D52).

**Aviso:** o esquema `scriba://` é registrado pelo instalador do Windows e pelo `install.sh` no Linux. Quem atualizou pelo atualizador automático não tem o esquema registrado e precisa reinstalar pelo instalador ou rodar o `install.sh`. O zip portátil não registra o esquema.

## Usar com agentes de IA

`scriba mcp` é um servidor MCP (stdio) que deixa um agente buscar, ler e escrever nas suas notas, sem abrir a janela. Com o Scriba aberto, a nota gravada recarrega na hora; se você tinha alterações não salvas nela, o seu texto vai para uma cópia de conflito.

Claude Code, no Windows (instalador):

```
claude mcp add scriba -- "%LocalAppData%\Programs\Scriba\scriba.exe" mcp
```

No Linux:

```
claude mcp add scriba -- ~/.local/bin/scriba mcp
```

Claude Desktop (`claude_desktop_config.json`):

```json
{
  "mcpServers": {
    "scriba": {
      "command": "C:\\Users\\voce\\AppData\\Local\\Programs\\Scriba\\scriba.exe",
      "args": ["mcp"]
    }
  }
}
```

**Ligar o acesso por vault.** Por padrão nenhum vault fica acessível: toda chamada devolve "Acesso de agentes desligado". Em *Configurações*, na seção do vault, escolha *Acesso de agentes*: `read` (buscar e ler) ou `write` (criar, editar, mover e apagar para a lixeira, até 1 MiB por chamada). A escolha fica no `settings.json` global, fora do vault, e o agente não consegue mudá-la. `scriba mcp --vault <nome ou caminho>` fixa um vault. Detalhes em [Spec.md](Spec.md) (D53).

## Requisitos

- Windows 10 ou 11, x64; ou Linux x86_64 com glibc, em X11 ou Wayland, e a ALSA (`libasound.so.2`), que as distribuições de desktop já trazem.
- GPU compatível (DirectX no Windows, Vulkan no Linux).

## Instalar

Os pacotes ficam na página de [releases](https://github.com/LuizFer1/scriba/releases). Cada arquivo vem com a sua assinatura (`.sig`).

### Windows

- **Instalador** (`scriba-<versão>-windows-x64-setup.exe`): instala só para o seu usuário, em `%LocalAppData%\Programs\Scriba`, sem pedir administrador, com atalho no menu Iniciar e desinstalador. A tarefa *Associar arquivos .md* (marcada por padrão) registra o Scriba para `.md` e o item *Abrir no Scriba* no menu de contexto, sem tomar o app padrão à força: escolha-o em *Aplicativos padrão*. No Windows 11 o item aparece em *Mostrar mais opções*.
- **Portátil** (`scriba-<versão>-windows-x64.zip`): extraia onde quiser e abra `scriba.exe`. Para a atualização automática funcionar, a pasta precisa ser gravável por você.

#### O executável não tem certificado de código

O Scriba não é assinado com um certificado de código do Windows. Isso tem duas consequências:

- **SmartScreen:** ao abrir um arquivo baixado, o Windows pode mostrar "O Windows protegeu o computador". Em *Mais informações* há o botão *Executar assim mesmo*. Como a reputação é por arquivo, o aviso pode voltar a cada versão baixada à mão.
- **Smart App Control (Windows 11):** quando está ativo, ele bloqueia programas não assinados e não oferece exceção por aplicativo. Nesse computador o Scriba não vai abrir. Desligar o Smart App Control muda a proteção da máquina inteira: leia a documentação da Microsoft antes de decidir.

### Linux

```sh
tar -xzf scriba-<versão>-linux-x64.tar.gz
./scriba-<versão>-linux-x64/install.sh
```

Instala em `~/.local` (o executável, o arquivo `.desktop` e o ícone). Para remover: `~/.local/share/scriba/uninstall.sh`. O `.desktop` já declara `.md`; para torná-lo o aplicativo padrão, rode `install.sh --set-default` (o `uninstall.sh` restaura o anterior).

**Atualizou sozinho?** O atualizador automático troca só o executável: a associação de `.md` e o `scriba://` não são registrados. Reinstale com o instalador da versão atual (Windows) ou rode o `install.sh` (Linux).

Desinstalar, em qualquer sistema, não apaga as configurações (`%APPDATA%\Scriba` ou `~/.config/scriba`) nem as suas notas.

## Atualizações

O Scriba consulta o GitHub Releases deste repositório ao abrir e a cada 6 horas, baixa a versão nova em segundo plano e mostra um aviso na barra de status. Ela é aplicada quando o aplicativo reinicia. Dá para desligar em *Configurações → Atualizações*, onde também fica *Procurar agora*. É a única conexão que o aplicativo faz sem você pedir. Se o GitHub limitar as consultas ou estiver fora do ar, o Scriba diz quando vai tentar de novo e não insiste antes disso.

### Como uma atualização é conferida

A assinatura é própria (ed25519) e independe do certificado do Windows:

1. A chave pública vai embutida no executável na compilação ([`packaging/update-public-key.txt`](packaging/update-public-key.txt)). O aplicativo só instala atualizações cuja assinatura confere com essa chave.
2. Cada pacote tem um arquivo `.sig` que assina o nome do pacote e o SHA-512 do conteúdo. O pacote só é aberto depois que a assinatura confere.
3. Só entram releases estáveis com versão **maior** que a instalada; pré-lançamentos e versões antigas são ignorados, e a versão escrita dentro do pacote precisa ser a do nome.
4. A assinatura é conferida de novo antes da troca. O executável atual é renomeado, não apagado; se a versão nova não abrir, a anterior volta e aquela versão não é tentada de novo.

A atualização automática troca só o executável. Ícone, atalho e arquivo `.desktop` mudam apenas ao reinstalar, e a lista de programas do Windows continua mostrando a versão instalada pelo instalador.

Para conferir à mão um pacote baixado, com o repositório clonado:

```sh
cargo run -p scriba-core --example scriba-sign -- verify packaging/update-public-key.txt caminho/do/pacote.zip
```

## Compilar a partir do código

A versão do Rust está em [`rust-toolchain.toml`](rust-toolchain.toml); com o [rustup](https://rustup.rs) instalado, `rustup toolchain install` na pasta do projeto a baixa.

**Windows:** instale as ferramentas de build do Visual Studio (carga *Desenvolvimento para desktop com C++*) com o SDK do Windows, e o [CMake](https://cmake.org/download/) no `PATH`. O motor de transcrição é em C++, e a primeira compilação dele leva alguns minutos.

**Linux (Debian/Ubuntu):** `sh packaging/linux/ci-deps.sh` instala os pacotes de sistema.

```sh
cargo run -p scriba-app -- caminho/da/nota.md
cargo test --workspace
```

Antes de enviar mudanças, o CI roda `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` e `cargo test --workspace` no Windows e no Ubuntu.

### Gerar os pacotes

```sh
# Windows: zip portátil e, com o Inno Setup 6 instalado, o instalador
powershell -ExecutionPolicy Bypass -File packaging/windows/package.ps1

# Linux: tarball
sh packaging/linux/package.sh
```

Os arquivos saem em `target/dist/`. Uma tag `v*` compila, assina e publica o release pelo GitHub Actions; como a chave de assinatura é criada está em [packaging/KEYS.md](packaging/KEYS.md).

## Status

O Scriba está na versão 0.2.12, que transcreve reuniões por fala, com quem falou e o horário, e segue em desenvolvimento. A especificação completa, com as decisões tomadas, as fases previstas e os riscos, está em [Spec.md](Spec.md). Para escrever um plugin, veja o [guia da comunidade](docs/plugins-da-comunidade.md) ou o dos [plugins nativos](docs/plugins-oficiais.md). Relatos de erro e pull requests são bem-vindos.

## Licença

Apache-2.0. Veja [LICENSE](LICENSE).

O executável inclui bibliotecas de outros autores, cada uma com a licença dela; a lista está em [Cargo.lock](Cargo.lock). As que são MPL-2.0 ([`cssparser` e `cssparser-macros`](https://github.com/servo/rust-cssparser), [`dtoa-short`](https://github.com/upsuper/dtoa-short), [`option-ext`](https://github.com/soc/option-ext) e os crates do [Symphonia](https://github.com/pdeljanov/Symphonia)) entram sem nenhuma mudança; as versões estão em [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

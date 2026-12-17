# Recomendações do Obsidian para o Scriba

> **Status:** decididas pelo usuário em 2026-12-10, item a item, no artefato [Mapa Obsidian para Scriba](https://claude.ai/artifact/XWuNYokfK9WMssJ7HaA7RA). Ainda não viraram fase no Spec.md nem têm ordem de implementação definida.

Levantamento dos recursos do núcleo do Obsidian (versões 1.9 a 1.14) que o Scriba ainda não tem, descontando o que o Spec já deixou de fora (D7, D21, D22). Esforço é estimativa. Algumas lacunas vieram só de busca no código, sem teste no app: referências a blocos, pasta de anexos, variáveis em "Inserir template" e continuação de listas.

## Resultado

| | Quantidade |
|---|---|
| Aprovadas | 32 |
| Não aprovadas | 3 |
| Total avaliado | 35 |

Duas aprovações tocam decisões já tomadas e pedem atualizar o Spec antes de implementar:

- **Blocos de consulta** reabre o D36, que descartou linguagem de consulta na v1.
- **Cores por tokens** amplia o D21, que descartou temas CSS; a proposta é só um arquivo de cores, sem CSS.

### Aprovadas por prioridade

| Prioridade | Grupo | Recomendação | Esforço |
|---|---|---|---|
| alta | Funcionalidades | [Autocompletar links](#autocompletar) | médio |
| alta | Funcionalidades | [Callouts](#callouts) | médio |
| alta | Funcionalidades | [Realce e comentários](#realce) | pequeno |
| alta | Funcionalidades | [Referências a blocos e seções](#blocos) | médio |
| alta | Funcionalidades | [Painel de Properties](#propriedades) | médio |
| alta | Funcionalidades | [Voltar e avançar](#voltar) | pequeno |
| alta | Funcionalidades | [Prévia ao passar o mouse](#previa) | pequeno |
| alta | Funcionalidades | [Menções sem link](#mencoes) | pequeno |
| alta | Design | [Ribbon](#ribbon) | pequeno |
| alta | Personalização | [Zoom e fonte da interface](#zoom) | pequeno |
| alta | Personalização | [Arquivos e links](#arquivos) | pequeno |
| média | Funcionalidades | [Dobrar títulos e listas](#dobrar) | pequeno |
| média | Funcionalidades | [Extrair e mesclar notas](#extrair) | médio |
| média | Funcionalidades | [Painel de links de saída](#saida) | pequeno |
| média | Funcionalidades | [Bases](#bases) | grande |
| média | Funcionalidades | [Blocos de consulta](#consultas) | médio |
| média | Funcionalidades | [Colar com inteligência](#colar) | pequeno |
| média | Funcionalidades | [Workspaces](#workspaces) | médio |
| média | Funcionalidades | [Abas fixadas](#abas) | pequeno |
| média | Funcionalidades | [Exportar para PDF e HTML](#exportar) | médio |
| média | Funcionalidades | [Linha de comando e links scriba://](#cli) | médio |
| média | Design | [Título dentro da nota](#titulo) | pequeno |
| média | Design | [Cabeçalho do painel](#cabecalho) | pequeno |
| média | Design | [Controles ao passar o mouse](#hover) | pequeno |
| média | Design | [Links sem destino visíveis](#quebrados) | pequeno |
| média | Design | [Paleta com fixados e recentes](#paleta) | pequeno |
| média | Design | [Busca nas configurações](#busca-config) | pequeno |
| média | Design | [Barra de status útil](#status) | pequeno |
| média | Personalização | [Opções do editor](#editor) | pequeno |
| média | Personalização | [Variáveis de template](#templates) | pequeno |
| média | Personalização | [Cores por tokens](#cores) | médio |
| baixa | Personalização | [Ribbon e barra de status configuráveis](#barras) | pequeno |

### Não aprovadas

- **Recuperação de arquivo** (funcionalidades, prioridade alta): O autosave grava por cima. Um trecho apagado sem querer, ou um arquivo estragado por outro programa, não tem volta: a lixeira só guarda arquivos inteiros apagados.
- **Nota única e nota aleatória** (funcionalidades, prioridade média): Dois atalhos baratos: capturar uma ideia sem pensar em nome, e reencontrar notas esquecidas.
- **Grafo: tamanho, setas e forças** (design, prioridade baixa): O grafo já filtra e colore. Falta ler a estrutura: quem é central e para onde os links apontam.

## Detalhe das aprovadas

### Funcionalidades

<a id="autocompletar"></a>
#### Autocompletar links

Prioridade alta · esforço médio (1 a 2 semanas)

Hoje não há sugestão ao digitar [[. Escrever um link exige lembrar o nome exato da nota, e esse é o maior atrito no uso diário.

**Como vai funcionar**

- Ao digitar [[ abre uma lista com as notas do índice, filtrada por busca aproximada, sem diferenciar acentos nem maiúsculas.
- Depois de # a lista mostra os títulos da nota escolhida; depois de ^, os blocos.
- Enter ou Tab inserem o link e fecham os ]]. Esc fecha a lista.
- Um nome que não existe aparece como “Criar…”; a nota nasce no primeiro clique no link.

**Exemplo**

```text
[[Reunião 2026-12-08#Decisões]]
[[Projeto Atlas|o Atlas]]
```

**Onde mexer:** editor/input.rs e editor/surface.rs; a busca aproximada de search/fuzzy.rs já serve o quick switcher.

<a id="callouts"></a>
#### Callouts

Prioridade alta · esforço médio (1 a 2 semanas)

Callouts são comuns em vaults do Obsidian. No Scriba aparecem como citação comum e perdem a cor, o ícone e a opção de recolher.

**Como vai funcionar**

- O parser reconhece > [!tipo] Título na primeira linha de uma citação.
- Os tipos do Obsidian (note, tip, warning, danger, quote, todo e seus apelidos) ganham cor e ícone. Um tipo desconhecido usa o estilo de note.
- Com - depois do tipo o callout nasce recolhido; com + nasce aberto, e os dois podem ser recolhidos com um clique.
- No live preview a marcação reaparece quando o cursor entra no callout.

**Exemplo**

```text
> [!warning]- Atenção
> Renomear fora do Scriba não atualiza os links.
```

**Onde mexer:** scriba-core/src/preview.rs (passe sobre a citação), editor/blocks.rs e editor/render.rs.

<a id="realce"></a>
#### Realce e comentários

Prioridade alta · esforço pequeno (dias)

==Realce== e %%comentários%% aparecem como texto cru. O pulldown-cmark não trata nenhum dos dois, então precisam do mesmo tipo de passe próprio usado para tags e embeds.

**Como vai funcionar**

- ==texto== vira realce em amarelo, com a cor vinda do tema.
- %%texto%% fica esmaecido no live preview e na Fonte, e some no modo Leitura e na exportação.
- Comentários podem ocupar várias linhas, entre um %% de abertura e um de fechamento.
- Proposta: a contagem de palavras ignora comentários.

**Exemplo**

```text
A meta é ==entregar a v0.7 em março==.
%%revisar com a Ana antes de publicar%%
```

**Onde mexer:** scriba-core/src/links/extract.rs, que já separa código e HTML; editor/render.rs.

<a id="blocos"></a>
#### Referências a blocos e seções

Prioridade alta · esforço médio (1 a 2 semanas)

Links para um parágrafo (^id) e embeds de uma seção são o jeito de citar sem copiar. O D23 prevê o passe de block-ids, mas não achei o código.

**Como vai funcionar**

- Um parágrafo terminado em ^id ganha um identificador, que fica oculto no live preview.
- [[nota#^id]] abre a nota no bloco e o destaca por um instante; ![[nota#^id]] e ![[nota#Título]] embutem só aquele trecho.
- O autocompletar depois de ^ lista os blocos e cria o id quando o parágrafo não tem um.
- Renomear a nota também atualiza esses links.

**Exemplo**

```text
Decidimos lançar a v0.7 em março. ^decisao

![[Reunião 2026-12-08#^decisao]]
```

**Onde mexer:** links/extract.rs, links/resolve.rs, links/rename.rs.

<a id="propriedades"></a>
#### Painel de Properties

Prioridade alta · esforço médio (1 a 2 semanas)

Eventos, tarefas, aliases e tags dependem de frontmatter. Editar YAML à mão quebra fácil: um espaço a mais e o evento some do calendário.

**Como vai funcionar**

- Acima da nota, uma linha por propriedade. O tipo de cada chave vale para o vault inteiro e fica em .scriba/.
- Tipos: texto, lista, número, checkbox, data e data-hora, cada um com seu editor (chips para lista, seletor para data).
- Editar no painel reescreve só aquela chave no YAML e mantém a ordem das outras.
- O modo Fonte continua mostrando o YAML cru.

**Exemplo**

```text
---
status: ativo
tags:
  - projeto
  - atlas
prazo: 2026-12-15
publicado: false
horas: 12
---
```

**Onde mexer:** links/frontmatter.rs e time/frontmatter.rs já leem o YAML; o editor seria novo, em workspace/.

<a id="voltar"></a>
#### Voltar e avançar

Prioridade alta · esforço pequeno (dias)

Clicar em links é a ação principal do app, mas não existe voltar. Depois de três cliques, achar o caminho de volta exige o quick switcher.

**Como vai funcionar**

- Cada painel guarda a sua pilha de navegação: nota, cursor e rolagem.
- Alt+← e Alt+→, e os botões laterais do mouse, andam na pilha. Os botões ficam no cabeçalho do painel.
- Abrir uma nota a partir do meio da pilha descarta o que estava à frente, como num navegador.
- Clique longo no botão mostra a lista do histórico.

**Exemplo**

```text
Alt+←   voltar
Alt+→   avançar
```

**Onde mexer:** workspace/panes.rs e workspace/tabs.rs; a sessão salva em settings (PaneSession) pode guardar a pilha.

<a id="previa"></a>
#### Prévia ao passar o mouse

Prioridade alta · esforço pequeno (dias)

É como o Obsidian deixa conferir um link sem trocar de aba nem perder o lugar.

**Como vai funcionar**

- No modo Leitura, parar o mouse sobre um link abre a prévia. No live preview só com Ctrl pressionado, para não atrapalhar a edição.
- A prévia mostra a nota renderizada, rolada até o título ou bloco do link.
- Clicar dentro da prévia abre a nota.
- A mesma prévia vale nos painéis de backlinks, busca e tarefas, e no grafo.

**Exemplo**

```text
Ctrl + mouse sobre [[Projeto Atlas]]
```

**Onde mexer:** workspace/note_view.rs e editor/render.rs; reaproveita o renderizador do modo Leitura.

<a id="mencoes"></a>
#### Menções sem link

Prioridade alta · esforço pequeno (dias)

É o passo seguinte aos backlinks: achar onde a nota é citada pelo nome sem que haja link.

**Como vai funcionar**

- O painel de backlinks ganha a seção “Menções sem link”.
- Ela procura o nome da nota e os aliases no texto do vault, fora de código e de links, sem diferenciar maiúsculas.
- O botão “Vincular” troca o trecho por [[nota]] na nota de origem, mantendo o texto original como apelido quando ele difere.
- Clicar na menção abre a nota de origem naquele trecho.

**Exemplo**

```text
antes:  um artigo útil para o projeto atlas
depois: um artigo útil para o [[Projeto Atlas|projeto atlas]]
```

**Onde mexer:** workspace/views/backlinks.rs; busca em scriba-core/src/search/.

<a id="dobrar"></a>
#### Dobrar títulos e listas

Prioridade média · esforço pequeno (dias)

Notas longas, como atas e diários, ficam difíceis de navegar. O outline ajuda a pular, mas não a esconder.

**Como vai funcionar**

- Uma seta aparece ao passar o mouse à esquerda de títulos e de itens de lista com filhos.
- Recolher um título esconde tudo até o próximo título de nível igual ou maior.
- O estado recolhido fica salvo por nota na sessão, fora do arquivo.
- Comandos na paleta: recolher tudo, expandir tudo, alternar no cursor.

**Exemplo**

```text
Ctrl+Shift+[   recolher tudo (proposta)
Ctrl+Shift+]   expandir tudo (proposta)
```

**Onde mexer:** editor/blocks.rs e editor/surface.rs.

<a id="extrair"></a>
#### Extrair e mesclar notas

Prioridade média · esforço médio (1 a 2 semanas)

Notas crescem e precisam ser quebradas. Hoje isso é recortar, criar a nota, colar e escrever o link à mão.

**Como vai funcionar**

- Selecione um trecho e use “Extrair para nova nota”: o Scriba pede o nome, cria a nota e deixa [[nome]] no lugar.
- Opção de deixar um embed ![[nome]] em vez do link.
- “Mesclar com outra nota” junta a nota atual ao fim de outra, atualiza os links que apontavam para ela e manda a original para a lixeira.
- Na nota de origem, Ctrl+Z traz o trecho de volta.

**Exemplo**

```text
Antes:  parágrafo selecionado em Projeto Atlas
Depois: [[Ideias de onboarding]]
```

**Onde mexer:** workspace/linking.rs e links/rename.rs.

<a id="saida"></a>
#### Painel de links de saída

Prioridade média · esforço pequeno (dias)

O índice já calcula os links de saída (scriba-core/src/links/mod.rs). Só falta a tela.

**Como vai funcionar**

- Painel lateral com os links da nota atual, separados em resolvidos e não resolvidos.
- Clique abre a nota; os não resolvidos têm o botão “Criar”.
- Mostra também nomes de outras notas citados no texto sem link.

**Exemplo**

```text
Links de saída: 3
Não resolvidos: 1  → Plano de marketing
```

**Onde mexer:** Novo painel em workspace/views/, ao lado de backlinks.rs.

<a id="bases"></a>
#### Bases

Prioridade média · esforço grande (várias semanas)

É o recurso novo mais importante do Obsidian: visões tipo banco de dados sobre as propriedades das notas. Combina com tarefas e eventos, que já vivem em frontmatter.

**Como vai funcionar**

- Um arquivo .base, em YAML, define filtros, colunas, ordenação e uma ou mais visões: tabela, cards ou lista.
- Também pode ficar dentro de uma nota, num bloco de código base.
- Editar uma célula grava direto no frontmatter da nota daquela linha.
- Resumos por coluna (soma, média, contagem). Para começar: só tabela e filtros.

**Exemplo**

```text
filters:
  and:
    - file.inFolder("Projetos")
views:
  - type: table
    name: Ativos
    order: [file.name, status, prazo, horas]
```

**Onde mexer:** Módulo novo em scriba-core (consulta sobre o índice); visão nova em views/.

<a id="consultas"></a>
#### Blocos de consulta

Prioridade média · esforço médio (1 a 2 semanas)

O D36 descartou linguagem de consulta na v1, mas vaults que usam o plugin Tasks ou a busca embutida do Obsidian mostram esses blocos como código cru. Pede reabrir o D36 num escopo pequeno.

**Como vai funcionar**

- Blocos query e tasks passam a mostrar o resultado no live preview e na Leitura.
- query usa a sintaxe da busca do Scriba: frase exata, -palavra, tag: e path:.
- tasks aceita um subconjunto: done e not done, due before e after, path includes, group by.
- Uma linha que o Scriba não entende vira aviso dentro do bloco, sem quebrar o resto.

**Exemplo**

```text
```tasks
not done
due before 2026-12-15
group by note
```
```

**Onde mexer:** scriba-core/src/tasks/query.rs e search/query.rs.

<a id="colar"></a>
#### Colar com inteligência

Prioridade média · esforço pequeno (dias)

Colar é frequente e hoje tudo entra cru.

**Como vai funcionar**

- Uma URL colada sobre texto selecionado vira [texto](url).
- Imagem colada ou arrastada vai para a pasta de anexos (D38) e entra como ![[arquivo.png]].
- HTML colado de um navegador vira Markdown; Ctrl+Shift+V cola só o texto.
- Um arquivo arrastado da árvore para o editor vira link.

**Exemplo**

```text
[documentação do GPUI](https://github.com/zed-industries/gpui)
![[Colado 20261210143205.png]]
```

**Onde mexer:** editor/input.rs; não achei a configuração da pasta de anexos em settings/mod.rs.

<a id="workspaces"></a>
#### Workspaces

Prioridade média · esforço médio (1 a 2 semanas)

Escrever, planejar e revisar pedem arrumações diferentes de painéis. A sessão já é salva; falta dar nome a ela e trocar.

**Como vai funcionar**

- “Salvar workspace” guarda abas, divisões, painéis laterais e a nota ativa com um nome.
- Troca pela paleta ou por um menu na barra de status.
- Fica em .scriba/workspaces.json, junto do vault.

**Exemplo**

```text
Workspaces: Escrita · Planejamento · Revisão
```

**Onde mexer:** workspace/mod.rs (VaultSession) e settings/mod.rs.

<a id="abas"></a>
#### Abas fixadas

Prioridade média · esforço pequeno (dias)

Com muitas abas abertas, as importantes se perdem e um Ctrl+W fecha a errada.

**Como vai funcionar**

- Fixar uma aba a leva para a esquerda e a protege de “Fechar outras”.
- Um link clicado numa aba fixada abre em aba nova.
- Proposta para depois: abas empilhadas, que viram faixas lado a lado em vez de encolher.

**Exemplo**

```text
Clique direito na aba → Fixar
```

**Onde mexer:** workspace/tabs.rs.

<a id="exportar"></a>
#### Exportar para PDF e HTML

Prioridade média · esforço médio (1 a 2 semanas)

Mandar uma nota para quem não usa Markdown ainda exige outro programa.

**Como vai funcionar**

- “Exportar para HTML” gera um arquivo único com o estilo e as imagens embutidos.
- “Exportar para PDF” com papel, margens, título e números de página.
- Embeds são expandidos, comentários %% somem e links internos viram texto.
- Não há base para PDF hoje: avaliar um crate de PDF ou gerar a partir do HTML.

**Exemplo**

```text
Roteiro v0.7.pdf
Roteiro v0.7.html
```

**Onde mexer:** Sem ponto de partida no código; o renderizador de Leitura é a base do HTML.

<a id="cli"></a>
#### Linha de comando e links scriba://

Prioridade média · esforço médio (1 a 2 semanas)

O Obsidian ganhou uma CLI na 1.12. A instância única do Scriba já tem o canal entre processos, então dá para receber comandos de scripts, lançadores e atalhos do sistema.

**Como vai funcionar**

- scriba open, scriba new e scriba task add falam com a janela aberta; sem janela, abrem o app.
- Links scriba:// fazem o mesmo a partir do navegador ou de outro app, com confirmação antes de criar ou alterar algo, como o Obsidian 1.13 passou a fazer.
- O esquema scriba:// é registrado pelo instalador e pelo install.sh.

**Exemplo**

```text
scriba open "Projeto Atlas"
scriba://open?vault=Notas&file=Projeto%20Atlas
```

**Onde mexer:** single_instance.rs e main.rs; registro do esquema em packaging/.

### Design

<a id="ribbon"></a>
#### Ribbon

Prioridade alta · esforço pequeno (dias)

Tarefas, Calendário, Grafo, Timers e Relatório hoje só abrem pela paleta ou por atalho. Quem não decorou não acha.

**Como vai funcionar**

- Uma barra vertical fina à esquerda, com um ícone por visão e o nome no tooltip.
- O ícone da visão aberta fica marcado.
- Clique direito na barra esconde e reordena ícones (ver Personalização).

**Exemplo**

```text
Arquivos · Busca · Tarefas · Calendário · Grafo · Timers · Relatório
```

**Onde mexer:** workspace/render.rs e workspace/panels.rs.

<a id="titulo"></a>
#### Título dentro da nota

Prioridade média · esforço pequeno (dias)

O nome do arquivo é o título da nota, mas só aparece na aba e na árvore. Renomear exige menu ou diálogo.

**Como vai funcionar**

- O nome aparece no topo da nota, em tamanho de título, e pode ser editado ali.
- Enter ou sair do campo renomeia o arquivo e atualiza os links, como o Renomear de hoje.
- Caracteres que não valem em nome de arquivo são recusados na hora.
- Pode ser desligado nas configurações.

**Exemplo**

```text
Projetos/Roteiro v0.7.md → Projetos/Roteiro v0.8.md
```

**Onde mexer:** workspace/note_view.rs; reaproveita workspace/dialogs.rs e links/rename.rs.

<a id="cabecalho"></a>
#### Cabeçalho do painel

Prioridade média · esforço pequeno (dias)

Hoje o painel não mostra onde a nota está nem reúne as ações dela num lugar.

**Como vai funcionar**

- Cabeçalho fino em cada painel: voltar e avançar, caminho com pastas clicáveis, troca de modo e menu ⋯.
- O menu reúne renomear, mover, favoritar, mostrar no explorador, copiar caminho e exportar.
- Clicar numa pasta do caminho a revela na árvore.

**Exemplo**

```text
← →  Projetos › Roteiro v0.7      Live   ⋯
```

**Onde mexer:** workspace/panes.rs.

<a id="hover"></a>
#### Controles ao passar o mouse

Prioridade média · esforço pequeno (dias)

A tela fica limpa sem esconder nada: setas de recolher, alças de arrastar e o “Copiar” do código só aparecem onde o mouse está.

**Como vai funcionar**

- Linhas verticais finas ligam itens de lista do mesmo nível.
- Passar o mouse num item mostra a alça e a seta; num bloco de código, o botão Copiar.
- No teclado, os mesmos comandos ficam na paleta.

**Exemplo**

```text
- Fases
    - v0.7
    - v0.8
```

**Onde mexer:** editor/render.rs.

<a id="quebrados"></a>
#### Links sem destino visíveis

Prioridade média · esforço pequeno (dias)

Só o grafo mostra links sem destino. Na nota, um link quebrado parece igual a um que funciona.

**Como vai funcionar**

- Links resolvidos na cor de destaque; os sem destino esmaecidos, com sublinhado tracejado.
- Tooltip: “A nota não existe. Clique para criar.”
- A mesma regra vale no modo Leitura, nos embeds e na prévia.

**Exemplo**

```text
[[Roteiro v0.7]]       resolvido
[[Plano de marketing]] sem destino
```

**Onde mexer:** editor/render.rs; o índice já sabe quais links não resolvem (backlinks.unresolved).

<a id="paleta"></a>
#### Paleta com fixados e recentes

Prioridade média · esforço pequeno (dias)

Os comandos usados toda hora ficam no meio de dezenas de outros.

**Como vai funcionar**

- A paleta vazia mostra primeiro os comandos fixados e depois os recentes.
- Fixar e desafixar pelo ícone da própria linha.
- Ao digitar, a lista volta a ser a busca de sempre.

**Exemplo**

```text
Fixados: Abrir tarefas, Abrir a nota de hoje
Recentes: Abrir calendário, Buscar no vault
```

**Onde mexer:** workspace/palette.rs e commands/mod.rs.

<a id="busca-config"></a>
#### Busca nas configurações

Prioridade média · esforço pequeno (dias)

A página de configurações cresce a cada fase. O Obsidian 1.13 pôs uma busca por nome e descrição.

**Como vai funcionar**

- Um campo no topo filtra por nome e por texto de ajuda, sem diferenciar acentos.
- Seções sem resultado somem e o termo aparece destacado.
- Proposta: procurar no idioma da interface e também em inglês.

**Exemplo**

```text
fonte → Fonte do texto, Fonte do código, Tamanho da fonte
```

**Onde mexer:** settings_page.rs.

<a id="status"></a>
#### Barra de status útil

Prioridade média · esforço pequeno (dias)

A barra já mostra palavras e cursor. Pode reunir também o que hoje exige abrir um painel.

**Como vai funcionar**

- Palavras e caracteres da seleção, quando houver uma.
- Tempo de leitura estimado.
- Timer da tarefa e pomodoro em andamento, clicáveis para pausar.
- Contagem de backlinks; clique abre o painel.

**Exemplo**

```text
3 de 182 palavras · 1 min de leitura · Revisar PR 00:12:40 · 3 backlinks
```

**Onde mexer:** workspace/render.rs.

### Personalização

<a id="zoom"></a>
#### Zoom e fonte da interface

Prioridade alta · esforço pequeno (dias)

Hoje só a fonte do editor muda de tamanho. Em telas 4K, ou para quem enxerga pouco, a interface inteira precisa crescer.

**Como vai funcionar**

- Ctrl+= e Ctrl+− mudam o zoom da janela inteira, de 50% a 200%; Ctrl+0 volta a 100%.
- Tamanho da fonte da interface separado do editor.
- Uma fonte própria para a interface, como já existe para texto e código.

**Exemplo**

```text
Ctrl+=  aumentar
Ctrl+−  diminuir
Ctrl+0  tamanho original
```

**Onde mexer:** theme/mod.rs e settings/mod.rs.

<a id="editor"></a>
#### Opções do editor

Prioridade média · esforço pequeno (dias)

Hábitos de escrita variam; estas são as opções que editores Markdown costumam oferecer. Algumas podem já existir em parte no editor: conferir antes.

**Como vai funcionar**

- Números de linha no modo Fonte.
- Fechar automaticamente parênteses, colchetes, chaves, crases e aspas.
- Enter numa lista continua a lista; Enter num item vazio sai dela.
- Tab ou espaços, e o tamanho do recuo.
- Modo padrão das abas novas, e Properties visíveis, ocultas ou como fonte.

**Exemplo**

```text
- [ ] primeira tarefa⏎
- [ ] 
```

**Onde mexer:** editor/input.rs e settings/mod.rs.

<a id="arquivos"></a>
#### Arquivos e links

Prioridade alta · esforço pequeno (dias)

Decidem como o Scriba escreve nos arquivos de um vault que também é aberto no Obsidian. Precisam bater com o que o vault já usa.

**Como vai funcionar**

- Formato do link novo: caminho mais curto, relativo à nota ou absoluto no vault.
- Usar [[wikilink]] ou [texto](link.md).
- Onde vai o anexo colado: raiz, pasta fixa, pasta da nota ou subpasta dela.
- Pastas excluídas da busca, do grafo, do quick switcher e das tarefas.
- Ordem da árvore: nome, modificação ou criação.

**Exemplo**

```text
.scriba/settings.json
{ "linkFormat": "shortest", "attachments": "Anexos/" }
```

**Onde mexer:** Configuração do vault em .scriba/; links/resolve.rs e workspace/file_tree.rs.

<a id="templates"></a>
#### Variáveis de template

Prioridade média · esforço pequeno (dias)

Só achei variáveis no código da nota diária (daily.rs). “Inserir template” provavelmente não as aplica; vale conferir.

**Como vai funcionar**

- {{title}}: nome da nota.
- {{date}} e {{time}}: data e hora no formato configurado; {{date:DD/MM/YYYY}} aceita formato próprio.
- Os mesmos tokens da nota diária: YYYY, MM, DD, HH, mm, ss.
- Proposta: {{cursor}} marca onde o cursor fica depois de inserir.

**Exemplo**

```text
# {{title}}
Criada em {{date:DD/MM/YYYY}} às {{time}}
```

**Onde mexer:** workspace/daily.rs (já formata datas) e o comando de inserir template.

<a id="cores"></a>
#### Cores por tokens

Prioridade média · esforço médio (1 a 2 semanas)

O D21 descarta temas CSS. Um arquivo de cores dá boa parte do efeito sem abrir a porta dos snippets.

**Como vai funcionar**

- theme.json na pasta de configuração, com fundo, texto, destaque, títulos, realce e as cores dos callouts.
- Um conjunto para o claro e outro para o escuro; o que faltar usa o padrão.
- O app relê o arquivo quando ele muda.
- O comando “Abrir pasta de configurações”, que já existe, leva até ele.

**Exemplo**

```text
{ "light": { "accent": "#1b4ed8", "highlight": "#fff1a1" } }
```

**Onde mexer:** theme/mod.rs.

<a id="barras"></a>
#### Ribbon e barra de status configuráveis

Prioridade baixa · esforço pequeno (dias)

Cada pessoa usa um pedaço do Scriba, e o resto vira ruído.

**Como vai funcionar**

- Escolher quais ícones aparecem na ribbon e em que ordem.
- Escolher quais itens aparecem na barra de status.
- Fica na configuração global do usuário.

**Exemplo**

```text
"ribbon": ["files","tasks","calendar"],
"statusBar": ["words","timer"]
```

**Onde mexer:** settings/mod.rs.

## Fontes

- [Ajuda do Obsidian: Bases](https://obsidian.md/help/bases)
- [Changelog 1.9.0](https://obsidian.md/changelog/2025-05-21-desktop-v1.9.0)
- [Changelog 1.10.0](https://obsidian.md/changelog/2025-10-01-desktop-v1.10.0/)
- [Changelog 1.12 (linha de comando)](https://obsidian.md/changelog/2026-02-10-desktop-v1.12.1/)
- [Changelog 1.13.0 (busca nas configurações)](https://obsidian.md/ru/changelog/2026-05-28-desktop-v1.13.0/)

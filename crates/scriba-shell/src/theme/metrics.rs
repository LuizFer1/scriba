//! Medidas do casco e escala de espaçamento e cantos (em px lógicos, antes do zoom).

pub const RAIL_WIDTH: f32 = 48.;
pub const RAIL_ICON_SIZE: f32 = 20.;
pub const RAIL_BAR_WIDTH: f32 = 3.;
pub const RAIL_BAR_HEIGHT: f32 = 24.;
pub const RAIL_BAR_RADIUS: f32 = 2.;
/// Caixa do botão do trilho.
pub const RAIL_BUTTON: f32 = 36.;
/// Ponto de "vista aberta em outra aba" e de "atualização pronta".
pub const RAIL_DOT: f32 = 5.;
pub const UPDATE_DOT: f32 = 8.;

/// Botões de ícone da barra de título e dos cabeçalhos.
pub const ICON_BUTTON: f32 = 28.;
/// Botões menores, da barra de abas.
pub const SMALL_ICON_BUTTON: f32 = 26.;
/// O campo "Abrir nota ou executar comando" da barra de título.
pub const COMMAND_FIELD_WIDTH: f32 = 420.;
pub const COMMAND_FIELD_HEIGHT: f32 = 26.;
/// Os botões da janela (minimizar, maximizar, fechar), no Windows.
pub const WINDOW_BUTTON_WIDTH: f32 = 46.;
/// Uma tecla desenhada.
pub const KEYCAP_SIZE: f32 = 22.;
/// Entre teclas de um mesmo atalho, entre as teclas e o rótulo, e entre os
/// itens de um rodapé de atalhos.
pub const KEYCAP_GAP: f32 = 3.;
pub const KEY_HINT_GAP: f32 = 6.;
pub const KEY_HINTS_GAP: f32 = 18.;
/// A faixa de atalhos ao pé das vistas: altura e recuo (32 px nas tarefas,
/// 24 px no calendário e no grafo).
pub const HINTS_BAR: f32 = 36.;
pub const HINTS_BAR_INSET: f32 = 24.;
pub const TASK_HINTS_INSET: f32 = 32.;
/// Nessa faixa o desenho põe as teclas 2 px mais baixas que o centro dado
/// pelo GPUI, com o texto onde está.
pub const FOOTER_KEYS_DROP: f32 = 2.;
/// Um segmento do controle segmentado (modo da nota, abas do painel direito).
pub const SEGMENT_HEIGHT: f32 = 22.;
pub const SEGMENT_TEXT: f32 = 13.;
pub const SEGMENT_PADDING: f32 = 12.;
pub const SEGMENT_PADDING_TIGHT: f32 = 7.;
/// Canto da caixa; o do segmento é 2 px menor, por causa da folga.
pub const SEGMENT_RADIUS: f32 = 7.;
/// O interruptor: trilho e botão.
pub const SWITCH_WIDTH: f32 = 38.;
pub const SWITCH_HEIGHT: f32 = 22.;
pub const SWITCH_KNOB: f32 = 16.;
/// Largura máxima de uma aba.
pub const TAB_MAX_WIDTH: f32 = 240.;

/// Sem o divisor de 1 px, que completa os 280 px do canvas.
pub const SIDEBAR_WIDTH: f32 = 279.;
pub const SIDEBAR_MIN: f32 = 220.;
pub const SIDEBAR_MAX: f32 = 400.;

pub const RIGHT_PANEL_WIDTH: f32 = 300.;
pub const RIGHT_PANEL_MIN: f32 = 240.;
pub const RIGHT_PANEL_MAX: f32 = 400.;
/// Janela a partir da qual o painel direito abre sozinho, até o usuário escolher.
pub const RIGHT_PANEL_AUTO_WIDTH: f32 = 1600.;

pub const TREE_ROW_HEIGHT: f32 = 30.;
/// Árvore de arquivos: recuo por nível, folga à esquerda, caixa da seta,
/// espaço até o ícone e o ícone.
pub const TREE_INDENT: f32 = 16.;
pub const TREE_PADDING: f32 = 10.;
pub const TREE_CHEVRON: f32 = 13.;
pub const TREE_ICON_GAP: f32 = 7.;
pub const TREE_ICON: f32 = 15.;
/// Modo avulso: o ícone da pasta e de "Arquivo avulso", e voltar e avançar
/// no cabeçalho da nota (botão e ícone).
pub const STANDALONE_ICON: f32 = 14.;
pub const STANDALONE_NAV: f32 = 24.;
pub const STANDALONE_NAV_ICON: f32 = 15.;
/// O seletor de modo da nota no avulso: segmento e texto (24 px por fora).
pub const STANDALONE_SEGMENT: f32 = 18.;
pub const STANDALONE_SEGMENT_TEXT: f32 = 12.;
/// A seta entre as partes do caminho no cabeçalho da nota.
pub const CRUMB_CHEVRON: f32 = 12.;
/// Estrutura da nota: folga à esquerda e recuo por nível de título.
pub const OUTLINE_PADDING: f32 = 12.;
pub const OUTLINE_INDENT: f32 = 14.;
/// Texto das linhas da árvore e das abas.
pub const TREE_TEXT: f32 = 14.;
pub const TASK_ROW_HEIGHT: f32 = 40.;
pub const HOUR_HEIGHT: f32 = 56.;
/// Calendário: o cabeçalho e o botão "Hoje", a linha dos dias da semana, a
/// linha do número do dia, um item da célula, o ponto do evento, a caixa da
/// tarefa e o círculo de hoje.
pub const CAL_HEADER: f32 = 60.;
pub const CAL_TODAY_BUTTON: f32 = 30.;
pub const CAL_WEEKDAYS: f32 = 32.;
pub const CAL_DAY_ROW: f32 = 26.;
pub const CAL_ITEM: f32 = 22.;
pub const CAL_DOT: f32 = 7.;
pub const CAL_CHECK: f32 = 12.;
pub const CAL_TODAY: f32 = 26.;
/// A coluna das horas, o cabeçalho das colunas, a faixa de dia inteiro e o
/// ponto da hora atual.
pub const CAL_GUTTER: f32 = 64.;
pub const CAL_COLUMN_HEAD: f32 = 48.;
pub const CAL_ALL_DAY: f32 = 60.;
pub const CAL_NOW_DOT: f32 = 10.;
/// O painel do dia: largura, a coluna da hora, a linha de evento e a de tarefa.
pub const CAL_PANEL: f32 = 320.;
pub const CAL_PANEL_TIME: f32 = 44.;
pub const CAL_PANEL_EVENT: f32 = 40.;
pub const CAL_PANEL_TASK: f32 = 36.;
/// Diálogo de evento: largura, distância do topo, cabeçalho, campos, a hora,
/// o segmento da repetição, o passo de "A cada" (caixa, botão, valor) e a
/// etiqueta de lembrete.
pub const EVENT_DIALOG_WIDTH: f32 = 520.;
pub const EVENT_DIALOG_TOP: f32 = 150.;
/// Diálogo da sessão sem encerrar e o círculo das escolhas.
pub const UNFINISHED_DIALOG_WIDTH: f32 = 560.;
pub const UNFINISHED_DIALOG_TOP: f32 = 190.;
pub const UNFINISHED_RADIO: f32 = 16.;
/// A pergunta antes de desligar um plugin.
pub const QUESTION_WIDTH: f32 = 420.;
/// Com três botões, ou com algo entre o texto e eles.
pub const QUESTION_WIDE: f32 = 570.;
pub const QUESTION_RADIUS: f32 = 10.;
/// Diálogo de alarme novo: largura, cabeçalho, raio e o campo da hora.
pub const ALARM_DIALOG_WIDTH: f32 = 360.;
pub const ALARM_DIALOG_HEADER: f32 = 48.;
pub const ALARM_DIALOG_RADIUS: f32 = 10.;
pub const ALARM_TIME_FIELD: f32 = 96.;
/// O ícone da linha de erro sob um campo.
pub const FIELD_ERROR_ICON: f32 = 13.;
pub const DIALOG_HEADER: f32 = 52.;
pub const DIALOG_FIELD: f32 = 36.;
pub const DIALOG_TIME_FIELD: f32 = 84.;
pub const DIALOG_SEGMENT: f32 = 28.;
pub const STEPPER_HEIGHT: f32 = 32.;
pub const STEPPER_BUTTON: f32 = 30.;
pub const STEPPER_VALUE: f32 = 72.;
pub const REMINDER_CHIP: f32 = 24.;

/// O grafo: a barra de 52 px com o segmento de 24, campos de 32 (busca e
/// filtros), o painel de 300 px a 16 px da borda com linhas de 34 ("Cor por"
/// com 38, legenda com 28), o controle de zoom de 34 e o cartão de tarefa.
pub const GRAPH_TOOLBAR: f32 = 52.;
pub const GRAPH_SEGMENT: f32 = 24.;
pub const GRAPH_FIELD: f32 = 32.;
pub const GRAPH_SEARCH: f32 = 240.;
pub const GRAPH_FILTER: f32 = 150.;
pub const GRAPH_INSET: f32 = 16.;
pub const GRAPH_PANEL: f32 = 300.;
pub const GRAPH_PANEL_ROW: f32 = 34.;
pub const GRAPH_COLOR_ROW: f32 = 38.;
pub const GRAPH_LEGEND_ROW: f32 = 28.;
pub const GRAPH_LEGEND_MARK: f32 = 22.;
pub const GRAPH_CORNER: f32 = 34.;
pub const GRAPH_ZOOM_VALUE: f32 = 48.;
/// A barra de zoom do quadro (canvas `Quadro`) e o ponto da grade.
pub const DRAW_BAR_BUTTON: f32 = 30.;
pub const DRAW_BAR_ICON: f32 = 16.;
pub const DRAW_BAR_PADDING: f32 = 3.;
pub const DRAW_ZOOM_VALUE: f32 = 46.;
pub const DRAW_GRID_DOT: f32 = 2.;
/// O diálogo de exportar o desenho: a largura, a altura da prévia e a linha.
pub const DRAW_EXPORT_WIDTH: f32 = 520.;
pub const DRAW_EXPORT_PREVIEW: f32 = 212.;
pub const DRAW_EXPORT_ROW: f32 = 40.;
/// A barra de ferramentas: do alto do quadro, os botões, o espaço entre eles e
/// o risco que separa os grupos.
pub const DRAW_TOOLS_TOP: f32 = 12.;
pub const DRAW_TOOLS_PADDING: f32 = 4.;
pub const DRAW_TOOLS_GAP: f32 = 2.;
pub const DRAW_TOOL_BUTTON: f32 = 32.;
pub const DRAW_TOOL_ICON: f32 = 17.;
pub const DRAW_TOOLS_RULE: f32 = 20.;
/// O painel de estilo do quadro (canvas `Quadro`): de onde começa, a folga
/// para a barra de zoom, a largura, as amostras de cor e os botões.
pub const DRAW_PANEL_TOP: f32 = 66.;
pub const DRAW_PANEL_BOTTOM: f32 = 60.;
pub const DRAW_PANEL_WIDTH: f32 = 216.;
pub const DRAW_PANEL_GAP: f32 = 14.;
pub const DRAW_LABEL_LINE: f32 = 18.;
pub const DRAW_SWATCH: f32 = 24.;
pub const DRAW_SWATCH_PLUS: f32 = 13.;
/// O anel da cor de agora: quanto se afasta dela e a grossura.
pub const DRAW_SWATCH_RING: [f32; 2] = [3.5, 1.5];
pub const DRAW_FONT_SAMPLE: f32 = 15.;
pub const DRAW_OPTION_HEIGHT: f32 = 30.;
pub const DRAW_OPTION_WIDTH: f32 = 34.;
pub const DRAW_OPACITY_VALUE: f32 = 26.;
/// As alças da escolha no quadro: o lado e o canto das quadradas.
pub const DRAW_HANDLE: f32 = 10.;
pub const DRAW_HANDLE_RADIUS: f32 = 2.;
/// Onde uma seta vai prender: a grossura do contorno, e o raio e a borda do
/// círculo na ponta dela.
pub const DRAW_TIE: [f32; 3] = [2., 5., 1.5];
/// O botão do link de um elemento do quadro.
pub const DRAW_LINK: f32 = 22.;
/// O cartão de tarefa, em pixels a 100%: tamanho, caixa e folga até "Espera por".
pub const GRAPH_CARD: [f32; 2] = [220., 56.];
pub const GRAPH_CARD_CHECK: f32 = 17.;
pub const GRAPH_CARD_PADDING: f32 = 14.;
pub const GRAPH_CARD_TEXT: f32 = 15.;
pub const GRAPH_WAITING_GAP: f32 = 30.;
/// Altura da dica de um nó, para saber se ela cabe acima dele.
pub const GRAPH_TOOLTIP: f32 = 68.;
/// Altura da linha do rótulo em destaque de um nó (13 px).
pub const GRAPH_LABEL_LINE: f32 = 18.;
/// Distância entre colunas e linhas dos cartões no arranjo inicial.
pub const GRAPH_COLUMN: f32 = 360.;
pub const GRAPH_ROW: f32 = 100.;

/// O texto do editor no canvas. As medidas da nota abaixo valem para ele e
/// acompanham o tamanho que o usuário escolher.
pub const CANVAS_TEXT: f32 = 17.;
/// A altura de linha da interface no canvas, onde nada a muda.
pub const CANVAS_LINE_HEIGHT: f32 = 1.4;
/// Título (H1 e título no alto da nota) e H2.
pub const TITLE_TEXT: f32 = 30.;
pub const H2_TEXT: f32 = 24.;
/// Espaço sob o título no alto da nota e sob um título no corpo.
pub const TITLE_BOTTOM: f32 = 14.;
pub const HEADING_BOTTOM: f32 = 6.;
/// O cursor de texto, na cor de destaque.
pub const CARET_WIDTH: f32 = 2.;
/// As ocorrências de uma busca do vault na nota: contorno e raio dele.
pub const FOUND_RING: f32 = 1.;
pub const FOUND_RADIUS: f32 = 3.;
/// Bordas tracejadas, como as do navegador para 1 px: traço e vão.
pub const DASH: f32 = 3.;
pub const DASH_GAP: f32 = 2.;
/// Propriedades da nota: coluna da chave, altura da linha e da etiqueta,
/// texto das etiquetas e do cabeçalho, texto das chaves e o ícone do tipo.
pub const PROPERTY_KEY_COLUMN: f32 = 156.;
pub const PROPERTY_ROW: f32 = 34.;
pub const PROPERTY_CHIP: f32 = 24.;
pub const PROPERTY_SMALL_TEXT: f32 = 13.;
pub const PROPERTY_KEY_TEXT: f32 = 15.;
pub const PROPERTY_ICON: f32 = 15.;
pub const PROPERTY_ICON_GAP: f32 = 8.;

/// Coluna do bloco "nenhuma nota aberta".
pub const EMPTY_COLUMN_WIDTH: f32 = 520.;
/// Largura máxima da lista de tarefas, centrada no painel.
pub const LIST_MAX_WIDTH: f32 = 1120.;
/// Colunas fixas da linha de tarefa: nota, prazo, tempo (total e sessão) e ações.
pub const NOTE_COLUMN: f32 = 230.;
pub const DUE_COLUMN: f32 = 92.;
pub const TASK_TIME_COLUMN: f32 = 170.;
pub const TASK_ACTIONS_COLUMN: f32 = 110.;
/// A dica de 30 px do botão de cronômetro, com a tecla em caixa.
pub const TASK_TOOLTIP_HEIGHT: f32 = 30.;
/// Título de grupo da lista de tarefas, com a folga de cima.
pub const TASK_GROUP_HEIGHT: f32 = 34.;
pub const TASK_GROUP_TOP: f32 = 10.;
/// Caixa de marcar das linhas de tarefa e o recuo de uma subtarefa.
pub const TASK_CHECKBOX: f32 = 17.;
pub const TASK_INDENT: f32 = 28.;
/// Botão pequeno das linhas (cronômetro, datas).
pub const ROW_BUTTON: f32 = 26.;
/// Campos de busca e de tag do cabeçalho de tarefas.
pub const TASK_SEARCH_WIDTH: f32 = 260.;
pub const TASK_TAG_WIDTH: f32 = 180.;
/// Cabeçalho das vistas (tarefas, relatório, calendário): título, folga de
/// baixo e a aba de filtro com a contagem em pílula.
pub const VIEW_TITLE: f32 = 20.;
/// A linha do título tem a altura do segmentado do canvas.
pub const VIEW_TITLE_ROW: f32 = 30.;
pub const VIEW_HEADER_BOTTOM: f32 = 14.;
pub const VIEW_TAB_HEIGHT: f32 = 32.;
pub const PILL_HEIGHT: f32 = 18.;
pub const PILL_MIN_WIDTH: f32 = 20.;
pub const TEXT_CAPTION: f32 = 12.;
/// O estado vazio da lista de tarefas: coluna, distância do topo e a caixa do ícone.
pub const TASK_EMPTY_WIDTH: f32 = 600.;
/// Relatório: folga sob o cabeçalho, o total grande, a distância entre os
/// números do resumo e o bloco sem registro.
pub const REPORT_HEADER_BOTTOM: f32 = 18.;
pub const REPORT_TOTAL: f32 = 34.;
pub const REPORT_STAT_GAP: f32 = 56.;
pub const REPORT_EMPTY_TOP: f32 = 110.;
/// O gráfico: altura, largura da barra e a coluna do eixo.
pub const CHART_HEIGHT: f32 = 240.;
/// Altura reservada ao tooltip no topo do gráfico (o canvas o põe a 196 de 240).
pub const CHART_TOOLTIP: f32 = 44.;
pub const CHART_BAR: f32 = 40.;
pub const CHART_AXIS: f32 = 44.;
/// O cartão dos dias: largura, linha, rótulo, barra e tempo.
pub const DAYS_CARD: f32 = 400.;
pub const DAY_ROW: f32 = 34.;
pub const DAY_LABEL: f32 = 62.;
pub const DAY_BAR: f32 = 10.;
pub const DAY_TIME: f32 = 64.;
/// A barra de proporção das quebras.
pub const SHARE_BAR: f32 = 8.;
pub const TASK_EMPTY_TOP: f32 = 52.;
pub const TASK_EMPTY_ICON_BOX: f32 = 40.;
/// Estado vazio dos painéis: folga em volta, caixa do ícone e o ícone.
pub const EMPTY_PADDING_Y: f32 = 28.;
pub const EMPTY_ICON_BOX: f32 = 36.;
pub const EMPTY_ICON: f32 = 18.;
/// O bloco "nenhuma nota aberta": distância do topo, linhas de ação e de nota recente.
pub const EMPTY_COLUMN_TOP: f32 = 150.;
pub const EMPTY_ACTION_ROW: f32 = 40.;
pub const RECENT_ROW: f32 = 36.;

/// Escala de texto do canvas, em px antes do zoom.
pub const TEXT_SMALL: f32 = 13.;
pub const TEXT_BODY: f32 = 14.;
pub const TEXT_LARGE: f32 = 15.;
pub const TEXT_TITLE: f32 = 22.;
/// Altura de linha dos trechos citados (busca, backlinks, estados vazios).
pub const SNIPPET_LINE_HEIGHT: f32 = 1.5;

/// Botão de ação dos estados vazios.
pub const BUTTON_HEIGHT: f32 = 32.;
/// Campo de busca e de filtro dos painéis.
pub const FIELD_HEIGHT: f32 = 34.;
/// Linhas dos painéis: tag ou título de grupo, e nota dentro de uma tag.
pub const PANEL_ROW: f32 = 30.;
pub const PANEL_SUBROW: f32 = 28.;
/// Etiqueta de um filtro reconhecido na busca.
pub const CHIP_HEIGHT: f32 = 24.;
/// Recuo dos trechos da busca sob o nome da nota.
pub const SNIPPET_INDENT: f32 = 34.;
/// Coluna do exemplo em "Como refinar".
pub const SYNTAX_COLUMN: f32 = 108.;
/// Recuo das notas sob uma tag.
pub const TAG_NOTE_INDENT: f32 = 44.;

/// O painel Timers: título de seção, o tempo grande do pomodoro, a barra, o
/// recuo do cartão, o botão principal e os campos, os botões do alarme, a
/// linha de contagem e os botões dela, o campo de minutos, a linha e o valor
/// das durações e a caixa do ícone do estado vazio.
pub const TIMER_SECTION: f32 = 38.;
pub const TIMER_CLOCK: f32 = 44.;
pub const TIMER_PROGRESS: f32 = 4.;
pub const TIMER_CARD_PADDING: f32 = 14.;
pub const TIMER_BUTTON: f32 = 30.;
pub const TIMER_ALARM_BUTTON: f32 = 28.;
pub const TIMER_ROW: f32 = 36.;
pub const TIMER_SMALL_BUTTON: f32 = 24.;
pub const TIMER_MINUTES_FIELD: f32 = 56.;
pub const TIMER_FIELD_ROW: f32 = 30.;
pub const TIMER_STEP_VALUE: f32 = 28.;
pub const TIMER_EMPTY_ICON: f32 = 32.;

/// O aviso de alarme na janela: largura, distância da borda direita e da
/// barra de status, espaço entre avisos e o ícone.
pub const NOTICE_WIDTH: f32 = 440.;
/// Os avisos que passam, no canto da janela.
pub const CARD_WIDTH: f32 = 470.;
pub const CARD_LIFT: f32 = 24.;
pub const NOTICE_INSET: f32 = 24.;
pub const NOTICE_LIFT: f32 = 20.;
pub const NOTICE_GAP: f32 = 12.;
pub const NOTICE_ICON: f32 = 18.;
pub const NOTICE_PADDING_X: f32 = 14.;
pub const NOTICE_LINE_HEIGHT: f32 = 1.45;
pub const NOTICE_BUTTON: f32 = 28.;

/// Altura da barra de status.
pub const STATUS_BAR_HEIGHT: f32 = 28.;
/// Os indicadores de tempo da barra: o ícone, o botão de pausar ou parar e a
/// etiqueta do que pede atenção ("1 alarme", "Sessão sem encerrar").
pub const STATUS_ICON: f32 = 14.;
pub const STATUS_BUTTON: f32 = 20.;
pub const STATUS_CHIP: f32 = 22.;

/// Largura da paleta; a janela estreita a limita por `max_w`.
pub const PALETTE_WIDTH: f32 = 680.;
/// Paleta: distância do topo da janela, campo (altura, texto, linha que dá o
/// cursor de 22 px e recuo do texto de ajuda após o cursor), recuo do campo,
/// dos títulos e do rodapé, altura máxima da lista, linha de comando, de nota e
/// o rodapé.
pub const PALETTE_TOP: f32 = 110.;
pub const PALETTE_FIELD: f32 = 56.;
pub const PALETTE_FIELD_TEXT: f32 = 17.;
pub const PALETTE_FIELD_LINE: f32 = 26.;
pub const PALETTE_PLACEHOLDER: f32 = 7.;
pub const PALETTE_INSET: f32 = 18.;
pub const PALETTE_LIST_MAX: f32 = 566.;
pub const PALETTE_ROW: f32 = 38.;
pub const PALETTE_NOTE_ROW: f32 = 40.;
/// Altura de linha do nome em cada linha da lista e da área do comando: com
/// elas o GPUI, que arredonda a posição da caixa centrada, põe o nome na linha
/// de base da área e da pasta, como o desenho.
pub const PALETTE_NAME_LINE: f32 = 20.;
pub const PALETTE_AREA_LINE: f32 = 17.;
/// O ícone da nota: o traço do kit, mais grosso que o do desenho, pede um
/// ponto a menos para a mesma tinta.
pub const PALETTE_NOTE_ICON: f32 = 14.;
pub const PALETTE_FOOTER: f32 = 40.;
/// Folga mínima entre a paleta e a borda da janela.
pub const PALETTE_MARGIN: f32 = 32.;
/// Boas-vindas: distância do topo, espaço entre as colunas, as duas colunas,
/// o logo, o título, o botão principal, a linha de vault recente e o recuo dela.
pub const WELCOME_TOP: f32 = 210.;
pub const WELCOME_GAP: f32 = 96.;
pub const WELCOME_INTRO_WIDTH: f32 = 400.;
pub const WELCOME_RECENT_WIDTH: f32 = 480.;
pub const WELCOME_LOGO: f32 = 56.;
pub const WELCOME_TITLE: f32 = 36.;
pub const WELCOME_BUTTON: f32 = 40.;
/// Margem acima do botão: os 14 px do desenho e os 2 px que a descrição perde
/// quando o GPUI arredonda as linhas de 25,5 px.
pub const WELCOME_BUTTON_TOP: f32 = 16.;
pub const WELCOME_RECENT_ROW: f32 = 56.;
pub const WELCOME_RECENT_INSET: f32 = 14.;

/// A primeira abertura: a coluna, a distância do topo, a pergunta (texto e
/// linha), a frase sob ela e o espaço até os cartões.
pub const FIRST_RUN_WIDTH: f32 = 1040.;
pub const FIRST_RUN_TOP: f32 = 96.;
pub const FIRST_RUN_TITLE: f32 = 28.;
pub const FIRST_RUN_TITLE_LINE: f32 = 34.;
pub const FIRST_RUN_TEXT: f32 = 16.;
pub const FIRST_RUN_CARDS_TOP: f32 = 36.;
/// Os cartões de escolha: o canto, a largura abaixo da qual ficam um sob o
/// outro (como as colunas da tela de um a um), o botão de escolha, o espaço
/// até os textos, a folga de cima e as entrelinhas do nome e da lista.
pub const CHOICE_RADIUS: f32 = 10.;
pub const CHOICE_MIN: f32 = 440.;
pub const CHOICE_RADIO: f32 = 18.;
pub const CHOICE_GAP: f32 = 14.;
pub const CHOICE_PADDING_TOP: f32 = 18.;
pub const CHOICE_TITLE_LINE: f32 = 20.;
pub const CHOICE_LIST_LINE_HEIGHT: f32 = 1.55;
/// A miniatura de um cartão: altura, o trilho (largura, caixa, ícone e canto),
/// a árvore, o painel do dia, a folga entre linhas, a linha e o título da
/// nota, e no painel o texto, a folga de cada linha e a caixa da tarefa.
pub const MINIATURE_HEIGHT: f32 = 216.;
pub const MINIATURE_STRIP: f32 = 32.;
pub const MINIATURE_ICON_BOX: f32 = 22.;
pub const MINIATURE_ICON: f32 = 13.;
pub const MINIATURE_ICON_RADIUS: f32 = 5.;
pub const MINIATURE_TREE: f32 = 96.;
pub const MINIATURE_PANEL: f32 = 176.;
pub const MINIATURE_GAP: f32 = 9.;
pub const MINIATURE_LINE: f32 = 6.;
pub const MINIATURE_HEADING: f32 = 10.;
pub const MINIATURE_TEXT: f32 = 11.;
pub const MINIATURE_ROW_GAP: f32 = 7.;
pub const MINIATURE_CHECK: f32 = 10.;
pub const MINIATURE_CHECK_RADIUS: f32 = 3.;

/// A coluna das configurações: rótulo e controle ficam dentro dela, junto ao menu.
pub const SETTINGS_COLUMN: f32 = 720.;
/// O mínimo dela e da coluna da direita; com menos que isso, uma fica sob a outra.
pub const SETTINGS_COLUMN_MIN: f32 = 420.;
pub const SETTINGS_ASIDE_MIN: f32 = 280.;
/// O menu das configurações (com o divisor), a folga dele e a linha de cada página.
pub const SETTINGS_MENU: f32 = 248.;
pub const SETTINGS_MENU_ITEM: f32 = 34.;
/// A página: folga em volta, espaço até a coluna da direita e a altura em que
/// ela começa (a do primeiro título de seção).
pub const SETTINGS_PAGE_Y: f32 = 32.;
pub const SETTINGS_PAGE_X: f32 = 48.;
/// Abaixo desta largura (a da vista, não a da janela), o menu vai para o topo,
/// só com ícones, a busca tem este mínimo e a margem da página encolhe.
pub const SETTINGS_NARROW: f32 = 720.;
pub const SETTINGS_STRIP_SEARCH: f32 = 160.;
pub const SETTINGS_ASIDE_GAP: f32 = 56.;
pub const SETTINGS_ASIDE_TOP: f32 = 58.;
/// Linha de um cartão de opções e linha de um cartão de resumo.
pub const SETTINGS_ROW: f32 = 60.;
pub const SETTINGS_SUMMARY_ROW: f32 = 44.;
/// Seletores (fonte e idioma) e campos de pasta.
pub const SETTINGS_SELECT: f32 = 240.;
/// A margem acima do título de uma seção com um texto que a explica.
pub const SETTINGS_EXPLAINED_TOP: f32 = 28.;
pub const SETTINGS_SELECT_WIDE: f32 = 260.;
pub const SETTINGS_FIELD: f32 = 300.;
/// A altura dos controles das linhas (seletor, passo, campo, botão).
pub const SETTINGS_CONTROL: f32 = 32.;
/// Plugins: a linha de cada um (altura, folga entre as partes, ícone e as
/// entrelinhas do nome e do resumo) e o campo do filtro.
pub const PLUGIN_ROW: f32 = 52.;
pub const PLUGIN_ROW_GAP: f32 = 14.;
pub const PLUGIN_ROW_ICON: f32 = 18.;
pub const PLUGIN_NAME_LINE: f32 = 20.;
pub const PLUGIN_SUMMARY_LINE: f32 = 18.;
pub const PLUGINS_FILTER: f32 = 220.;
pub const PLUGINS_FILTER_MIN: f32 = 160.;
/// A linha do título de uma página das configurações.
pub const SETTINGS_TITLE_LINE: f32 = 34.;
/// A etiqueta "precisa de" da linha.
pub const PLUGIN_BADGE: f32 = 20.;
/// A etiqueta "Novo", ao lado do nome: altura e margem dos lados.
pub const PLUGIN_NEW: f32 = 18.;
pub const PLUGIN_NEW_PADDING: f32 = 7.;
/// O cartão do plugin escolhido: onde começa, o quadro do ícone, os ícones e a
/// entrelinha de "Se você desligar".
pub const PLUGINS_ASIDE_TOP: f32 = 50.;
pub const PLUGIN_ICON_BOX: f32 = 40.;
pub const PLUGIN_ICON: f32 = 20.;
pub const PLUGIN_BRINGS_ICON: f32 = 16.;
pub const PLUGIN_OFF_LINE_HEIGHT: f32 = 1.55;
/// A etiqueta de código no meio de um texto: folga dos lados e entrelinha.
pub const CODE_LABEL_PAD: f32 = 5.;
pub const CODE_LABEL_LINE: f32 = 1.15;
/// Do alto da coluna ao aviso de um arquivo de plugin desligado.
pub const DISABLED_FILE_TOP: f32 = 18.;
/// Aparência: miniatura do tema, o rádio, a amostra de cor e a vaga dela, e a prévia.
pub const THEME_THUMB: f32 = 104.;
/// As janelas em miniatura dos cartões de tema: linhas, título, folgas da
/// barra lateral e o anel do botão de escolha.
pub const MINI_BAR: f32 = 4.;
pub const MINI_TITLE: f32 = 6.;
pub const MINI_SIDE_GAP: f32 = 5.;
pub const MINI_SIDE_PAD: f32 = 7.;
pub const RADIO_RING: f32 = 5.;
pub const FINE_BORDER: f32 = 1.5;
/// A prévia de Aparência: linhas, título, item ativo, folgas, as duas
/// etiquetas e o botão.
pub const PREVIEW_BAR: f32 = 5.;
pub const PREVIEW_TITLE: f32 = 8.;
pub const PREVIEW_SIDE_GAP: f32 = 9.;
pub const PREVIEW_ROW: f32 = 20.;
pub const PREVIEW_PAD_X: f32 = 22.;
pub const PREVIEW_CHIP: f32 = 18.;
pub const PREVIEW_CHIP_WIDE: f32 = 64.;
pub const PREVIEW_CHIP_NARROW: f32 = 48.;
pub const PREVIEW_BUTTON: (f32, f32) = (96., 26.);
/// Na prévia do Editor, o texto da tarefa sobe um pouco em relação à caixa.
pub const PREVIEW_TASK_LIFT: f32 = 3.;
/// "Onde a cor aparece": folga entre as amostras, a faixa e o item selecionado.
pub const USAGE_GAP: f32 = 18.;
pub const USAGE_PAD_Y: f32 = 14.;
pub const USAGE_ITEM: f32 = 30.;
pub const USAGE_ITEM_GAP: f32 = 7.;
/// A folga lateral dos botões de texto das configurações.
pub const SETTINGS_BUTTON_PAD: f32 = 14.;
pub const THEME_RADIO: f32 = 16.;
pub const ACCENT_SWATCH: f32 = 32.;
/// O anel em volta da cor escolhida, fora do círculo.
pub const ACCENT_RING: f32 = 4.;
pub const ACCENT_SLOT: f32 = 76.;
pub const APPEARANCE_PREVIEW: f32 = 220.;
/// A amostra de campo em foco em "Onde a cor aparece".
pub const FOCUS_SAMPLE: f32 = 170.;
/// Atualizações: a caixa do ícone e o botão principal do cartão de estado.
pub const UPDATE_ICON_BOX: f32 = 40.;
pub const UPDATE_BUTTON: f32 = 36.;
/// Atalhos: a busca, a linha da tabela (a com aviso de conflito é mais alta),
/// os botões da linha, o campo de captura, o segmento do filtro, o espaço
/// entre as colunas e o respiro acima do nome de cada grupo.
pub const KEYBOARD_SEARCH: f32 = 360.;
pub const KEYBOARD_ROW: f32 = 40.;
pub const KEYBOARD_CONFLICT_ROW: f32 = 64.;
pub const KEYBOARD_BUTTON: f32 = 26.;
pub const KEYBOARD_CAPTURE: f32 = 28.;
pub const KEYBOARD_FILTER_SEGMENT: f32 = 28.;
pub const KEYBOARD_COLUMN_GAP: f32 = 48.;
/// Com menos que isso para cada uma, a segunda coluna vai para baixo.
pub const KEYBOARD_COLUMN_MIN: f32 = 300.;
pub const KEYBOARD_GROUP_TOP: f32 = 18.;
/// Texto de ajuda das linhas de opção.
pub const HELP_LINE_HEIGHT: f32 = 1.45;
/// As etiquetas de código em linha ("YYYY", "DD"), justas como no canvas.
pub const CHIP_LINE_HEIGHT: f32 = 1.2;
/// O título de um cartão de estado.
pub const TEXT_HEADING: f32 = 17.;

/// Diagramas: até quanto um mais largo que o texto encolhe antes de rolar, o
/// último desenho bom sob um erro, o texto e o ícone da linha de erro, o trecho
/// destacado nela (0,93 do texto, com 1 px em cima e 5 px dos lados) e o texto
/// dos avisos de vazio e de espera.
pub const DIAGRAM_MIN_SCALE: f32 = 0.6;
pub const DIAGRAM_STALE_OPACITY: f32 = 0.4;
pub const DIAGRAM_ERROR_TEXT: f32 = 13.;
pub const DIAGRAM_ERROR_ICON: f32 = 15.;
pub const DIAGRAM_EXCERPT_TEXT: f32 = 12.;
pub const DIAGRAM_EXCERPT_LINE: f32 = 1.;
pub const DIAGRAM_EXCERPT_PADDING: f32 = 5.;
pub const DIAGRAM_NOTE_TEXT: f32 = 14.;
/// A barra de um diagrama que rola, e o espaço dela com os 10 px de margem.
pub const DIAGRAM_BAR: f32 = 6.;
pub const DIAGRAM_SCROLL_SPACE: f32 = 16.;

/// Notas de áudio: o cartão do tocador (folgas, espaço entre as partes e entre o
/// nome e a barra), o botão redondo e o ícone dele, o nome e o tempo, a barra
/// (a faixa que recebe o clique, a trilha e a bolinha), o botão e o menu da
/// velocidade, e o aviso de arquivo que não toca.
pub const AUDIO_PADDING_X: f32 = 12.;
pub const AUDIO_PADDING_Y: f32 = 10.;
pub const AUDIO_GAP: f32 = 12.;
pub const AUDIO_ROW_GAP: f32 = 2.;
pub const AUDIO_PLAY: f32 = 32.;
pub const AUDIO_PLAY_ICON: f32 = 15.;
/// Com menos que isto entre os botões, o tocador quebra a linha.
pub const AUDIO_MIDDLE: f32 = 120.;
pub const AUDIO_NAME_GAP: f32 = 8.;
pub const AUDIO_NAME_TEXT: f32 = 14.;
pub const AUDIO_TIME_TEXT: f32 = 13.;
pub const AUDIO_BAR_HIT: f32 = 14.;
pub const AUDIO_BAR: f32 = 4.;
pub const AUDIO_KNOB: f32 = 10.;
pub const AUDIO_SPEED_HEIGHT: f32 = 26.;
pub const AUDIO_SPEED_PADDING: f32 = 8.;
pub const AUDIO_SPEED_RADIUS: f32 = 5.;
pub const AUDIO_SPEED_MENU: f32 = 132.;
pub const AUDIO_NOTICE_PADDING: f32 = 12.;
pub const AUDIO_NOTICE_ICON: f32 = 16.;
/// A entrelinha da interface, que o editor não deve impor ao tocador.
pub const AUDIO_LINE_HEIGHT: f32 = 1.4;

/// Transcrição: numa coluna mais estreita que esta o botão fica só com o ícone;
/// a folga dele e o espaço até o ícone; o rodapé do tocador, com os botões.
pub const TRANSCRIBE_NARROW: f32 = 440.;
pub const TRANSCRIBE_PADDING: f32 = 9.;
pub const TRANSCRIBE_ICON: f32 = 14.;
pub const TRANSCRIBE_FOOTER: f32 = 38.;
/// Com uma linha de botões, soma a altura do rodapé; com duas, é o respiro.
pub const TRANSCRIBE_FOOTER_Y: f32 = 5.5;
pub const TRANSCRIBE_FOOTER_ICON: f32 = 15.;
pub const TRANSCRIBE_BUTTON: f32 = 26.;
/// Uma barra de progresso, e o mínimo dela ao lado do texto.
pub const PROGRESS_BAR: f32 = 4.;
pub const PROGRESS_MIN: f32 = 60.;
/// A linha de um modelo: as folgas, a coluna dos botões, cada medida dele e o
/// ícone de pronto; na pergunta, a linha tem 12 px em cima e embaixo.
pub const MODEL_ROW_Y: f32 = 14.;
pub const MODEL_ACTIONS: f32 = 146.;
pub const MODEL_STAT: f32 = 88.;
pub const MODEL_BUTTON: f32 = 28.;
pub const MODEL_NAME_LINE: f32 = 20.;

/// Quem fala numa reunião: em "Quem falou", o botão de ouvir, a coluna das falas,
/// a altura das nove linhas e o que o diálogo tem além delas; na troca de uma
/// fala, cada opção.
pub const SPEAKER_PLAY: f32 = 28.;
pub const SPEAKER_PLAY_ICON: f32 = 13.;
pub const SPEAKER_COUNT: f32 = 116.;
pub const SPEAKERS_HEIGHT: f32 = 477.;
pub const SPEAKERS_REST: f32 = 190.;
pub const SPEAKER_ROW: f32 = 40.;
pub const SPEAKER_ROW_Y: f32 = 9.;

/// A gravação na barra de status: o ponto, os botões e as barrinhas de nível.
pub const RECORD_DOT: f32 = 8.;
pub const RECORD_NOTE_WIDTH: f32 = 320.;
pub const RECORD_BUTTON: f32 = 22.;
pub const RECORD_LEVEL_WIDTH: f32 = 3.;
pub const RECORD_LEVEL_GAP: f32 = 2.;
pub const RECORD_LEVEL_HEIGHTS: [f32; 5] = [4., 6., 8., 10., 12.];

/// O conteúdo de um plugin da comunidade.
pub const PROBLEM_ICON: f32 = 16.;
pub const PROBLEM_PADDING: f32 = 14.;
pub const PROBLEM_BUTTON: f32 = 28.;
/// Uma linha de lista ou de tabela de um plugin.
pub const PART_ROW: f32 = 30.;
pub const PART_FIELD: f32 = 240.;
pub const PART_CHECK: f32 = 16.;

/// O canvas mede em px; os passos do kit são em rem, de 15 px aqui.
pub const SPACE_0P5: f32 = 2.;
#[allow(dead_code)]
pub const SPACE_1: f32 = 4.;
pub const SPACE_1P5: f32 = 6.;
#[allow(dead_code)]
pub const SPACE_2: f32 = 8.;
#[allow(dead_code)]
pub const SPACE_2P5: f32 = 10.;
#[allow(dead_code)]
pub const SPACE_3: f32 = 12.;
#[allow(dead_code)]
pub const SPACE_4: f32 = 16.;
pub const SPACE_5: f32 = 20.;
#[allow(dead_code)]
pub const SPACE_6: f32 = 24.;
#[allow(dead_code)]
pub const SPACE_8: f32 = 32.;
#[allow(dead_code)]
pub const SPACE_12: f32 = 48.;

pub const RADIUS_SM: f32 = 4.;
#[allow(dead_code)]
pub const RADIUS_MD: f32 = 6.;
pub const RADIUS_LG: f32 = 8.;
pub const RADIUS_XL: f32 = 12.;

/// Menor texto da interface: 12 px no rem padrão, acompanha o zoom.
pub trait TextCaption: gpui_kit::Styled + Sized {
    fn text_caption(self) -> Self {
        self.text_size(gpui_kit::rems(0.8))
    }
}

impl<T: gpui_kit::Styled> TextCaption for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{div, rems};

    #[test]
    fn caption_is_12px_at_default_rem() {
        assert_eq!(rems(0.8).to_pixels(gpui_kit::px(15.)), gpui_kit::px(12.));
        let _ = div().text_caption();
    }
}

//! Vaults e eventos de demonstração das cenas do exemplo `views`.

use std::path::Path;

use jiff::{SignedDuration, ToSpan as _, Zoned};
use scriba_features::time::Stamp;
use scriba_features::time::timelog::{Kind, RunningSession, Session, append_session, save_running};

/// Um vault com tarefas em volta de hoje e algumas semanas de registro.
pub fn demo_vault(root: &Path) -> std::io::Result<()> {
    if root.join("Casa.md").exists() {
        return Ok(());
    }
    std::fs::create_dir_all(root.join("Trabalho"))?;
    let today = Zoned::now().date();
    let day = |offset: i64| {
        today
            .checked_add(offset.days())
            .unwrap_or(today)
            .to_string()
    };
    std::fs::write(
        root.join("Casa.md"),
        format!(
            "# Casa\n\n- [ ] Pagar a conta de luz [due:: {}] [priority:: high] #financas\n\
             - [ ] Regar as plantas [due:: {}] [repeat:: every 3 days]\n\
             - [ ] Marcar revisão do carro [scheduled:: {}]\n\
             - [ ] Organizar as fotos da viagem\n\
             - [x] Trocar a lâmpada da sala [completion:: {}]\n",
            day(-2),
            day(0),
            day(5),
            day(-1),
        ),
    )?;
    std::fs::write(
        root.join("Trabalho").join("Relatório trimestral.md"),
        format!(
            "# Relatório\n\n- [ ] Levantar os números de vendas [id:: vendas] [due:: {}] [priority:: highest] #docs\n\
             - [ ] Escrever a análise [id:: analise] [dependsOn:: vendas] [due:: {}] #docs\n\
             - [ ] Revisar com a equipe [dependsOn:: analise] [start:: {}]\n",
            day(0),
            day(3),
            day(4),
        ),
    )?;
    std::fs::create_dir_all(root.join("Projetos"))?;
    std::fs::write(
        root.join("Projetos").join("Lançamento.md"),
        format!(
            "# Lançamento\n\n- [ ] Site [due:: {}]\n  - [ ] Página inicial\n  - [ ] Página de preços\n\
             - [ ] Publicar o anúncio [start:: {}] [due:: {}]\n",
            day(1),
            day(-3),
            day(9),
        ),
    )?;
    let now = Zoned::now();
    for (back, hours, task, note) in [
        (1, 2.5, "vendas", "Trabalho/Relatório trimestral.md"),
        (2, 1.0, "analise", "Trabalho/Relatório trimestral.md"),
        (3, 0.75, "casa", "Casa.md"),
        (8, 4.0, "vendas", "Trabalho/Relatório trimestral.md"),
        (15, 3.0, "analise", "Trabalho/Relatório trimestral.md"),
        (23, 5.5, "vendas", "Trabalho/Relatório trimestral.md"),
        (37, 2.0, "casa", "Casa.md"),
        (51, 6.0, "vendas", "Trabalho/Relatório trimestral.md"),
        (70, 3.5, "analise", "Trabalho/Relatório trimestral.md"),
    ] {
        let start = now
            .checked_sub(SignedDuration::from_hours(24 * back))
            .unwrap_or_else(|_| now.clone());
        let end = start
            .checked_add(SignedDuration::from_secs((hours * 3600.0) as i64))
            .unwrap_or_else(|_| start.clone());
        let mut session = Session::new(Stamp::from_zoned(&start), Stamp::from_zoned(&end));
        session.task = Some(task.into());
        session.note = Some(note.into());
        session.kind = Kind::Stopwatch;
        append_session(root, &session).map_err(std::io::Error::other)?;
    }
    Ok(())
}

/// Notas ligadas entre si e tarefas com dependências, para o grafo.
pub fn demo_graph(root: &Path) -> std::io::Result<()> {
    if root.join("Índice.md").exists() {
        return Ok(());
    }
    let topics = [
        (
            "Estudos",
            "Rust",
            ["Posse", "Empréstimos", "Traços", "Async", "Macros"],
        ),
        (
            "Estudos",
            "Redes",
            ["TCP", "DNS", "HTTP", "TLS", "Roteamento"],
        ),
        (
            "Projetos",
            "Casa nova",
            ["Planta", "Orçamento", "Fornecedores", "Pintura", "Mudança"],
        ),
        (
            "Projetos",
            "Scriba",
            ["Editor", "Grafo", "Calendário", "Tarefas", "Sincronia"],
        ),
        (
            "Pessoal",
            "Viagem",
            ["Roteiro", "Passagens", "Hotel", "Mala", "Seguro"],
        ),
    ];
    let mut index = String::from(
        "# Índice

",
    );
    for (t, (folder, hub, leaves)) in topics.iter().enumerate() {
        std::fs::create_dir_all(root.join(folder))?;
        index.push_str(&format!(
            "- [[{hub}]]
"
        ));
        let mut body = format!(
            "# {hub}

#mapa

"
        );
        for (i, leaf) in leaves.iter().enumerate() {
            body.push_str(&format!(
                "- [[{leaf}]]
"
            ));
            let next = leaves[(i + 1) % leaves.len()];
            let mut note = format!(
                "# {leaf}

"
            );
            if i % 2 == 0 {
                note.push_str(&format!(
                    "Ver [[{next}]].
"
                ));
            }
            if i == 3 {
                // Ponte para outro assunto, e uma nota que não existe.
                note.push_str(&format!(
                    "[[{}]] e [[Ideias soltas]]
",
                    topics[(t + 1) % topics.len()].1
                ));
            }
            std::fs::write(root.join(folder).join(format!("{leaf}.md")), note)?;
        }
        std::fs::write(root.join(folder).join(format!("{hub}.md")), body)?;
    }
    std::fs::write(root.join("Índice.md"), index)?;
    std::fs::write(
        root.join("Rascunho.md"),
        "sem ligações
",
    )?;
    std::fs::write(
        root.join("Projetos").join("Lançamento.md"),
        concat!(
            "# Lançamento\n\n",
            "- [ ] Publicar [dependsOn:: rev, site]\n",
            "- [ ] Revisar texto [id:: rev] [dependsOn:: draft]\n",
            "- [x] Escrever rascunho [id:: draft]\n",
            "- [ ] Site [id:: site]\n",
            "  - [ ] Página inicial\n",
            "  - [ ] Página de preços\n",
            "- [ ] Ovo [id:: ovo] [dependsOn:: galinha]\n",
            "- [ ] Galinha [id:: galinha] [dependsOn:: ovo]\n",
        ),
    )
}

/// Eventos em volta de hoje, com sobreposição, dia inteiro e repetição.
pub fn demo_events(root: &Path) -> std::io::Result<()> {
    let folder = root.join("Eventos");
    if folder.join("Planejamento da semana.md").exists() {
        return Ok(());
    }
    std::fs::create_dir_all(&folder)?;
    let today = Zoned::now().date();
    let day = |offset: i64| today.checked_add(offset.days()).unwrap_or(today);
    let monday = day(-i64::from(today.weekday().to_monday_zero_offset()));
    let write = |name: &str, header: String| {
        std::fs::write(
            folder.join(format!("{name}.md")),
            format!(
                "---
type: event
{header}
---
"
            ),
        )
    };
    write(
        "Planejamento da semana",
        format!(
            "start: {monday}T09:00
end: {monday}T10:00
repeat: weekly"
        ),
    )?;
    write(
        "Revisão do sprint",
        format!(
            "start: {today}T10:00
end: {today}T11:30"
        ),
    )?;
    write(
        "Ligação com o cliente",
        format!(
            "start: {today}T10:30
end: {today}T11:00"
        ),
    )?;
    write(
        "Dentista",
        format!(
            "start: {}T14:00
end: {}T15:30",
            day(1),
            day(1)
        ),
    )?;
    write(
        "Viagem a Curitiba",
        format!(
            "start: {}
end: {}",
            day(2),
            day(4)
        ),
    )?;
    write(
        "Aula de natação",
        format!(
            "start: {}T07:30
end: {}T08:30
repeat: every 2 days",
            day(-6),
            day(-6)
        ),
    )
}

/// Uma contagem de tempo que ficou aberta, como depois de uma queda.
pub fn left_running(root: &Path) -> std::io::Result<()> {
    let start = Zoned::now()
        .checked_sub(SignedDuration::from_hours(3))
        .unwrap_or_else(|_| Zoned::now());
    let alive = start
        .checked_add(SignedDuration::from_mins(50))
        .unwrap_or_else(|_| start.clone());
    let mut running = RunningSession::start(Stamp::from_zoned(&start), Some("vendas".into()));
    running.last_alive = Stamp::from_zoned(&alive);
    running.note = Some("Trabalho/Relatório trimestral.md".into());
    save_running(root, &running).map_err(std::io::Error::other)
}

/// Um alarme para o minuto atual, que vence assim que o vault é lido.
pub fn due_alarm(root: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root.join("Eventos"))?;
    let at = Zoned::now().strftime("%Y-%m-%d %H:%M").to_string();
    std::fs::write(
        root.join("Eventos").join("Tomar o remédio.md"),
        format!("---\ntype: alarm\nstart: {at}\n---\n"),
    )
}

/// Um alarme diário que venceu nos três últimos dias com o Scriba fechado:
/// aparece como perdido, com a contagem dos anteriores.
pub fn missed_alarm(root: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root.join("Eventos"))?;
    let start = Zoned::now()
        .date()
        .checked_sub(3.days())
        .unwrap_or(Zoned::now().date());
    std::fs::write(
        root.join("Eventos").join("Ligar para o dentista.md"),
        format!("---\ntype: alarm\nstart: {start}T07:00\nrepeat: every day\n---\n"),
    )
}

/// Projetos com status, prazo e horas, notas com blocos `query` e `tasks` e
/// uma base com a visão Ativos, para as cenas de consulta e de bases.
pub fn demo_queries(root: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root.join("Projetos"))?;
    for (name, status, due, hours, task) in [
        (
            "Casa nova",
            "ativo",
            "2027-02-10",
            40,
            "Contratar o pedreiro",
        ),
        (
            "Site do ateliê",
            "ativo",
            "2027-01-15",
            25,
            "Escolher a paleta",
        ),
        ("Horta", "pausado", "2027-03-01", 8, "Comprar as sementes"),
        (
            "Curso de violão",
            "concluído",
            "2026-11-30",
            60,
            "Gravar a peça final",
        ),
    ] {
        std::fs::write(
            root.join("Projetos").join(format!("{name}.md")),
            format!(
                "---\nstatus: {status}\ndue: {due}\nhours: {hours}\n---\n\n# {name}\n\n\
                 Projeto de exemplo #projeto\n\n- [ ] {task}\n",
            ),
        )?;
    }
    std::fs::write(
        root.join("Projetos.base"),
        "filters:\n  and:\n    - 'file.inFolder(\"Projetos\")'\n\
         views:\n  - type: table\n    name: Ativos\n    filters:\n      and:\n        \
         - 'status == \"ativo\"'\n    order:\n      - file.name\n      - status\n      \
         - due\n      - hours\n    sort:\n      - property: due\n        direction: ASC\n    \
         summaries:\n      hours: Sum\n      due: Min\n",
    )?;
    std::fs::write(
        root.join("Painel.md"),
        "# Painel\n\n## Projetos\n\n```query\ntag:#projeto\n```\n\n## Pendências\n\n\
         ```tasks\nnot done\n```\n",
    )?;
    std::fs::write(
        root.join("Resumo.md"),
        "# Resumo\n\nOs projetos em andamento:\n\n![[Projetos.base]]\n",
    )
}

const FLOW: &str = "flowchart LR\n  A([Rascunho]) --> B[Revisão]\n  B --> C{Aprovado?}\n  \
     C -- sim --> D([Publicado])\n  C -- não --> B\n";

/// Notas com diagramas: a do canvas, um de cada tipo, os estados do bloco e um
/// bloco no fim da nota, para o roteiro digitar nele.
pub fn demo_diagrams(root: &Path) -> std::io::Result<()> {
    let block = |body: &str| format!("```mermaid\n{body}```\n");
    std::fs::create_dir_all(root.join("Projetos"))?;
    let talk = "sequenceDiagram\n  Autor->>Revisor: envia o texto\n  \
         Revisor->>Autor: pede ajustes\n  Autor->>Revisor: reenvia\n  \
         participant Site\n  Revisor->>Site: publica\n";
    std::fs::write(
        root.join("Projetos").join("Publicação.md"),
        format!(
            "# Publicação\n\nO caminho de um texto, do rascunho até o site.\n\n## Etapas\n\n{}\n\
             ## Quem faz o quê\n\n{}\nA segunda revisão só acontece se houver pedido de ajuste.\n",
            block(FLOW),
            block(talk),
        ),
    )?;
    let kinds = [
        "classDiagram\n  class Nota {\n    +String título\n    +salvar()\n  }\n  \
         Nota \"1\" ..> \"*\" Tarefa : contém\n",
        "stateDiagram-v2\n  [*] --> Aberta\n  Aberta --> EmAndamento : começar\n  \
         EmAndamento --> Concluída\n  Concluída --> [*]\n",
        "erDiagram\n  VAULT ||--o{ NOTA : contém\n  NOTA {\n    string titulo\n    \
         date criada\n  }\n",
        "gantt\n  title Lançamento\n  dateFormat YYYY-MM-DD\n  axisFormat %d/%m\n  \
         section Texto\n  Rascunho :done, 2026-12-14, 5d\n  Revisão :active, 2026-12-19, 4d\n  \
         section Site\n  Publicação :2026-12-23, 2d\n",
        "pie title Tempo\n  \"Escrita\" : 45\n  \"Revisão\" : 30\n  \"Edição\" : 25\n",
        "mindmap\n  root((Scriba))\n    Notas\n      Links\n    Tarefas\n",
    ];
    let blocks: Vec<String> = kinds.iter().map(|body| block(body)).collect();
    std::fs::write(
        root.join("Tipos.md"),
        format!("# Tipos\n\n{}", blocks.join("\n")),
    )?;
    let wide: String = (1..14)
        .map(|at| format!("  E{at}[Etapa {at}] --> E{}[Etapa {}]\n", at + 1, at + 1))
        .collect();
    std::fs::write(
        root.join("Estados.md"),
        format!(
            "# Estados\n\nMais largo que o texto:\n\n{}\nTipo desconhecido:\n\n{}\n\
             Erro de escrita:\n\n{}\nVazio:\n\n{}\nFim.\n",
            block(&format!("flowchart LR\n{wide}")),
            block("fluxo LR\n  A --> B\n"),
            block(&FLOW.replace("Aprovado?}", "Aprovado?")),
            block(""),
        ),
    )?;
    std::fs::write(
        root.join("Digitando.md"),
        format!(
            "# Digitando\n\n{}",
            block("flowchart LR\n  A([Rascunho]) --> B[Revisão]\n  B --> C{Aprovado?}\n")
        ),
    )
}

//! Vaults e eventos de demonstração das cenas do exemplo `views`.

use std::path::Path;

use jiff::{SignedDuration, ToSpan as _, Zoned};
use scriba_core::time::Stamp;
use scriba_core::time::timelog::{Kind, RunningSession, Session, append_session, save_running};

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

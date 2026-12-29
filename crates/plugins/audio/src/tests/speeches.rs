//! As falas de uma reunião, lidas do texto da nota e com os nomes trocados.

use std::time::Duration;

use crate::speeches::{clean, opening, rename, speech_at, speeches, voices};

const NOTE: &str = "# Reunião

**Pauta** (rascunho): custos

![[a.flac]]

**Eu** (0:12): Conseguiu olhar?

**Participante 1** (0:15): Olhei ontem, falta só a parte de custos.

Uma anotação minha.
![[quadro.png]]

**Participante 2** (59:59): Eu termino.

**Participante 1** (1:02:15): Certo.

![[b.flac]]

**Participante 1** (1:10:00): De outra reunião.
";

fn below(embed: &str) -> usize {
    NOTE.find(embed).unwrap() + embed.len()
}

/// O texto com `names` trocados nas falas de `a.flac`.
fn renamed(names: &[(&str, &str)]) -> String {
    let found = speeches(NOTE, below("![[a.flac]]"));
    let owned = |(old, new): &(&str, &str)| ((*old).to_owned(), (*new).to_owned());
    let names: Vec<_> = names.iter().map(owned).collect();
    let mut text = NOTE.to_owned();
    for (range, name) in rename(NOTE, &found, &names).into_iter().rev() {
        text.replace_range(range, &name);
    }
    text
}

#[test]
fn the_speeches_of_an_audio_are_known_by_their_shape() {
    let found = speeches(NOTE, below("![[a.flac]]"));
    let read: Vec<_> = found
        .iter()
        .map(|one| {
            (
                &NOTE[one.name.clone()],
                one.at.as_secs(),
                &NOTE[one.said.clone()],
            )
        })
        .collect();
    let first = "Olhei ontem, falta só a parte de custos.";
    let wanted = [
        ("Eu", 12, "Conseguiu olhar?"),
        ("Participante 1", 15, first),
        ("Participante 2", 3599, "Eu termino."),
        ("Participante 1", 3735, "Certo."),
    ];
    assert_eq!(read, wanted);
    assert_eq!(speeches(NOTE, below("![[b.flac]]")).len(), 1);
    // Um áudio sem transcrição não fica com as falas do seguinte.
    let two = "![[c.flac]]\n\n![[d.flac|D]]\n\n**Eu** (0:01): a\n";
    assert_eq!(speeches(two, "![[c.flac]]".len()), []);

    let people = voices(NOTE, &found);
    let counted: Vec<_> = people
        .iter()
        .map(|one| (&one.name[..], one.speeches))
        .collect();
    assert_eq!(
        counted,
        [("Eu", 1), ("Participante 1", 2), ("Participante 2", 1)]
    );
    // Ouve-se a fala mais longa, até a próxima.
    let at = |seconds| Duration::from_secs(seconds);
    assert_eq!(people[1].sample, (at(15), Some(at(3599))));
}

#[test]
fn what_the_transcription_writes_is_read_back() {
    for seconds in [0, 59, 3599, 3600, 36_000] {
        let at = Duration::from_secs(seconds);
        let note = opening("Ana", at) + "Oi.";
        let found = speeches(&note, 0);
        assert_eq!((found.len(), found[0].at), (1, at), "{note}");
    }
    // O áudio transcrito de novo: o texto novo entra em cima do antigo.
    let twice = "**Eu** (0:01): a\n\n**Eu** (0:09): b\n\n**Eu** (0:01): a\n";
    assert_eq!(speeches(twice, 0).len(), 2);
    for other in [
        "**Eu** (0:1): a",
        "**Eu** (ontem): a",
        "**** (0:01): a",
        "Eu (0:01): a",
    ] {
        assert_eq!(speeches(other, 0), [], "{other}");
    }
}

#[test]
fn a_new_name_reaches_every_speech_of_that_audio_only() {
    let text = renamed(&[("Participante 1", "Ana"), ("Eu", "Eu")]);
    assert_eq!(text.matches("**Ana**").count(), 2);
    assert!(text.contains("**Eu** (0:12)") && text.contains("**Participante 1** (1:10:00)"));
    // Trocar um pelo outro não os mistura.
    let text = renamed(&[
        ("Participante 1", "Participante 2"),
        ("Participante 2", "Participante 1"),
    ]);
    assert!(text.contains("**Participante 2** (0:15)"));
    assert!(text.contains("**Participante 1** (59:59)"));
    // O mesmo nome junta os dois.
    let text = renamed(&[("Participante 1", "Ana"), ("Participante 2", "Ana")]);
    assert_eq!(text.matches("**Ana**").count(), 3);
}

#[test]
fn a_typed_name_cannot_break_the_text() {
    assert_eq!(clean("  Ana \n Maria "), Some("Ana Maria".to_owned()));
    assert_eq!(clean("**Ana**"), Some("Ana".to_owned()));
    assert_eq!(clean(" * "), None);
}

#[test]
fn the_cursor_finds_its_speech() {
    let cursor = NOTE.find("falta só").unwrap();
    let found = speech_at(NOTE, cursor).unwrap();
    assert_eq!(&NOTE[found.name], "Participante 1");
    assert_eq!(speech_at(NOTE, NOTE.find("anotação").unwrap()), None);
    assert_eq!(speech_at(NOTE, NOTE.len()), None);
}

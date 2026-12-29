//! As falas de uma reunião, lidas do texto da nota e com os nomes trocados.

use std::time::Duration;

use crate::speeches::{apply, clean, opening, rename, shifted, speeches, transcript_at, voices};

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
    apply(NOTE, &rename(NOTE, &found, &names))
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
fn a_place_in_the_text_follows_the_new_names() {
    let found = speeches(NOTE, below("![[a.flac]]"));
    let names = [("Participante 1".to_owned(), "Ana".to_owned())];
    let edits = rename(NOTE, &found, &names);
    let text = apply(NOTE, &edits);
    for words in ["Pauta", "Olhei", "Certo", "De outra"] {
        let at = shifted(NOTE.find(words).unwrap(), &edits);
        assert!(text[at..].starts_with(words), "{words}");
    }
}

#[test]
fn a_typed_name_cannot_break_the_text() {
    assert_eq!(clean("  Ana \n Maria "), Some("Ana Maria".to_owned()));
    assert_eq!(clean("**Ana**"), Some("Ana".to_owned()));
    assert_eq!(clean(" * "), None);
}

#[test]
fn the_cursor_finds_its_speech_and_the_others_of_that_audio() {
    let at = |words: &str| transcript_at(NOTE, NOTE.find(words).unwrap());
    let (found, one) = at("falta só").unwrap();
    assert_eq!((found.len(), one), (4, 1));
    let (found, one) = at("De outra").unwrap();
    assert_eq!((found.len(), one), (1, 0));
    assert_eq!(at("anotação"), None);
    assert_eq!(transcript_at(NOTE, NOTE.len()), None);
    // De duas transcrições do mesmo áudio, a do cursor.
    let twice = "**Eu** (0:01): a\n\n**Eu** (0:09): b\n\n**Bia** (0:01): c\n";
    let (found, one) = transcript_at(twice, twice.find("c\n").unwrap()).unwrap();
    assert_eq!((found.len(), one), (1, 0));
}

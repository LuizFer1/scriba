//! Uma nota mudada no mesmo trecho dos dois lados vira uma pergunta, lida da
//! junção calculada, sem tocar no vault. A resposta entra no índice temporário,
//! então nenhum texto se perde e nenhuma nota leva marcas de conflito.

use std::collections::BTreeSet;

use scriba_core::vault::{VaultPath, conflict_name, numbered_name};

use crate::command::records;
use crate::diff::text;
use crate::merge::{Merge, Stages};
use crate::status::relative;
use crate::{Git, GitError, Language, Limits, Mode, Stop, Synced};

/// Uma nota mudada no mesmo trecho dos dois lados.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub path: VaultPath,
    pub ours: Side,
    pub theirs: Side,
}

/// A nota em um dos lados.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Side {
    Text(String),
    /// Com o objeto do Git, que muda junto com o conteúdo.
    Binary(String),
    Deleted,
}

/// O que fazer com uma nota em conflito.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// A daqui fica na nota e a de lá vai para uma cópia ao lado. Apagada de um
    /// lado, fica a outra, sem cópia.
    Both,
    Ours,
    Theirs,
}

/// As respostas, na ordem dos conflitos, e a hora que entra no nome das cópias.
/// Vazias quando ainda não se perguntou.
#[derive(Default)]
pub(crate) struct Answers<'a> {
    conflicts: &'a [Conflict],
    pub(crate) choices: &'a [Choice],
    pub(crate) time: &'a str,
}

impl Answers<'_> {
    /// Se respondem a estas perguntas: os dois lados continuam os mesmos.
    pub(crate) fn cover(&self, asked: &[Asked]) -> bool {
        self.choices.len() == self.conflicts.len()
            && asked.iter().map(|one| &one.conflict).eq(self.conflicts)
    }
}

/// Uma pergunta e o que cada lado tem, como o índice guarda (`modo,objeto`).
pub(crate) struct Asked {
    conflict: Conflict,
    ours: Option<String>,
    theirs: Option<String>,
}

/// O que fazer com cada caminho em conflito.
#[derive(Default)]
pub(crate) struct Triage {
    /// Arquivos ocultos, que nunca foram notas: ficam como são aqui.
    pub(crate) kept: Vec<String>,
    /// Sem pergunta, cada um com o `modo,objeto` que passa a ter, se algum.
    pub(crate) settled: Vec<(String, Option<String>)>,
    pub(crate) asked: Vec<Asked>,
}

impl Triage {
    pub(crate) fn question(self) -> Stop {
        Stop::Conflicts(self.asked.into_iter().map(|one| one.conflict).collect())
    }
}

impl Git {
    /// Junta o que foi buscado, com uma resposta para cada conflito. `mode` é o
    /// da sincronização que perguntou e `time` entra no nome das cópias. Se um
    /// dos lados mudou desde a pergunta, nada é juntado e os conflitos novos
    /// voltam em [`Stop::Conflicts`]. O envio fica para o próximo `sync`.
    /// Bloqueia: chamar fora da thread da interface.
    pub fn resolve(
        &self,
        conflicts: &[Conflict],
        choices: &[Choice],
        mode: Mode,
        time: &str,
    ) -> Result<Synced, Stop> {
        self.check_idle()?;
        let mut synced = Synced::default();
        synced.saved.extend(self.save()?);
        if let Some(theirs) = self.commit_of(&self.upstream()?.tracking())? {
            let answers = Answers {
                conflicts,
                choices,
                time,
            };
            synced.received.extend(self.join(&theirs, mode, &answers)?);
        }
        Ok(synced)
    }

    /// Nota em conflito vira pergunta; fora do vault, aviso. Arquivo oculto
    /// fica com o daqui. `ours` e `theirs` são os dois lados.
    pub(crate) fn triage(&self, merge: &Merge, ours: &str, theirs: &str) -> Result<Triage, Stop> {
        let unanswerable = merge
            .other
            .iter()
            .find(|(paths, _)| paths.iter().any(|path| self.note(path).is_some()));
        if let Some((_, message)) = unanswerable {
            return Err(GitError::Other {
                code: Some(1),
                message: message.clone(),
            }
            .into());
        }
        let outside: Vec<_> = merge
            .conflicted
            .keys()
            .filter(|path| relative(path, &self.prefix).is_none())
            .cloned()
            .collect();
        if !outside.is_empty() {
            return Err(GitError::Blocked(outside).into());
        }
        let moved = self.moved_notes(merge, [ours, theirs])?;
        let mut triage = Triage::default();
        for (path, stages) in &merge.conflicted {
            // Uma nota que ganhou um nome oculto continua sendo texto da
            // pessoa, renomeada de um lado ou dos dois.
            let mut sources = merge.renamed_twice.get(path).into_iter().flatten();
            let was_note = moved.contains(path)
                || sources.any(|source| source.as_ref().and_then(|old| self.note(old)).is_some());
            let file = relative(path, &self.prefix).filter(|file| was_note || !file.is_hidden());
            let Some(file) = file else {
                triage.kept.push(format!(":(top,literal){path}"));
                continue;
            };
            let [here, there] = self.sides(merge, path, stages, [ours, theirs])?;
            // Só o ancestral, ou um lado sem ancestral: é um dos nomes de uma
            // nota renomeada dos dois lados, e cada lado fica com o seu.
            let one_sided = here.is_none() || there.is_none();
            if (here.is_none() && there.is_none()) || (one_sided && !stages.base) {
                triage.settled.push((path.clone(), here.or(there)));
                continue;
            }
            let conflict = Conflict {
                path: file,
                ours: self.side(here.as_deref())?,
                theirs: self.side(there.as_deref())?,
            };
            triage.asked.push(Asked {
                conflict,
                ours: here,
                theirs: there,
            });
        }
        Ok(triage)
    }

    /// A nota no caminho do repositório: no vault e sem parte oculta.
    fn note(&self, path: &str) -> Option<VaultPath> {
        relative(path, &self.prefix).filter(|file| !file.is_hidden())
    }

    /// Os nomes que um dos lados deu a uma nota ao renomeá-la. Só importam num
    /// conflito em nome oculto: sem um, nem são procurados.
    fn moved_notes(&self, merge: &Merge, sides: [&str; 2]) -> Result<BTreeSet<String>, GitError> {
        let mut moved = BTreeSet::new();
        if merge
            .conflicted
            .keys()
            .all(|path| self.note(path).is_some())
        {
            return Ok(moved);
        }
        let [ours, theirs] = sides;
        let Some(base) = self.found(["merge-base", ours, theirs])? else {
            return Ok(moved);
        };
        for side in sides {
            // Sem limite: uma renomeação não vista seria texto perdido.
            let args = ["diff-tree", "-r", "-z", "-M", "-l0", "--diff-filter=R"];
            let args = args.into_iter().chain(["--name-status", &base, side]);
            let output = self.run(args, Limits::READ)?;
            // `R<semelhança>`, o nome antigo e o novo.
            let mut fields = records(&output.stdout);
            while let (Some(_), Some(old), Some(new)) =
                (fields.next(), fields.next(), fields.next())
            {
                if self.note(&old).is_some() {
                    moved.insert(new);
                }
            }
        }
        Ok(moved)
    }

    /// O `modo,objeto` de cada lado num caminho em conflito. `commits` são os
    /// dois lados.
    fn sides(
        &self,
        merge: &Merge,
        path: &str,
        stages: &Stages,
        commits: [&str; 2],
    ) -> Result<[Option<String>; 2], GitError> {
        let mut sides = [stages.ours.clone(), stages.theirs.clone()];
        // O objeto do estágio é o que o lado tem, e já vem com o que o Git
        // juntou de uma renomeação. Menos no lado que deu este nome a um
        // arquivo renomeado dos dois lados.
        if let Some(sources) = merge.renamed_twice.get(path) {
            let old = merge.moved.get(path);
            for ((side, commit), source) in sides.iter_mut().zip(commits).zip(sources) {
                if side.is_some() && source.is_some() {
                    *side = Some(self.entry_in(commit, old, path)?);
                }
            }
        }
        Ok(sides)
    }

    /// O `modo,objeto` que o commit tem no caminho, procurado antes pelo nome
    /// antigo, se a junção o mudou de pasta.
    fn entry_in(&self, commit: &str, old: Option<&String>, path: &str) -> Result<String, GitError> {
        for name in old.map(String::as_str).into_iter().chain([path]) {
            let output = self.run(["ls-tree", "-z", commit, "--", name], Limits::READ)?;
            // `<modo> blob <objeto>\t<caminho>`
            let line = String::from_utf8_lossy(&output.stdout);
            let mut fields = line.split_whitespace();
            if let (Some(mode), Some(object)) = (fields.next(), fields.nth(1)) {
                return Ok(format!("{mode},{object}"));
            }
        }
        Err(GitError::Other {
            code: None,
            message: format!("CONFLICT: {path}"),
        })
    }

    fn side(&self, entry: Option<&str>) -> Result<Side, GitError> {
        let Some((_, object)) = entry.and_then(|entry| entry.split_once(',')) else {
            return Ok(Side::Deleted);
        };
        let output = self.run(["cat-file", "blob", object], Limits::READ)?;
        Ok(match text(&output.stdout) {
            Some(text) => Side::Text(text.to_owned()),
            None => Side::Binary(object.to_owned()),
        })
    }

    /// Põe no índice a escolha para uma nota.
    pub(crate) fn answer(&self, asked: &Asked, choice: Choice, time: &str) -> Result<(), GitError> {
        let note = &asked.conflict.path;
        let (here, there) = (asked.ours.as_deref(), asked.theirs.as_deref());
        let entry = match choice {
            Choice::Ours => here,
            Choice::Theirs => there,
            Choice::Both => {
                if here.is_some() && there.is_some() {
                    self.put(&self.free_copy(note, time)?, there)?;
                }
                here.or(there)
            }
        };
        self.put(&format!("{}{note}", self.prefix), entry)
    }

    /// O caminho, no repositório, de uma cópia de conflito que ainda não existe
    /// no disco nem no que vai ser juntado.
    fn free_copy(&self, note: &VaultPath, time: &str) -> Result<String, GitError> {
        let label = match self.language {
            Language::Portuguese => "conflito",
            Language::English => "conflict",
        };
        let name = conflict_name(note.stem(), label, time, note.extension());
        // Vazia na raiz do vault; senão, terminada em `/`.
        let folder = note.as_str().strip_suffix(note.name()).unwrap_or_default();
        let mut number = 1;
        loop {
            let candidate = numbered_name(&name, number);
            let path = format!("{}{folder}{candidate}", self.prefix);
            let pathspec = format!(":(top,literal,icase){path}");
            let listed = self.run(["ls-files", "-z", "--", &pathspec], Limits::READ)?;
            if listed.stdout.is_empty() && self.root.join(&path).symlink_metadata().is_err() {
                return Ok(path);
            }
            number += 1;
        }
    }
}

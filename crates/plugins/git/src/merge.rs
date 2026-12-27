//! Trazer o que veio do outro lado. A junção é montada fora do vault: a árvore
//! num índice temporário, o commit pronto, e só então o avanço. As notas nunca
//! mostram marcas de conflito, e uma queda no meio não deixa nada pela metade.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;

use scriba_core::vault::{SCRIBA_DIR, VaultPath};

use crate::command::records;
use crate::conflict::Answers;
use crate::diff::LINK;
use crate::status::without_state;
use crate::{Git, GitError, Limits, Mode, Stop};

/// O registro de tempo dos dois lados se soma, e um arquivo oculto nunca sai
/// meio de cada: nem uma configuração, nem uma nota que um lado mandou para a
/// `.trash` e o outro mudou. As notas de um vault que está dentro de uma pasta
/// com ponto não são ocultas, por isso o `prefix`.
fn attributes(prefix: &str) -> String {
    // Um espaço acabaria o padrão, e os outros têm sentido próprio nele.
    let vault = prefix.replace([' ', '\t', '"', '\\', '*', '[', ']'], "?");
    format!(
        "**/.scriba/** merge=binary\n\
         /{vault}**/.*/** merge=binary\n\
         /{vault}**/.* merge=binary\n\
         **/.scriba/time/*.md merge=union\n"
    )
}

/// Os conflitos que uma resposta por nota resolve. Os de qualquer outra forma
/// (pasta contra arquivo, submódulo, renomeação que bate em outra) param.
const ANSWERABLE: [&str; 5] = [
    "CONFLICT (contents)",
    "CONFLICT (binary)",
    "CONFLICT (modify/delete)",
    "CONFLICT (rename/delete)",
    "CONFLICT (rename/rename)",
];

/// O que o `merge-tree` diz de uma junção.
#[derive(Default)]
pub(crate) struct Merge {
    /// A árvore calculada, com marcas nos arquivos em conflito.
    tree: String,
    pub(crate) conflicted: BTreeMap<String, Stages>,
    /// Os nomes novos de cada arquivo renomeado dos dois lados, com o nome
    /// antigo na posição do lado que deu o novo: `[daqui, de lá]`. O objeto do
    /// estágio desse lado pode já ser uma mistura, com marcas.
    pub(crate) renamed_twice: BTreeMap<String, [Option<String>; 2]>,
    /// O nome que um caminho tinha num lado antes de seguir a pasta que o
    /// outro renomeou.
    pub(crate) moved: BTreeMap<String, String>,
    /// Os conflitos fora de [`ANSWERABLE`]: os caminhos e a mensagem do Git.
    pub(crate) other: Vec<(Vec<String>, String)>,
}

/// O que há num caminho em conflito: o ancestral e o `modo,objeto` de cada lado.
/// Se o outro lado o renomeou, o nome só existe no conflito.
#[derive(Default)]
pub(crate) struct Stages {
    pub(crate) base: bool,
    pub(crate) ours: Option<String>,
    pub(crate) theirs: Option<String>,
}

impl Merge {
    /// A saída de `merge-tree --write-tree -z --messages`: a árvore, um registro
    /// `<modo> <objeto> <estágio>\t<caminho>` por lado, um campo vazio e, de
    /// cada mensagem, quantos caminhos, os caminhos, o tipo e o texto.
    fn parse(output: &[u8]) -> Self {
        let mut fields = output
            .split(|byte| *byte == 0)
            .map(|field| String::from_utf8_lossy(field).into_owned());
        let mut merge = Self {
            tree: fields.next().unwrap_or_default(),
            ..Self::default()
        };
        for record in fields.by_ref().take_while(|field| !field.is_empty()) {
            merge.stage(&record);
        }
        while let Some(count) = fields.next().and_then(|count| count.parse().ok()) {
            let paths = fields.by_ref().take(count).collect();
            let kind = fields.next().unwrap_or_default();
            let message = fields.next().unwrap_or_default();
            merge.message(&kind, paths, &message);
        }
        merge
    }

    fn stage(&mut self, record: &str) {
        let Some((entry, path)) = record.split_once('\t') else {
            return;
        };
        let Some((entry, stage)) = entry.rsplit_once(' ') else {
            return;
        };
        let stages = self.conflicted.entry(path.to_owned()).or_default();
        let entry = Some(entry.replace(' ', ","));
        match stage {
            "1" => stages.base = true,
            "2" => stages.ours = entry,
            "3" => stages.theirs = entry,
            _ => {}
        }
    }

    fn message(&mut self, kind: &str, paths: Vec<String>, message: &str) {
        match (kind, paths.as_slice()) {
            ("CONFLICT (rename/rename)", [from, ours, theirs]) => {
                for (side, name) in [ours, theirs].into_iter().enumerate() {
                    let sources = self.renamed_twice.entry(name.clone()).or_default();
                    if let Some(source) = sources.get_mut(side) {
                        *source = Some(from.clone());
                    }
                }
            }
            ("Path updated due to directory rename", [new, old]) => {
                self.moved.insert(new.clone(), old.clone());
            }
            _ if kind.starts_with("CONFLICT") && !ANSWERABLE.contains(&kind) => {
                self.other.push((paths, message.trim().to_owned()));
            }
            _ => {}
        }
    }
}

/// Uma pasta nossa dentro da do Git, apagada ao sair.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    /// A pasta, vazia: o que uma queda deixou nela some.
    pub(crate) fn empty(path: PathBuf) -> io::Result<Self> {
        let scratch = Self(path);
        let _ = fs::remove_dir_all(&scratch.0);
        fs::create_dir_all(&scratch.0)?;
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Git {
    /// Junta `theirs` ao ramo atual e devolve os arquivos do vault que mudaram
    /// aqui. Com um conflito de nota sem resposta, nada muda.
    pub(crate) fn join(
        &self,
        theirs: &str,
        mode: Mode,
        answers: &Answers,
    ) -> Result<Vec<VaultPath>, Stop> {
        let head = self.found(["rev-parse", "--verify", "--quiet", "HEAD"])?;
        let common = match &head {
            Some(head) => self.found(["merge-base", head, theirs])?,
            None => None,
        };
        if common.as_deref() == Some(theirs) {
            return Ok(Vec::new());
        }
        if head.is_some() && common.is_none() && mode != Mode::JoinHistories {
            return Err(Stop::OtherHistory);
        }
        // Sem nenhum commit, o lado daqui é a árvore vazia.
        let ours = match &head {
            Some(head) => head.clone(),
            None => self.empty_tree()?,
        };
        // Só o outro lado andou, sem tocar no estado deste computador: o commit
        // dele serve como está.
        let state = self.tree_diff("--name-only", &ours, theirs, self.state_paths())?;
        let target = if head == common && state.is_empty() {
            theirs.to_owned()
        } else {
            self.merged(head.as_deref(), &ours, theirs, &state, answers)?
        };
        self.check_arrivals(&ours, &target, |_| false)?;
        let received = self.in_vault(self.differing(&ours, &target)?);
        let args = [
            "merge",
            "--quiet",
            "--ff-only",
            // Guardar de lado e devolver poria marcas de conflito nas notas.
            "--no-autostash",
            // Uma nota ignorada seria trocada sem aviso.
            "--no-overwrite-ignore",
            &target,
        ];
        self.run(args, Limits::SLOW)?;
        Ok(received)
    }

    /// Os caminhos do repositório que diferem entre dois commits, fora o estado
    /// deste computador.
    pub(crate) fn differing(&self, from: &str, to: &str) -> Result<Vec<String>, GitError> {
        self.tree_diff("--name-only", from, to, without_state())
    }

    /// Para no que não pode chegar ao disco. Dois nomes que só diferem em
    /// maiúsculas são um arquivo só no Windows e no macOS, e o avanço ficaria com
    /// o texto de um deles. Um link em `.scriba` levaria o que o Scriba lê e
    /// grava ali para fora do vault. O que este lado já tem não para nada, nem um
    /// caminho que `open` diz que ainda muda.
    fn check_arrivals(
        &self,
        ours: &str,
        target: &str,
        open: impl Fn(&str) -> bool,
    ) -> Result<(), GitError> {
        let stop = |message| {
            Err(GitError::Other {
                code: None,
                message,
            })
        };
        let before = self.files_of(ours)?;
        let vault = self.prefix.to_lowercase();
        let mut names = BTreeMap::new();
        for (path, link) in self.files_of(target)? {
            let ours = before.get(&path);
            if open(&path) || !path.to_lowercase().starts_with(&vault) {
                continue;
            }
            let own = |part: &str| part.eq_ignore_ascii_case(SCRIBA_DIR);
            if link && ours != Some(&true) && path.split('/').any(own) {
                return stop(format!("symbolic link: {path}"));
            }
            if let Some(other) = names.insert(path.to_lowercase(), path.clone())
                && !(before.contains_key(&other) && ours.is_some())
            {
                return stop(format!("CONFLICT (name case): {other} / {path}"));
            }
        }
        Ok(())
    }

    /// Os arquivos de um commit ou árvore, cada um com se é um link simbólico.
    fn files_of(&self, tree: &str) -> Result<BTreeMap<String, bool>, GitError> {
        let args = ["ls-tree", "-r", "-z", "--full-tree", tree];
        let output = self.run(args, Limits::READ)?;
        let file = |record: String| {
            let (entry, path) = record.split_once('\t')?;
            Some((path.to_owned(), entry.starts_with(LINK)))
        };
        Ok(records(&output.stdout).filter_map(file).collect())
    }

    pub(crate) fn empty_tree(&self) -> Result<String, GitError> {
        // A entrada do `git` é fechada: não há o que ler.
        self.line(["hash-object", "-t", "tree", "--stdin"])
    }

    /// O commit da junção, sem tocar no vault nem no índice da pessoa. `state`
    /// são os caminhos de estado que diferem entre os dois lados.
    fn merged(
        &self,
        head: Option<&str>,
        ours: &str,
        theirs: &str,
        state: &[String],
        answers: &Answers,
    ) -> Result<String, Stop> {
        let scratch = self.scratch()?;
        let mut merge = match head {
            Some(head) => self.merge_tree(&scratch, head, theirs)?,
            None => Merge {
                tree: theirs.to_owned(),
                ..Merge::default()
            },
        };
        // O estado volta ao daqui logo abaixo: em nenhum vault para a junção.
        merge.conflicted.retain(|path, _| !state.contains(path));
        let triage = self.triage(&merge, ours, theirs)?;
        if !triage.asked.is_empty() && !answers.cover(&triage.asked) {
            // Com nomes que param a junção com qualquer resposta, não se pergunta.
            self.check_arrivals(ours, &merge.tree, |path| {
                let settled = triage.settled.iter().any(|(one, _)| one == path);
                let conflicted = merge.conflicted.contains_key(path) && !settled;
                conflicted || state.iter().any(|one| one == path)
            })?;
            return Err(triage.question());
        }
        let index = self.with("GIT_INDEX_FILE", scratch.0.join("index"));
        index.run(["read-tree", &merge.tree], Limits::LOCAL)?;
        let kept = self.state_paths().chain(triage.kept);
        index.keep_ours(ours, &merge.tree, kept, &merge.conflicted)?;
        for (path, entry) in &triage.settled {
            index.put(path, entry.as_deref())?;
        }
        for (asked, choice) in triage.asked.iter().zip(answers.choices) {
            index.answer(asked, *choice, answers.time)?;
        }
        let tree = index.line(["write-tree"])?;
        let mut args = vec!["-c", "user.useConfigOnly=true", "commit-tree", &tree];
        args.extend(["-m", self.language.joined()]);
        if let Some(head) = head {
            args.extend(["-p", head]);
        }
        args.extend(["-p", theirs]);
        Ok(self.line(args)?)
    }

    pub(crate) fn scratch(&self) -> Result<Scratch, GitError> {
        // O nome é sempre o mesmo, com uma operação por vez: a que uma queda
        // deixou some aqui.
        let path = self.line(["rev-parse", "--git-path", "scriba"])?;
        Ok(Scratch::empty(self.root.join(path))?)
    }

    /// A junção calculada, sem tocar em nada.
    fn merge_tree(&self, scratch: &Scratch, head: &str, theirs: &str) -> Result<Merge, GitError> {
        let attributes = scratch.0.join("attributes");
        fs::write(&attributes, self::attributes(&self.prefix))?;
        let mut config = OsString::from("core.attributesFile=");
        config.push(attributes);
        let merge = [
            // Uma nota criada numa pasta que o outro lado renomeou vai para a
            // nova: por padrão o Git perguntaria.
            "-c",
            "merge.directoryRenames=true",
            "merge-tree",
            "--write-tree",
            "-z",
            "--messages",
            "--allow-unrelated-histories",
            head,
            theirs,
        ];
        let args = [OsString::from("-c"), config];
        let args = args.into_iter().chain(merge.map(OsString::from));
        let output = self.run_or(args, Limits::LOCAL, 1)?;
        Ok(Merge::parse(&output.stdout))
    }

    /// No índice temporário, devolve os caminhos ao que são em `ours`: o que só
    /// a árvore tem sai, a não ser um conflito que o lado daqui tem com outro
    /// nome em `ours`.
    fn keep_ours(
        &self,
        ours: &str,
        tree: &str,
        paths: impl Iterator<Item = String>,
        conflicted: &BTreeMap<String, Stages>,
    ) -> Result<(), GitError> {
        let mut fields = self.tree_diff("--raw", ours, tree, paths)?.into_iter();
        while let (Some(change), Some(path)) = (fields.next(), fields.next()) {
            // `:<modo daqui> <modo de lá> <objeto daqui> <objeto de lá> <letra>`
            let mut change = change.trim_start_matches(':').split(' ');
            let mode = change.next().unwrap_or_default();
            let object = change.nth(1).unwrap_or_default();
            let here = if mode == "000000" {
                conflicted.get(&path).and_then(|stages| stages.ours.clone())
            } else {
                Some(format!("{mode},{object}"))
            };
            self.put(&path, here.as_deref())?;
        }
        Ok(())
    }

    /// Põe no índice o `modo,objeto` no caminho, ou o tira.
    pub(crate) fn put(&self, path: &str, entry: Option<&str>) -> Result<(), GitError> {
        let entry = entry.map(|entry| format!("{entry},{path}"));
        let args = match &entry {
            Some(entry) => ["update-index", "--add", "--cacheinfo", entry],
            None => ["update-index", "--force-remove", "--", path],
        };
        self.run(args, Limits::LOCAL).map(drop)
    }

    /// Os campos do `diff-tree` entre duas árvores, no formato pedido.
    fn tree_diff(
        &self,
        format: &str,
        from: &str,
        to: &str,
        paths: impl Iterator<Item = String>,
    ) -> Result<Vec<String>, GitError> {
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            format,
            from,
            to,
            "--",
        ];
        let args = args.map(str::to_owned).into_iter().chain(paths);
        let output = self.run(args, Limits::READ)?;
        Ok(records(&output.stdout).collect())
    }
}

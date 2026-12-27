//! Trazer o que veio do outro lado. A junção é montada fora do vault: a árvore
//! num índice temporário, o commit pronto, e só então o avanço. As notas nunca
//! mostram marcas de conflito, e uma queda no meio não deixa nada pela metade.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use scriba_core::vault::VaultPath;

use crate::command::records;
use crate::status::{relative, without_state};
use crate::{Git, GitError, Limits, Mode, Stop};

/// Como se junta o que não é nota: um arquivo oculto nunca sai meio de cada
/// lado, e o registro de tempo dos dois se soma. As notas de um vault que está
/// dentro de uma pasta com ponto não são ocultas, por isso o `prefix`.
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

/// Os caminhos em conflito, cada um com o `modo,objeto` que o lado daqui tem
/// nele, se tem. Se o outro lado o renomeou, o nome só existe no conflito.
type Conflicted = BTreeMap<String, Option<String>>;

/// Uma nota mudada no mesmo trecho dos dois lados.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub path: VaultPath,
}

/// Uma pasta nossa dentro da do Git, apagada ao sair.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Git {
    /// Junta `theirs` ao ramo atual e devolve os arquivos do vault que mudaram
    /// aqui. Com conflito numa nota, nada muda.
    pub(crate) fn join(&self, theirs: &str, mode: Mode) -> Result<Vec<VaultPath>, Stop> {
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
            self.merged(head.as_deref(), &ours, theirs, &state)?
        };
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
    ) -> Result<String, Stop> {
        let scratch = self.scratch()?;
        let (tree, mut conflicted) = match head {
            Some(head) => self.merge_tree(&scratch, head, theirs)?,
            None => (theirs.to_owned(), Conflicted::new()),
        };
        // O estado volta ao daqui logo abaixo: em nenhum vault para a junção.
        conflicted.retain(|path, _| !state.contains(path));
        let kept = self.triage(conflicted.keys())?;
        let index = self.with("GIT_INDEX_FILE", scratch.0.join("index"));
        index.run(["read-tree", &tree], Limits::LOCAL)?;
        index.keep_ours(ours, &tree, self.state_paths().chain(kept), &conflicted)?;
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
        let scratch = Scratch(self.root.join(path));
        let _ = fs::remove_dir_all(&scratch.0);
        fs::create_dir_all(&scratch.0)?;
        Ok(scratch)
    }

    /// A árvore da junção e os caminhos em conflito.
    fn merge_tree(
        &self,
        scratch: &Scratch,
        head: &str,
        theirs: &str,
    ) -> Result<(String, Conflicted), GitError> {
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
            "--no-messages",
            "--allow-unrelated-histories",
            head,
            theirs,
        ];
        let args = [OsString::from("-c"), config];
        let args = args.into_iter().chain(merge.map(OsString::from));
        let output = self.run_or(args, Limits::LOCAL, 1)?;
        let mut fields = records(&output.stdout);
        let tree = fields.next().unwrap_or_default();
        let mut conflicted = Conflicted::new();
        // Um registro por lado, `<modo> <objeto> <estágio>\t<caminho>`; o daqui
        // é o estágio 2.
        for field in fields {
            let Some((entry, path)) = field.split_once('\t') else {
                continue;
            };
            let here = conflicted.entry(path.to_owned()).or_default();
            if let Some(entry) = entry.strip_suffix(" 2") {
                *here = Some(entry.replace(' ', ","));
            }
        }
        Ok((tree, conflicted))
    }

    /// Nota em conflito vira pergunta; fora do vault, aviso. O resto, em pasta
    /// com ponto, fica com o daqui: devolve os caminhos.
    fn triage<'a>(
        &self,
        conflicted: impl Iterator<Item = &'a String>,
    ) -> Result<Vec<String>, Stop> {
        let (mut asked, mut outside, mut kept) = (Vec::new(), Vec::new(), Vec::new());
        for path in conflicted {
            match relative(path, &self.prefix) {
                None => outside.push(path.clone()),
                Some(file) if file.is_hidden() => kept.push(format!(":(top,literal){path}")),
                Some(file) => asked.push(Conflict { path: file }),
            }
        }
        if !outside.is_empty() {
            return Err(GitError::Blocked(outside).into());
        }
        if !asked.is_empty() {
            return Err(Stop::Conflicts(asked));
        }
        Ok(kept)
    }

    /// No índice temporário, devolve os caminhos ao que são em `ours`: o que só
    /// a árvore tem sai, a não ser um conflito que o lado daqui tem com outro
    /// nome em `ours`.
    fn keep_ours(
        &self,
        ours: &str,
        tree: &str,
        paths: impl Iterator<Item = String>,
        conflicted: &Conflicted,
    ) -> Result<(), GitError> {
        let mut fields = self.tree_diff("--raw", ours, tree, paths)?.into_iter();
        while let (Some(change), Some(path)) = (fields.next(), fields.next()) {
            // `:<modo daqui> <modo de lá> <objeto daqui> <objeto de lá> <letra>`
            let mut change = change.trim_start_matches(':').split(' ');
            let mode = change.next().unwrap_or_default();
            let object = change.nth(1).unwrap_or_default();
            let here = if mode == "000000" {
                conflicted.get(&path).cloned().flatten()
            } else {
                Some(format!("{mode},{object}"))
            };
            let entry = here.map(|here| format!("{here},{path}"));
            let args = match &entry {
                Some(entry) => ["update-index", "--add", "--cacheinfo", entry],
                None => ["update-index", "--force-remove", "--", &path],
            };
            self.run(args, Limits::LOCAL)?;
        }
        Ok(())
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

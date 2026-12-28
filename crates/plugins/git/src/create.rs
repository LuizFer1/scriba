//! Criar o repositório do vault e dizer para onde ele vai e quem assina.

use std::path::Path;

use crate::{Git, GitError, Limits, has_repository};

/// Quem assina as mudanças.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

/// Por que `url` não serve de endereço, como a chave do texto que o diz.
pub(crate) fn refusal(url: &str) -> Option<&'static str> {
    let scheme = ["https://", "ssh://"]
        .iter()
        .any(|scheme| url.starts_with(scheme));
    let short = url.starts_with("git@") && url.contains(':');
    // `…@` esconde o usuário do endereço mostrado: gravá-lo o perderia.
    if url.contains("…@") {
        Some("git.ask.address.masked")
    } else if scheme || short || Path::new(url).is_absolute() {
        None
    } else {
        Some("git.warn.address")
    }
}

impl Git {
    /// Cria o repositório, ainda sem commit. Um vault dentro de um repositório
    /// maior não ganha outro: é o caso de autorizar o que já existe.
    pub(crate) fn new_repository(&self) -> Result<(), GitError> {
        if has_repository(&self.root) {
            return Err(GitError::Other {
                code: None,
                message: "the vault is already in a repository".to_owned(),
            });
        }
        self.run(["init", "--quiet", "-b", "main"], Limits::LOCAL)?;
        // O Git para Windows trocaria o fim de linha das notas recebidas.
        self.run(["config", "core.autocrlf", "false"], Limits::LOCAL)
            .map(drop)
    }

    /// Passa a sincronizar com `url`: `https://`, `ssh://`, `git@…:…` ou uma
    /// pasta. Os outros tipos, como `ext::`, mandariam o `git` executar um
    /// programa.
    pub fn set_remote(&self, url: &str) -> Result<(), GitError> {
        let url = url.trim();
        if refusal(url).is_some() {
            return Err(GitError::Address);
        }
        let upstream = self.upstream()?;
        let remote = upstream.remote.as_str();
        if self.address(remote)?.is_none() {
            return self
                .run(["remote", "add", remote, url], Limits::LOCAL)
                .map(drop);
        }
        let key = format!("remote.{remote}.url");
        if self.found(["config", "--get", &key])?.as_deref() == Some(url) {
            return Ok(());
        }
        self.run(["remote", "set-url", remote, url], Limits::LOCAL)?;
        // Um `pushurl` mandaria o envio ainda ao endereço de antes.
        let key = format!("remote.{remote}.pushurl");
        match self.run(["config", "--local", "--unset-all", &key], Limits::LOCAL) {
            // Sai com 5 quando não há o que tirar.
            Ok(_) | Err(GitError::Other { code: Some(5), .. }) => {}
            Err(error) => return Err(error),
        }
        // O que se conhecia do lado de lá era do outro servidor: com ele, o
        // estado diria que não há o que enviar.
        let tracking = upstream.tracking();
        self.run(["update-ref", "-d", &tracking], Limits::LOCAL)
            .map(drop)
    }

    /// Quem assina aqui, pela configuração que valer; nenhum se falta o nome ou
    /// o e-mail.
    pub fn identity(&self) -> Result<Option<Identity>, GitError> {
        let get = |key| self.found(["config", "--get", key]);
        let identity = get("user.name")?.zip(get("user.email")?);
        Ok(identity.map(|(name, email)| Identity { name, email }))
    }

    /// Define quem assina só neste repositório.
    pub fn set_identity(&self, name: &str, email: &str) -> Result<(), GitError> {
        for (key, value) in [("user.name", name), ("user.email", email)] {
            // Depois do `--`, um valor começado por `-` não vira opção.
            let args = ["config", "--local", "--replace-all", "--", key, value];
            self.run(args, Limits::LOCAL)?;
        }
        Ok(())
    }
}

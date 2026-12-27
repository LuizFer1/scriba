//! Apoio dos testes, deste crate e do app: o `git` sem a configuração da
//! máquina. Só existe com o recurso `test-support`.

use std::path::{Path, PathBuf};

use crate::Git;
use crate::find::program;

/// O `git` instalado sobre `vault`, sem ler a configuração desta máquina nem
/// alcançar um repositório acima de `scratch`, a pasta temporária do teste.
pub fn isolated(vault: &Path, scratch: &Path) -> Git {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let program = program(&path, vault).unwrap_or_else(|| PathBuf::from("git"));
    let mut git = Git::new(program, vault);
    let config = scratch.join("gitconfig");
    git.env = vec![
        ("GIT_CONFIG_GLOBAL", config.clone()),
        ("GIT_CONFIG_SYSTEM", config),
        ("GIT_CEILING_DIRECTORIES", scratch.to_path_buf()),
    ];
    git
}

/// Como [`isolated`], num repositório sem `.git`: o que faz papel de servidor.
/// O Scriba só usa um desses quando lhe dizem qual é.
pub fn bare(folder: &Path, scratch: &Path) -> Git {
    isolated(folder, scratch).with("GIT_DIR", ".")
}

/// Um `git` que é o programa dado.
pub fn with_program(program: PathBuf, vault: &Path) -> Git {
    Git::new(program, vault)
}

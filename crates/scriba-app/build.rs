//! Ícone e informações de versão do executável do Windows. O GPUI usa o ícone
//! de número 1 também na janela.

use std::path::PathBuf;
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-env-changed=SCRIBA_BUILD_VERSION");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let icon = manifest.join("../../packaging/icon/scriba.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let version = env::var("SCRIBA_BUILD_VERSION")
        .or_else(|_| env::var("CARGO_PKG_VERSION"))
        .unwrap_or_default();
    let mut numbers = version
        .split(['.', '-', '+'])
        .map(|part| part.parse::<u16>().unwrap_or(0));
    let mut number = || numbers.next().unwrap_or(0);
    let quad = format!("{},{},{},0", number(), number(), number());
    let path = icon.display().to_string().replace('\\', "/");
    let script = format!(
        r#"1 ICON "{path}"
1 VERSIONINFO
FILEVERSION {quad}
PRODUCTVERSION {quad}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Scriba"
      VALUE "FileVersion", "{version}"
      VALUE "ProductName", "Scriba"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "Apache-2.0"
      VALUE "OriginalFilename", "scriba.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap_or_default()).join("scriba.rc");
    if let Err(error) = fs::write(&out, script) {
        panic!("não foi possível escrever {}: {error}", out.display());
    }
    // Só para o executável: o ícone não vai para os testes.
    if let Err(error) = embed_resource::compile_for(&out, ["scriba"], embed_resource::NONE)
        .manifest_optional()
    {
        panic!("recursos do Windows: {error}");
    }
}

//! O catálogo de plugins da comunidade das cenas: os arquivos de uma pasta,
//! servidos só nesta máquina, com o índice assinado por uma chave descartável.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use gpui_kit::App;
use scriba_core::update::sign::{Purpose, SecretKey};
use scriba_plugin_community::use_catalog;

/// O catálogo é o de `folder`, com o índice ainda por assinar em `index.json`.
pub fn serve(folder: PathBuf, cx: &mut App) -> std::io::Result<()> {
    let key = SecretKey::from_seed([9; 32]);
    let index = std::fs::read(folder.join("index.json"))?;
    let signature = key
        .sign_as(Purpose::Catalog, "index", index.as_slice())
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let signed = [signature.as_bytes(), index.as_slice()].concat();
    std::fs::write(folder.join("index.signed"), signed)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}", listener.local_addr()?);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Err(error) = answer(stream, &folder) {
                eprintln!("catálogo da cena: {error}");
            }
        }
    });
    use_catalog(url, key.public(), cx);
    Ok(())
}

fn answer(mut stream: TcpStream, folder: &Path) -> std::io::Result<()> {
    let mut lines = BufReader::new(&stream).lines();
    let first = lines.next().transpose()?.unwrap_or_default();
    while lines
        .next()
        .transpose()?
        .is_some_and(|line| !line.is_empty())
    {}
    let name = first.split(' ').nth(1).unwrap_or_default();
    // Só o nome: nada fora da pasta.
    let name = Path::new(name).file_name().unwrap_or_default();
    let content = std::fs::read(folder.join(name));
    let status = if content.is_ok() {
        "200 OK"
    } else {
        "404 Not Found"
    };
    let content = content.unwrap_or_default();
    let size = content.len();
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
    )?;
    stream.write_all(&content)
}

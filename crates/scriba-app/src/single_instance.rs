//! Instância única (D30): um segundo lançamento entrega o pedido ao primeiro.
//!
//! O primeiro processo segura uma trava de arquivo (liberada pelo sistema se ele
//! morrer) e escuta em `127.0.0.1`; porta e senha ficam num arquivo da pasta de
//! configuração, que só o usuário lê.

use std::fs::{File, OpenOptions, TryLockError};
use std::hash::{BuildHasher as _, RandomState};
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

const LOCK_FILE: &str = "instance.lock";
const PORT_FILE: &str = "instance.port";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    /// Só trazer a janela para a frente.
    Activate,
    Open(PathBuf),
}

pub enum Claim {
    /// Somos a única instância; os pedidos das próximas chegam em `requests`.
    Primary {
        guard: File,
        requests: async_channel::Receiver<Request>,
    },
    /// O pedido foi entregue à instância que já estava aberta.
    Forwarded,
}

/// Vira a instância principal em `dir`, ou entrega `request` a quem já é.
pub fn claim(dir: &Path, request: &Request) -> io::Result<Claim> {
    std::fs::create_dir_all(dir)?;
    let guard = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(LOCK_FILE))?;
    match guard.try_lock() {
        Ok(()) => {
            let requests = listen(dir)?;
            Ok(Claim::Primary { guard, requests })
        }
        Err(TryLockError::WouldBlock) => forward(dir, request).map(|()| Claim::Forwarded),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Senha do canal: impede que outro usuário da máquina mande pedidos.
fn token() -> String {
    // `RandomState` traz chaves aleatórias do sistema.
    let part = || RandomState::new().hash_one(std::process::id());
    format!("{:016x}{:016x}", part(), part())
}

fn listen(dir: &Path) -> io::Result<async_channel::Receiver<Request>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    let token = token();
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    write!(options.open(dir.join(PORT_FILE))?, "{port}\n{token}\n")?;

    let (sender, receiver) = async_channel::unbounded();
    std::thread::Builder::new()
        .name("single-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let Ok(request) = receive(&stream, &token) else {
                    continue;
                };
                if sender.send_blocking(request).is_err() {
                    break;
                }
                let _ = (&stream).write_all(b"ok\n");
            }
        })?;
    Ok(receiver)
}

fn receive(stream: &TcpStream, token: &str) -> io::Result<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut lines = BufReader::new(stream.take(64 * 1024)).lines();
    let mut line = || lines.next().ok_or(io::ErrorKind::UnexpectedEof)?;
    if line()? != token {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(serde_json::from_str(&line()?)?)
}

fn forward(dir: &Path, request: &Request) -> io::Result<()> {
    let message = serde_json::to_string(request)?;
    let attempt = || -> io::Result<()> {
        let info = std::fs::read_to_string(dir.join(PORT_FILE))?;
        let mut lines = info.lines();
        let port: u16 = lines
            .next()
            .and_then(|line| line.parse().ok())
            .ok_or(io::ErrorKind::InvalidData)?;
        let token = lines.next().ok_or(io::ErrorKind::InvalidData)?;
        let address = (Ipv4Addr::LOCALHOST, port).into();
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500))?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.write_all(format!("{token}\n{message}\n").as_bytes())?;
        let mut reply = String::new();
        BufReader::new(&stream).read_line(&mut reply)?;
        match reply.trim() {
            "ok" => Ok(()),
            _ => Err(io::ErrorKind::ConnectionRefused.into()),
        }
    };
    // A principal pode ainda estar subindo: insistir por dois segundos. O prazo
    // é por tempo porque cada tentativa contra uma porta morta já demora.
    let start = Instant::now();
    let mut result = attempt();
    while result.is_err() && start.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(50));
        result = attempt();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_claim_forwards_the_request_to_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let Claim::Primary { guard, requests } = claim(dir.path(), &Request::Activate).unwrap()
        else {
            panic!("a primeira deveria ser a principal");
        };
        let open = Request::Open(PathBuf::from("/notas/ç.md"));
        assert!(matches!(
            claim(dir.path(), &open).unwrap(),
            Claim::Forwarded
        ));
        assert_eq!(requests.recv_blocking().unwrap(), open);
        assert!(matches!(
            claim(dir.path(), &Request::Activate).unwrap(),
            Claim::Forwarded
        ));
        assert_eq!(requests.recv_blocking().unwrap(), Request::Activate);
        drop(guard);
        assert!(matches!(
            claim(dir.path(), &Request::Activate).unwrap(),
            Claim::Primary { .. }
        ));
    }

    #[test]
    fn a_connection_with_the_wrong_token_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let Claim::Primary {
            guard: _guard,
            requests,
        } = claim(dir.path(), &Request::Activate).unwrap()
        else {
            panic!("deveria ser a principal");
        };
        let info = std::fs::read_to_string(dir.path().join(PORT_FILE)).unwrap();
        let port: u16 = info.lines().next().unwrap().parse().unwrap();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        writeln!(stream, "errada\n\"Activate\"").unwrap();
        drop(stream);
        // O pedido legítimo seguinte é o primeiro a chegar.
        claim(dir.path(), &Request::Open("x".into())).unwrap();
        assert_eq!(requests.recv_blocking().unwrap(), Request::Open("x".into()));
    }
}

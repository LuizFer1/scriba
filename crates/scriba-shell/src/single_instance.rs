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
/// Tamanho máximo de uma mensagem; a leitura soma a linha da senha.
const MAX_MESSAGE: usize = 64 * 1024;
const TOKEN_ROOM: u64 = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    /// Só trazer a janela para a frente.
    Activate,
    Open(PathBuf),
    /// O servidor MCP gravou estas notas no disco: relê-las, sem trazer a janela.
    Changed(Vec<PathBuf>),
    /// Pedido de fora (link `scriba://` ou linha de comando) a executar na principal.
    Run(External),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct External {
    pub vault: PathBuf,
    pub action: Action,
    pub from_link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Open {
        target: String,
        create: bool,
        /// Linha (a partir de 1) a mostrar; ausente nos pedidos da 0.1.10.
        #[serde(default)]
        line: Option<u32>,
    },
    New {
        name: String,
        content: String,
    },
    Task {
        text: String,
        note: Option<String>,
        due: Option<String>,
    },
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

/// O pedido não cabe no canal (ver [`fits`]).
#[derive(Debug)]
pub struct TooLarge;

/// Se o pedido cabe no canal; o limite vale também numa partida a frio.
pub fn fits(request: &Request) -> bool {
    serde_json::to_string(request).is_ok_and(|message| message.len() <= MAX_MESSAGE)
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
    let mut lines = BufReader::new(stream.take(MAX_MESSAGE as u64 + TOKEN_ROOM)).lines();
    let mut line = || lines.next().ok_or(io::ErrorKind::UnexpectedEof)?;
    if line()? != token {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // Pedido de uma versão futura que esta não lê: ao menos acordar a janela.
    Ok(serde_json::from_str(&line()?).unwrap_or(Request::Activate))
}

/// Uma tentativa de entrega: conecta (500 ms) e espera o "ok" (2 s).
fn send_once(dir: &Path, message: &str) -> io::Result<()> {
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
        // Fechou sem responder: uma principal antiga que não lê o pedido.
        "" => Err(io::ErrorKind::UnexpectedEof.into()),
        _ => Err(io::ErrorKind::ConnectionRefused.into()),
    }
}

/// Entrega `request` à principal, se houver, numa única tentativa. Nunca vira
/// principal nem cria arquivo: serve ao servidor MCP. `false` = app fechado.
pub fn send_if_running(dir: &Path, request: &Request) -> io::Result<bool> {
    let guard = match OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.join(LOCK_FILE))
    {
        Ok(guard) => guard,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    match guard.try_lock() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => {
            let message = serde_json::to_string(request)?;
            if message.len() > MAX_MESSAGE {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            send_once(dir, &message).map(|()| true)
        }
        Err(TryLockError::Error(error)) => Err(error),
    }
}

fn forward(dir: &Path, request: &Request) -> io::Result<()> {
    let message = serde_json::to_string(request)?;
    if message.len() > MAX_MESSAGE {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let is_run = matches!(request, Request::Run(_));
    let attempt = || send_once(dir, &message);
    // A principal pode ainda estar subindo: insistir por dois segundos. O prazo
    // é por tempo porque cada tentativa contra uma porta morta já demora.
    let start = Instant::now();
    let mut result = attempt();
    while let Err(error) = &result {
        let old_primary = is_run && error.kind() == io::ErrorKind::UnexpectedEof;
        if old_primary || start.elapsed() >= Duration::from_secs(2) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        result = attempt();
    }
    match result {
        // Sem trava nem segunda instância: ao menos ativar a janela.
        Err(error) if is_run && error.kind() == io::ErrorKind::UnexpectedEof => {
            forward(dir, &Request::Activate)
        }
        other => other,
    }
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

    fn external(action: Action) -> Request {
        Request::Run(External {
            vault: "/cofre".into(),
            action,
            from_link: true,
        })
    }

    #[test]
    fn every_action_survives_a_round_trip() {
        let actions = [
            Action::Open {
                target: "Ideia ç".into(),
                create: true,
                line: Some(7),
            },
            Action::New {
                name: "Nova".into(),
                content: "corpo\n".into(),
            },
            Action::Task {
                text: "Pagar".into(),
                note: Some("Contas".into()),
                due: None,
            },
        ];
        for action in actions {
            let dir = tempfile::tempdir().unwrap();
            let Claim::Primary {
                guard: _guard,
                requests,
            } = claim(dir.path(), &Request::Activate).unwrap()
            else {
                panic!("deveria ser a principal");
            };
            let request = external(action);
            claim(dir.path(), &request).unwrap();
            assert_eq!(requests.recv_blocking().unwrap(), request);
        }
    }

    #[test]
    fn the_0_1_9_json_is_still_read() {
        assert_eq!(
            serde_json::from_str::<Request>("\"Activate\"").unwrap(),
            Request::Activate
        );
        assert_eq!(
            serde_json::from_str::<Request>("{\"Open\":\"/notas/ç.md\"}").unwrap(),
            Request::Open("/notas/ç.md".into())
        );
    }

    #[test]
    fn unknown_json_with_the_right_token_arrives_as_activate() {
        let dir = tempfile::tempdir().unwrap();
        let Claim::Primary {
            guard: _guard,
            requests,
        } = claim(dir.path(), &Request::Activate).unwrap()
        else {
            panic!("deveria ser a principal");
        };
        let info = std::fs::read_to_string(dir.path().join(PORT_FILE)).unwrap();
        let mut lines = info.lines();
        let port: u16 = lines.next().unwrap().parse().unwrap();
        let token = lines.next().unwrap();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        writeln!(stream, "{token}\n{{\"Futuro\":1}}").unwrap();
        assert_eq!(requests.recv_blocking().unwrap(), Request::Activate);
    }

    #[test]
    fn a_request_above_64_kib_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let big = external(Action::New {
            name: "n".into(),
            content: "x".repeat(65 * 1024),
        });
        let error = forward(dir.path(), &big).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn an_old_primary_that_closes_without_ok_gets_activate() {
        #[derive(Deserialize)]
        enum Old {
            Activate,
            #[allow(dead_code)]
            Open(PathBuf),
        }
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::fs::write(dir.path().join(PORT_FILE), format!("{port}\nsenha\n")).unwrap();
        let old = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for stream in listener.incoming().take(2).flatten() {
                let mut lines = BufReader::new(&stream).lines();
                let _token = lines.next();
                let json = lines.next().unwrap().unwrap();
                match serde_json::from_str::<Old>(&json) {
                    Ok(Old::Activate) => {
                        (&stream).write_all(b"ok\n").unwrap();
                        seen.push("Activate");
                    }
                    _ => seen.push("erro"),
                }
            }
            seen
        });
        let start = Instant::now();
        forward(
            dir.path(),
            &external(Action::Open {
                target: "a".into(),
                create: false,
                line: None,
            }),
        )
        .unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(old.join().unwrap(), ["erro", "Activate"]);
    }

    #[test]
    fn changed_survives_a_round_trip_and_open_without_line_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let Claim::Primary {
            guard: _guard,
            requests,
        } = claim(dir.path(), &Request::Activate).unwrap()
        else {
            panic!("deveria ser a principal");
        };
        let changed = Request::Changed(vec!["/cofre/a.md".into(), "/cofre/ç.md".into()]);
        claim(dir.path(), &changed).unwrap();
        assert_eq!(requests.recv_blocking().unwrap(), changed);
        let old = r#"{"Run":{"vault":"/v","action":{"Open":{"target":"a","create":false}},"from_link":false}}"#;
        let Request::Run(read) = serde_json::from_str(old).unwrap() else {
            panic!("deveria ser Run");
        };
        assert_eq!(
            read.action,
            Action::Open {
                target: "a".into(),
                create: false,
                line: None
            }
        );
    }

    #[test]
    fn send_if_running_without_a_primary_returns_false_and_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let request = Request::Changed(vec!["/a.md".into()]);
        assert!(!send_if_running(dir.path(), &request).unwrap());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        let missing = dir.path().join("nao-existe");
        assert!(!send_if_running(&missing, &request).unwrap());
        assert!(!missing.exists());
        // Com a trava solta (principal que fechou), também não vira principal.
        drop(claim(dir.path(), &Request::Activate).unwrap());
        assert!(!send_if_running(dir.path(), &request).unwrap());
    }

    #[test]
    fn send_if_running_delivers_to_the_primary() {
        let dir = tempfile::tempdir().unwrap();
        let Claim::Primary {
            guard: _guard,
            requests,
        } = claim(dir.path(), &Request::Activate).unwrap()
        else {
            panic!("deveria ser a principal");
        };
        let request = Request::Changed(vec!["/a.md".into()]);
        assert!(send_if_running(dir.path(), &request).unwrap());
        assert_eq!(requests.recv_blocking().unwrap(), request);
    }
}

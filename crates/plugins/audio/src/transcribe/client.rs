//! O lado do Scriba: abre o processo que transcreve, ouve o que ele diz e o
//! encerra quando não precisa mais.

use std::io::{self, BufReader, Write as _};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use super::worker::{Event, Job, listen};

/// O comando interno do executável.
pub const COMMAND: &str = "transcribe";

/// Quem transcreve.
pub trait Transcriber: Send + Sync {
    fn start(&self, job: &Job) -> io::Result<Running>;
}

/// Uma transcrição em andamento. Soltar encerra.
pub struct Running {
    /// O último é sempre [`Event::Done`] ou [`Event::Failed`].
    pub events: async_channel::Receiver<Event>,
    /// Encerra ao ser solto.
    pub process: Box<dyn Send>,
}

/// O próprio executável, noutro processo.
pub struct Process {
    program: PathBuf,
}

impl Process {
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        // Já pode ter acabado; esperar não deixa um processo morto na lista.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Transcriber for Process {
    fn start(&self, job: &Job) -> io::Result<Running> {
        // No Linux quem abre é o `nice`, que só reclamaria depois.
        if !self.program.is_file() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let mut child = Killed(self.spawn()?);
        let (Some(mut input), Some(output)) = (child.0.stdin.take(), child.0.stdout.take()) else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let mut line = serde_json::to_string(job)?;
        line.push('\n');
        input.write_all(line.as_bytes())?;
        let (send, events) = async_channel::unbounded();
        std::thread::Builder::new()
            .name("scriba-transcribe".into())
            .spawn(move || {
                listen(BufReader::new(output), |event| {
                    // Sem ninguém ouvindo, a transcrição foi cancelada.
                    let _ = send.send_blocking(event);
                });
            })?;
        // A entrada aberta mantém o processo vivo.
        Ok(Running {
            events,
            process: Box::new((input, child)),
        })
    }
}

impl Process {
    /// Em prioridade baixa e sem abrir um console.
    fn spawn(&self) -> io::Result<Child> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL: u32 = 0x4000;
            let mut command = Command::new(&self.program);
            command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL);
            piped(&mut command).spawn()
        }
        #[cfg(not(windows))]
        {
            let mut command = Command::new("nice");
            command.args(["-n", "10"]).arg(&self.program);
            match piped(&mut command).spawn() {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    piped(&mut Command::new(&self.program)).spawn()
                }
                started => started,
            }
        }
    }
}

fn piped(command: &mut Command) -> &mut Command {
    command
        .arg(COMMAND)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
}

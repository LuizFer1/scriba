use super::super::install;
use super::*;

/// Falha o enésimo `rename`.
struct Faulty {
    calls: Cell<usize>,
    fail_at: usize,
}

impl Files for Faulty {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.calls.set(self.calls.get() + 1);
        if self.calls.get() == self.fail_at {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        fs::rename(from, to)
    }
}

#[test]
fn a_swap_that_fails_halfway_leaves_the_old_executable_in_place() {
    for fail_at in [1, 2] {
        let setup = Setup::new(Platform::WindowsX64);
        setup.server.release("0.2.0", &secret(), b"new");
        setup.check("0.1.0").unwrap();
        let exe = setup.installed();
        let files = Faulty {
            calls: Cell::new(0),
            fail_at,
        };
        assert!(matches!(
            setup.apply("0.1.0", &exe, &files),
            Err(Error::Io(_))
        ));
        assert_eq!(read(&exe), "old", "falha no rename {fail_at}");
        assert!(!setup.dir.path().join("scriba.exe.new").exists());
        // Falha de disco não descarta o download: tenta na próxima abertura.
        assert!(!setup.nothing_staged());
    }
}

/// Um processo que roda `polls` olhadas e termina com `ok`, avisando (ou não)
/// que subiu.
struct Fake {
    polls: usize,
    ok: Option<bool>,
    report: Option<(PathBuf, Version)>,
    killed: std::rc::Rc<Cell<bool>>,
}

impl Child for Fake {
    fn exit(&mut self) -> io::Result<Option<bool>> {
        if self.polls > 0 {
            self.polls -= 1;
            return Ok(None);
        }
        if let Some((dir, version)) = self.report.take() {
            install::report_started(&dir, &version)?;
            return Ok(None);
        }
        Ok(self.ok)
    }

    fn kill(&mut self) {
        self.killed.set(true);
    }
}

fn swapped() -> (Setup, Applied) {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    setup.check("0.1.0").unwrap();
    let exe = setup.installed();
    let applied = setup.apply("0.1.0", &exe, &Disk).unwrap().unwrap();
    (setup, applied)
}

fn watch(setup: &Setup, applied: &Applied, child: io::Result<Fake>) -> Verdict {
    install::finish(
        &setup.state(),
        applied,
        |_| child.map(|child| Box::new(child) as Box<dyn Child>),
        &Disk,
        |_| {},
    )
    .unwrap()
}

#[test]
fn the_new_version_stays_once_it_reports_that_it_started() {
    let (setup, applied) = swapped();
    let child = Fake {
        polls: 3,
        ok: None,
        report: Some((setup.state(), applied.version.clone())),
        killed: Default::default(),
    };
    assert_eq!(watch(&setup, &applied, Ok(child)), Verdict::Started);
    assert_eq!(read(&applied.exe), "new");
    assert!(setup.nothing_staged());
    install::clean_leftovers(&applied.exe);
    assert!(!applied.previous.exists());
}

#[test]
fn a_new_version_that_does_not_start_is_rolled_back_and_not_taken_again() {
    let crashed = |ok| Fake {
        polls: 2,
        ok: Some(ok),
        report: None,
        killed: Default::default(),
    };
    let killed: std::rc::Rc<Cell<bool>> = Default::default();
    let hung = Fake {
        polls: 0,
        ok: None,
        report: None,
        killed: killed.clone(),
    };
    let cases = [
        Ok(crashed(false)),
        // Sair "bem" sem avisar também não conta.
        Ok(crashed(true)),
        Ok(hung),
        Err(io::ErrorKind::NotFound.into()),
    ];
    for child in cases {
        let (setup, applied) = swapped();
        assert_eq!(watch(&setup, &applied, child), Verdict::RolledBack);
        assert_eq!(read(&applied.exe), "old");
        assert!(!applied.previous.exists());
        assert!(setup.nothing_staged());
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Skipped(version("0.2.0"))
        );
        // Uma versão ainda mais nova volta a valer.
        setup.server.release("0.2.1", &secret(), b"fixed");
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Ready(version("0.2.1"))
        );
    }
    assert!(killed.get());
}

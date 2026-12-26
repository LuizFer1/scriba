use gpui_kit::{AppContext as _, Entity, TestAppContext};
use scriba_core::vault::VaultPath;

use super::{NoteReader, VaultScan};
use crate::workspace::fs::VaultFs;

struct Text(String);

/// Uma nota lida por dois donos, `um` e `dois`, com o mesmo leitor.
fn shared_reader(cx: &mut TestAppContext) -> (tempfile::TempDir, Entity<VaultScan>) {
    let vault = tempfile::tempdir().unwrap();
    std::fs::write(vault.path().join("a.md"), "um").unwrap();
    let fs = VaultFs::open(vault.path()).unwrap();
    let reader = NoteReader::new(|_, text| Text(text.to_owned()));
    let scan = cx.new(|_| VaultScan {
        readers: vec![("um", reader.clone()), ("dois", reader)],
        ..VaultScan::default()
    });
    scan.update(cx, |scan, cx| scan.reset(Some(fs), cx));
    (vault, scan)
}

/// Liga os donos `on` e relê, como o `runtime`; devolve se o conjunto mudou.
fn turn(cx: &mut TestAppContext, scan: &Entity<VaultScan>, on: &[&str]) -> bool {
    let changed = scan.update(cx, |scan, cx| {
        let changed = scan.set_active(|owner| on.contains(&owner), cx);
        scan.sync(vec![VaultPath::new("a.md").unwrap()], cx);
        changed
    });
    cx.run_until_parked();
    changed
}

/// Quantos arquivos foram abertos e os textos guardados.
fn read(cx: &mut TestAppContext, scan: &Entity<VaultScan>) -> (u64, Vec<String>) {
    scan.read_with(cx, |scan, _| {
        assert!(scan.is_ready());
        let texts = scan.facts::<Text>().map(|(_, fact)| fact.0.clone());
        (scan.files_read(), texts.collect())
    })
}

#[gpui_kit::test]
fn a_reader_shared_by_two_owners_runs_while_either_is_on(cx: &mut TestAppContext) {
    let (_vault, scan) = shared_reader(cx);
    assert!(turn(cx, &scan, &["um", "dois"]));
    assert_eq!(scan.read_with(cx, |scan, _| scan.active.len()), 1);
    assert_eq!(read(cx, &scan), (1, vec!["um".to_owned()]));

    assert!(!turn(cx, &scan, &["dois"]));
    assert_eq!(read(cx, &scan), (1, vec!["um".to_owned()]));

    let revision = scan.read_with(cx, |scan, _| scan.revision());
    assert!(turn(cx, &scan, &[]));
    assert_eq!(read(cx, &scan), (0, vec![]));
    assert!(scan.read_with(cx, |scan, _| scan.revision()) > revision);

    assert!(turn(cx, &scan, &["um"]));
    assert_eq!(read(cx, &scan), (1, vec!["um".to_owned()]));
}

#[gpui_kit::test]
fn without_active_readers_no_file_is_opened(cx: &mut TestAppContext) {
    let (_vault, scan) = shared_reader(cx);
    assert!(!turn(cx, &scan, &[]));
    scan.update(cx, |scan, cx| {
        scan.put(&VaultPath::new("a.md").unwrap(), "outro", cx);
    });
    assert_eq!(read(cx, &scan), (0, vec![]));
}

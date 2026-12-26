//! A leitura das notas, sem janela: cada arquivo é aberto uma vez só, qualquer
//! que seja o número de leitores.

use super::*;
use scriba_app::views::vault_scan::{NoteReader, VaultScan};
use scriba_app::workspace::fs::VaultFs;

struct Plain(String);
struct Shouted(String);

#[gpui_kit::test]
fn each_note_is_read_once_and_handed_to_every_reader(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    let notes = [("a.md", "um"), ("b.md", "dois"), ("c.md", "tres")];
    write_notes(vault.path(), &notes);
    let paths: Vec<VaultPath> = notes
        .iter()
        .map(|(path, _)| VaultPath::new(path).unwrap())
        .collect();
    let fs = VaultFs::open(vault.path()).unwrap();
    let scan = cx.new(|_| {
        VaultScan::new(vec![
            NoteReader::new(|_, text| Plain(text.to_owned())),
            NoteReader::new(|_, text| Shouted(text.to_uppercase())),
        ])
    });
    scan.update(cx, |scan, cx| {
        scan.reset(Some(fs), cx);
        scan.sync(paths.clone(), cx);
    });
    cx.run_until_parked();
    scan.read_with(cx, |scan, _| {
        assert_eq!(scan.files_read(), 3);
        let plain: Vec<&str> = scan
            .facts::<Plain>()
            .map(|(_, fact)| fact.0.as_str())
            .collect();
        assert_eq!(plain, ["um", "dois", "tres"]);
        let shouted: Vec<&str> = scan
            .facts::<Shouted>()
            .map(|(_, fact)| fact.0.as_str())
            .collect();
        assert_eq!(shouted, ["UM", "DOIS", "TRES"]);
    });

    // Outro tamanho: a mudança vale mesmo sem a hora do arquivo mudar.
    write_notes(vault.path(), &[("b.md", "dois e meio")]);
    scan.update(cx, |scan, cx| scan.sync(paths, cx));
    cx.run_until_parked();
    assert_eq!(scan.read_with(cx, |scan, _| scan.files_read()), 4);
}

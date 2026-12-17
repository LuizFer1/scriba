use super::*;

const NOTE: &str = "# Relatório\n\n%%segredo%%\n\nTexto ==realçado== aqui.\n\n![[parte]]\n\n![[foto.png]]\n\n```query\ntag:#x\n```\n\n```tasks\nnot done\n```\n";

/// Um PNG de 1x1 pixel.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

fn files_in(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

#[gpui_kit::test]
fn export_writes_only_the_destination_with_the_blocks_as_they_are_now(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("nota.md", NOTE),
        ("parte.md", "Trecho embutido.\n"),
        ("a.md", "um #x qualquer\n- [ ] fazer a tarefa\n"),
    ]);
    std::fs::write(dir.path().join("foto.png"), PNG).unwrap();
    let path = dir.path().join("nota.md");
    let (bytes, modified) = (
        std::fs::read(&path).unwrap(),
        std::fs::metadata(&path).unwrap().modified().unwrap(),
    );
    let before = files_in(dir.path());
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "nota.md");
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("nota.html");
    let note = scriba_core::vault::VaultPath::new("nota.md").unwrap();
    let result = shell.read_with(cx, |shell, cx| shell.export_html_to(&note, &dest, cx));
    assert!(result.is_ok());
    let html = std::fs::read_to_string(&dest).unwrap();
    assert!(html.contains("<mark>"));
    assert!(html.contains("Trecho embutido."));
    assert!(html.contains("data:image/png;base64,"));
    assert!(html.contains("<li>a</li>"), "resultado da query");
    assert!(html.contains("fazer a tarefa"), "resultado do bloco tasks");
    assert!(!html.contains("%%") && !html.contains("segredo"));
    assert!(!html.contains("src=\"http"));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        modified
    );
    assert_eq!(files_in(dir.path()), before);
    assert_eq!(files_in(out.path()), ["nota.html"]);
}

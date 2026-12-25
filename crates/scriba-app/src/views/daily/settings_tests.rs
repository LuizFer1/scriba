use scriba_core::vault::VaultPath;

use super::{folder_prefix, is_inside, tokens_in};

#[test]
fn a_code_that_comes_back_is_listed_once() {
    assert_eq!(tokens_in("DD-MM/DD"), ["DD", "MM"]);
    assert_eq!(tokens_in("YYYY/YYYY-MM"), ["YYYY", "MM"]);
    assert_eq!(tokens_in("YY-YYYY"), ["YY", "YYYY"]);
    assert!(tokens_in("nota").is_empty());
}

#[test]
fn the_templates_folder_accepts_what_the_user_typed() {
    let note = VaultPath::new("Templates/Diário.md").expect("caminho válido");
    for typed in ["Templates", " templates/ ", "Templates\\", "/TEMPLATES"] {
        assert!(is_inside(&note, &folder_prefix(typed)), "{typed}");
    }
    assert!(!is_inside(&note, &folder_prefix("Temp")));
    // Sem pasta, o seletor mostra o vault inteiro.
    assert!(is_inside(&note, &folder_prefix(" ")));
}

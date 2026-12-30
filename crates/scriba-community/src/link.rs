//! O endereço de um `link` de um plugin.

use crate::permission::is_public_name;

const MAX: usize = 2048;

/// O domínio de um endereço que se pode abrir: `https`, sem usuário, porta nem
/// letra que faça um site parecer outro.
pub fn site(address: &str) -> Option<&str> {
    // As letras invisíveis viram o resto do endereço ao contrário.
    let hidden = |c| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let plain = |c: char| !c.is_whitespace() && !c.is_control() && !hidden(c) && c != '\\';
    let rest = address.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    (address.len() <= MAX && address.chars().all(plain) && is_public_name(host)).then_some(host)
}

#[cfg(test)]
mod tests {
    use super::site;

    #[test]
    fn the_site_is_the_one_that_opens() {
        assert_eq!(site("https://exemplo.org"), Some("exemplo.org"));
        assert_eq!(site("https://a.exemplo.org/x?q=á#b"), Some("a.exemplo.org"));
        for address in [
            "http://exemplo.org",
            "https://banco.com@mal.example/",
            "https://exemplo.org:8080/",
            "https://exemplo.org\\@mal.example/",
            "https://192.168.0.1/",
            "https://bаnco.com/",
            "https://exemplo.org/a b",
            "https://exemplo.org/\u{202e}",
            "file:///c:/a",
            "ms-settings:sound",
            "javascript:alert(1)",
            "nota.md",
        ] {
            assert_eq!(site(address), None, "{address}");
        }
        assert_eq!(
            site(&format!("https://exemplo.org/{}", "a".repeat(2048))),
            None
        );
    }
}

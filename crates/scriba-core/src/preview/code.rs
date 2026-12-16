//! Conteúdo de um bloco de código cercado.

fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

/// Devolve o bloco sem a cerca de abertura e, se houver, a de fechamento.
/// Um bloco que não começa com cerca volta intacto.
pub fn code_body(block: &str) -> &str {
    let Some((first, rest)) = block.split_once('\n') else {
        return if is_fence(block) { "" } else { block };
    };
    if !is_fence(first) {
        return block;
    }
    let content = rest.strip_suffix('\n').unwrap_or(rest);
    let last_start = content.rfind('\n').map_or(0, |i| i + 1);
    if is_fence(&content[last_start..]) {
        &rest[..last_start]
    } else {
        rest
    }
}

#[cfg(test)]
mod tests {
    use super::code_body;

    #[test]
    fn strips_backtick_fences() {
        assert_eq!(code_body("```\na\nb\n```\n"), "a\nb\n");
        assert_eq!(code_body("```\na\nb\n```"), "a\nb\n");
    }

    #[test]
    fn strips_tilde_fences_and_language() {
        assert_eq!(code_body("~~~\nx\n~~~"), "x\n");
        assert_eq!(code_body("```rust\nfn f() {}\n```\n"), "fn f() {}\n");
    }

    #[test]
    fn keeps_body_when_closing_fence_is_missing() {
        assert_eq!(code_body("```\na\nb\n"), "a\nb\n");
        assert_eq!(code_body("```\n"), "");
    }

    #[test]
    fn handles_indented_fences() {
        assert_eq!(code_body("  ```\n  a\n  ```\n"), "  a\n");
    }

    #[test]
    fn handles_crlf() {
        assert_eq!(code_body("```\r\na\r\n```\r\n"), "a\r\n");
    }

    #[test]
    fn leaves_unfenced_text() {
        assert_eq!(code_body("a\nb\n"), "a\nb\n");
    }
}

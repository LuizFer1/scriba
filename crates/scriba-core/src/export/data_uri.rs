//! Imagens embutidas como `data:` e o base64 que elas pedem.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 do RFC 4648, com preenchimento `=`.
pub(super) fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                let index = (group >> (18 - 6 * i)) & 63;
                out.push(char::from(ALPHABET[index as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Tipo MIME de uma imagem pela extensão do nome.
pub fn image_mime(name: &str) -> Option<&'static str> {
    let (_, extension) = name.rsplit_once('.')?;
    Some(match extension.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        _ => return None,
    })
}

/// `<img>` com a imagem dentro do `src`; `alt` já vem escapado.
pub(super) fn img_tag(mime: &str, bytes: &[u8], alt: &str, width: Option<u32>) -> String {
    let width = width.map(|w| format!(" width=\"{w}\"")).unwrap_or_default();
    format!(
        "<img src=\"data:{mime};base64,{}\" alt=\"{alt}\"{width}>",
        base64(bytes)
    )
}

//! O tamanho que um texto compactado do `lz-string` terá, sem o descompactar:
//! a saída pode crescer com o quadrado da entrada, e o `lz-str` não tem teto.

/// O valor de cada letra do base64. O `=` não tem bit nenhum dos seis.
fn sextet(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        b'=' => Some(64),
        _ => None,
    }
}

/// Se a saída passa de `max` unidades de UTF-16. Um texto estragado não passa:
/// quem diz que ele está estragado é o `lz-str`.
pub(super) fn exceeds(packed: &str, max: usize) -> bool {
    scan(packed, max) == Some(true)
}

/// Percorre os códigos como o `lz-str`, guardando só o tamanho de cada entrada
/// do dicionário. `None` se o texto acaba antes da hora.
fn scan(packed: &str, max: usize) -> Option<bool> {
    let mut bits = packed
        .bytes()
        .filter_map(sextet)
        .flat_map(|value| (0..6).rev().map(move |at| usize::from(value >> at & 1)));
    let mut read =
        |width: u32| (0..width).try_fold(0usize, |number, at| Some(number | bits.next()? << at));
    // Os códigos 0 e 1 trazem uma letra, de 8 ou 16 bits; o 2 é o fim.
    let first = read(2)?;
    if first > 1 {
        return Some(false);
    }
    read(if first == 0 { 8 } else { 16 })?;
    let mut sizes = vec![1usize; 4];
    let (mut width, mut left) = (3u32, 4u64);
    let (mut previous, mut total) = (1usize, 1usize);
    // Conta um código usado; a cada dobra do dicionário, eles ganham um bit.
    let grow = |width: &mut u32, left: &mut u64| {
        *left -= 1;
        if *left == 0 {
            *left = 1 << *width;
            *width += 1;
        }
    };
    loop {
        let mut code = read(width)?;
        match code {
            0 | 1 => {
                read(if code == 0 { 8 } else { 16 })?;
                code = sizes.len();
                sizes.push(1);
                grow(&mut width, &mut left);
            }
            2 => return Some(false),
            _ => {}
        }
        let size = match sizes.get(code) {
            Some(&size) => size,
            None if code == sizes.len() => previous + 1,
            None => return Some(false),
        };
        total += size;
        if total > max {
            return Some(true);
        }
        sizes.push(previous + 1);
        previous = size;
        grow(&mut width, &mut left);
    }
}

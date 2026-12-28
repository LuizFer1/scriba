//! As chaves de `index`, que dizem a ordem dos elementos no formato do
//! Excalidraw: o `fractional-indexing` (CC0), em base 62.

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/// A menor parte inteira: abaixo dela só há frações.
const SMALLEST: &str = "A00000000000000000000000000";

fn value(digit: u8) -> usize {
    DIGITS.iter().position(|&one| one == digit).unwrap_or(0)
}

fn digit(value: usize) -> char {
    char::from(*DIGITS.get(value).unwrap_or(&b'0'))
}

/// O tamanho da parte inteira, que a primeira letra diz.
fn head_length(head: u8) -> Option<usize> {
    match head {
        b'a'..=b'z' => Some(usize::from(head - b'a') + 2),
        b'A'..=b'Z' => Some(usize::from(b'Z' - head) + 2),
        _ => None,
    }
}

/// A chave separada em parte inteira e fração, se é uma chave.
fn parts(key: &str) -> Option<(&str, &str)> {
    let valid = key.bytes().all(|one| one.is_ascii_alphanumeric());
    let length = head_length(*key.as_bytes().first()?)?;
    let (integer, fraction) = key.split_at_checked(length).filter(|_| valid)?;
    (!fraction.ends_with('0') && key != SMALLEST).then_some((integer, fraction))
}

pub(super) fn valid(key: &str) -> bool {
    parts(key).is_some()
}

/// Uma fração entre `a` e `b`; `b` ausente é o fim.
fn midpoint(a: &str, b: Option<&str>) -> String {
    if let Some(b) = b {
        let padded = a.bytes().chain(std::iter::repeat(b'0'));
        let common = padded.zip(b.bytes()).take_while(|(a, b)| a == b).count();
        if common > 0 {
            let (same, rest) = b.split_at(common.min(b.len()));
            let a = a.get(common..).unwrap_or_default();
            return format!("{same}{}", midpoint(a, Some(rest)));
        }
    }
    let low = a.bytes().next().map_or(0, value);
    let high = b.and_then(|b| b.bytes().next()).map_or(62, value);
    if high > low + 1 {
        return digit((low + high).div_ceil(2)).to_string();
    }
    match b {
        Some(b) if b.len() > 1 => b.chars().take(1).collect(),
        _ => {
            let rest = a.get(1..).unwrap_or_default();
            format!("{}{}", digit(low), midpoint(rest, None))
        }
    }
}

/// A parte inteira seguinte (`up`) ou anterior. `None` no fim do alfabeto.
fn step(integer: &str, up: bool) -> Option<String> {
    let mut all = integer.bytes();
    let head = all.next()?;
    let mut digits: Vec<usize> = all.map(value).collect();
    // O "vai um": os dígitos do fim que dão a volta.
    let (full, empty) = if up { (61, 0) } else { (0, 61) };
    let mut carry = true;
    for one in digits.iter_mut().rev() {
        if *one == full {
            *one = empty;
        } else {
            *one = if up { *one + 1 } else { *one - 1 };
            carry = false;
            break;
        }
    }
    let mut head = head;
    if carry {
        // De `Z` se passa a `a`, e de `a` a `Z`.
        head = match (up, head) {
            (true, b'Z') => return Some("a0".into()),
            (false, b'a') => return Some("Zz".into()),
            (true, b'z') | (false, b'A') => return None,
            (true, _) => head + 1,
            (false, _) => head - 1,
        };
        digits.resize(head_length(head)? - 1, empty);
    }
    let digits: String = digits.into_iter().map(digit).collect();
    Some(format!("{}{digits}", char::from(head)))
}

/// Uma chave entre `a` e `b`; ausente é a ponta da lista. `None` se as duas não
/// são chaves em ordem.
pub(super) fn between(a: Option<&str>, b: Option<&str>) -> Option<String> {
    if let (Some(a), Some(b)) = (a, b)
        && a >= b
    {
        return None;
    }
    match (a, b) {
        (None, None) => Some("a0".into()),
        (None, Some(b)) => {
            let (integer, fraction) = parts(b)?;
            if integer == SMALLEST {
                Some(format!("{integer}{}", midpoint("", Some(fraction))))
            } else if !fraction.is_empty() {
                Some(integer.to_owned())
            } else {
                step(integer, false)
            }
        }
        (Some(a), None) => {
            let (integer, fraction) = parts(a)?;
            step(integer, true).or_else(|| Some(format!("{integer}{}", midpoint(fraction, None))))
        }
        (Some(a), Some(b)) => {
            let ((low, left), (high, right)) = (parts(a)?, parts(b)?);
            if low == high {
                return Some(format!("{low}{}", midpoint(left, Some(right))));
            }
            match step(low, true)? {
                next if next.as_str() < b => Some(next),
                _ => Some(format!("{low}{}", midpoint(left, None))),
            }
        }
    }
}

/// `count` chaves em ordem entre `a` e `b`, curtas mesmo quando são milhares.
/// Nenhuma, se as duas não são chaves em ordem.
pub(super) fn many(a: Option<&str>, b: Option<&str>, count: usize) -> Vec<String> {
    let mut keys = Vec::with_capacity(count);
    fill(a, b, count, &mut keys);
    if keys.len() < count {
        keys.clear();
    }
    keys
}

fn fill(a: Option<&str>, b: Option<&str>, count: usize, keys: &mut Vec<String>) {
    if b.is_none() {
        // Sem chave depois, cada uma é a seguinte da anterior.
        let mut last = a.map(str::to_owned);
        for _ in 0..count {
            last = between(last.as_deref(), None);
            keys.extend(last.clone());
        }
    } else if count > 0
        && let Some(middle) = between(a, b)
    {
        let before = count / 2;
        fill(a, Some(&middle), before, keys);
        keys.push(middle.clone());
        fill(Some(&middle), b, count - before - 1, keys);
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{between, many, valid};

    #[test]
    fn thousands_of_keys_are_short_and_in_order() {
        for (a, b) in [
            (None, None),
            (Some("a0"), None),
            (None, Some("a0")),
            (Some("a0"), Some("a1")),
        ] {
            let keys = many(a, b, 20_000);
            assert_eq!(keys.len(), 20_000);
            assert!(keys.iter().all(|key| valid(key) && key.len() < 12));
            let low = a.map(str::to_owned).into_iter();
            let all: Vec<String> = low.chain(keys).chain(b.map(str::to_owned)).collect();
            assert!(all.windows(2).all(|pair| pair[0] < pair[1]), "{a:?} {b:?}");
        }
        assert!(many(Some("a1"), Some("a0"), 3).is_empty());
    }

    #[test]
    fn keys_are_the_ones_of_fractional_indexing() {
        for (a, b, key) in [
            (None, None, "a0"),
            (Some("a0"), None, "a1"),
            (None, Some("a0"), "Zz"),
            (Some("a0"), Some("a1"), "a0V"),
            (Some("a1"), Some("a2"), "a1V"),
            (Some("a0V"), Some("a1"), "a0l"),
            (Some("Zz"), Some("a0"), "ZzV"),
            (Some("az"), None, "b00"),
            (None, Some("b00"), "az"),
        ] {
            assert_eq!(between(a, b).as_deref(), Some(key), "{a:?} {b:?}");
        }
        assert_eq!(between(Some("a1"), Some("a0")), None);
        assert!(!valid("a") && !valid("a00") && !valid("é0"));
    }

    #[test]
    fn a_key_always_fits_between_two_others() {
        let (mut low, high) = ("a0".to_owned(), "a1".to_owned());
        for _ in 0..200 {
            let key = between(Some(&low), Some(&high)).unwrap();
            assert!(low < key && key < high && valid(&key), "{low} {key}");
            low = key;
        }
    }
}

//! Normalização para comparar sem diferenciar maiúsculas nem acentos. Cobre o
//! alfabeto latino (pré-composto e com acentos combinantes) e não cria nem
//! remove quebras de linha.

pub(super) fn is_combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// Letra sem acento, para letras latinas minúsculas.
fn base(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ŧ' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

fn fold_char(c: char, mut push: impl FnMut(char)) {
    if c.is_ascii() {
        push(c.to_ascii_lowercase());
    } else {
        for lower in c.to_lowercase().filter(|&l| !is_combining(l)) {
            push(base(lower));
        }
    }
}

pub(super) fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars() {
        fold_char(c, |f| folded.push(f));
    }
    folded
}

/// Texto normalizado que lembra de onde veio cada byte.
pub(super) struct Folded<'a> {
    original: &'a str,
    pub text: String,
    /// Para cada byte de `text`, o início do caractere de origem.
    origin: Vec<usize>,
}

impl<'a> Folded<'a> {
    pub fn new(original: &'a str) -> Self {
        let mut text = String::with_capacity(original.len());
        let mut origin = Vec::with_capacity(original.len());
        for (at, c) in original.char_indices() {
            fold_char(c, |f| {
                text.push(f);
                origin.resize(text.len(), at);
            });
        }
        Self {
            original,
            text,
            origin,
        }
    }

    /// Intervalo no original de um trecho não vazio de `text`, com os acentos
    /// combinantes que o seguem.
    pub fn source_range(&self, start: usize, end: usize) -> std::ops::Range<usize> {
        let last = self.origin[end - 1];
        let mut stop = last;
        for (i, c) in self.original[last..].chars().enumerate() {
            if i > 0 && !is_combining(c) {
                break;
            }
            stop += c.len_utf8();
        }
        self.origin[start]..stop
    }

    /// Todas as ocorrências dos termos, no original, unindo as que se tocam.
    pub fn find_all(&self, terms: &[String]) -> Vec<std::ops::Range<usize>> {
        let mut ranges: Vec<_> = terms
            .iter()
            .flat_map(|term| {
                self.text
                    .match_indices(term.as_str())
                    .map(|(i, found)| self.source_range(i, i + found.len()))
            })
            .collect();
        ranges.sort_by_key(|r| (r.start, r.end));
        ranges.dedup_by(|next, kept| {
            let overlap = next.start < kept.end;
            if overlap {
                kept.end = kept.end.max(next.end);
            }
            overlap
        });
        ranges
    }
}

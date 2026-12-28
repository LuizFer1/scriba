//! Em que pontos o áudio é cortado e o que se aproveita do texto de cada pedaço.
//! O motor não diz quanto falta: em blocos, o progresso anda e o que já saiu
//! não se perde.

/// Amostras por segundo que o motor espera, em mono.
pub const RATE: usize = 16_000;
/// O corte fica entre estes dois pontos.
pub const SHORTEST: usize = 20 * RATE;
pub const LONGEST: usize = 35 * RATE;
/// O trecho cujo silêncio se compara.
const WINDOW: usize = RATE / 5;
/// Abaixo desta média (-60 dB) não há voz, e o modelo inventaria uma frase.
const QUIET: f32 = 1e-6;
/// Repetir mais que isto não é fala, é o modelo em laço.
const REPEATS: usize = 5;
/// A frase mais comprida, em palavras, que se procura em laço.
const PHRASE: usize = 12;

/// O volume de `sound`: a média dos quadrados.
pub fn energy(sound: &[f32]) -> f32 {
    sound.iter().map(|sample| sample * sample).sum::<f32>() / sound.len().max(1) as f32
}

/// Onde cortar `sound`: no meio do trecho mais quieto. O que cabe num bloco só
/// não é cortado.
pub fn cut(sound: &[f32]) -> usize {
    if sound.len() <= LONGEST {
        return sound.len();
    }
    (SHORTEST..=LONGEST - WINDOW)
        .step_by(RATE / 100)
        .map(|at| (at, energy(&sound[at..at + WINDOW])))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map_or(LONGEST, |(at, _)| at + WINDOW / 2)
}

/// Nenhum trecho de `sound` tem volume de voz.
pub fn is_silent(sound: &[f32]) -> bool {
    sound.chunks(WINDOW).all(|part| energy(part) < QUIET)
}

/// `text` sem as frases que o modelo repetiu em laço: fica uma de cada.
pub fn without_loops(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (mut kept, mut at) = (Vec::with_capacity(words.len()), 0);
    while at < words.len() {
        let rest = &words[at..];
        let looped = (1..=PHRASE.min(rest.len())).find_map(|size| {
            let phrase = &rest[..size];
            let times = rest.chunks(size).take_while(|next| *next == phrase).count();
            (times > REPEATS).then_some((size, times))
        });
        let (size, times) = looped.unwrap_or((1, 1));
        kept.extend_from_slice(&rest[..size]);
        at += size * times;
    }
    kept.join(" ")
}

/// Junta o texto de um bloco ao que já saiu. O bloco que termina uma frase
/// termina o parágrafo.
pub fn append(all: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    if !all.is_empty() {
        let ended = all.ends_with(['.', '?', '!', '…', '。', '？', '！']) && !all.ends_with("...");
        all.push_str(if ended { "\n\n" } else { " " });
    }
    all.push_str(text);
}

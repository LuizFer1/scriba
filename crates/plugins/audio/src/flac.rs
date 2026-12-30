//! Compacta o WAV da gravação em FLAC, quadro a quadro, sem o arquivo
//! inteiro na memória. O de uma reunião leva uma marca nos comentários, que
//! continua com ele se o arquivo mudar de nome.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use flacenc::component::{BitRepr, StreamInfo};
use flacenc::constant::MIN_BLOCK_SIZE;
use flacenc::error::Verify as _;
use flacenc::source::{Fill as _, FrameBuf};

use crate::wav::WavReader;

/// A marca de uma reunião: o microfone no canal esquerdo e o som do computador
/// no direito.
const MEETING: &str = "SCRIBA_RECORDING=meeting";
/// Os tipos de bloco do cabeçalho que interessam aqui.
const STREAMINFO: u8 = 0;
const COMMENTS: u8 = 4;
/// O bit do último bloco do cabeçalho.
const LAST: u8 = 0x80;

/// Grava em `dest` o som de `wav`. `dest` só aparece inteiro.
pub fn encode(wav: &Path, dest: &Path) -> io::Result<()> {
    let mut source = WavReader::open(wav)?;
    if source.frames == 0 {
        let message = "the recording has no sound";
        return Err(io::Error::new(io::ErrorKind::InvalidData, message));
    }
    scriba_core::atomic::write_atomic_with(dest, |file| write_stream(&mut source, file))
}

fn write_stream(source: &mut WavReader, out: &mut File) -> io::Result<()> {
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|(_, error)| io::Error::other(error.to_string()))?;
    let block = config.block_size;
    let channels = usize::from(source.channels);
    let meeting = source.is_meeting();
    let mut info = StreamInfo::new(source.rate as usize, channels, 16).map_err(other)?;
    // O cabeçalho tem tamanho fixo: vai vazio agora e é regravado no fim.
    out.write_all(&header(&info, meeting)?)?;
    let mut total = 0;
    for number in 0.. {
        let mut samples: Vec<i32> = source.read(block)?.into_iter().map(i32::from).collect();
        if samples.is_empty() {
            break;
        }
        // O FLAC não aceita quadro menor; o que falta vira silêncio.
        samples.resize(samples.len().max(MIN_BLOCK_SIZE * channels), 0);
        let frames = samples.len() / channels;
        total += frames;
        let mut buffer = FrameBuf::with_size(channels, frames).map_err(other)?;
        buffer.fill_interleaved(&samples).map_err(other)?;
        let frame =
            flacenc::encode_fixed_size_frame(&config, &buffer, number, &info).map_err(other)?;
        info.update_frame_info(&frame);
        out.write_all(&bytes(&frame)?)?;
    }
    info.set_total_samples(total);
    // O leitor só aceita quadros de tamanho fixo com mínimo igual ao máximo.
    info.set_block_sizes(block, block).map_err(other)?;
    out.seek(SeekFrom::Start(0))?;
    out.write_all(&header(&info, meeting)?)
}

/// O começo do arquivo: o formato do som e, numa reunião, a marca dela.
fn header(info: &StreamInfo, meeting: bool) -> io::Result<Vec<u8>> {
    let mut blocks = vec![(STREAMINFO, bytes(info)?)];
    if meeting {
        blocks.push((COMMENTS, comments()));
    }
    let last = blocks.len() - 1;
    let mut header = b"fLaC".to_vec();
    for (at, (kind, body)) in blocks.into_iter().enumerate() {
        header.push(if at == last { kind | LAST } else { kind });
        header.extend((body.len() as u32).to_be_bytes().iter().skip(1));
        header.extend(body);
    }
    Ok(header)
}

/// O bloco de comentários: o programa que gravou, quantos são e a marca.
fn comments() -> Vec<u8> {
    let mut body = text("Scriba");
    body.extend(1u32.to_le_bytes());
    body.extend(text(MEETING));
    body
}

/// `text` como os comentários o guardam, com o tamanho na frente.
fn text(text: &str) -> Vec<u8> {
    let mut bytes = (text.len() as u32).to_le_bytes().to_vec();
    bytes.extend(text.as_bytes());
    bytes
}

/// Se `path` é o FLAC de uma reunião. O decodificador não mostra os
/// comentários.
pub fn is_meeting(path: &Path) -> bool {
    File::open(path).is_ok_and(|file| has_mark(BufReader::new(file)).unwrap_or(false))
}

fn has_mark(mut file: impl Read) -> io::Result<bool> {
    let mut start = [0; 4];
    file.read_exact(&mut start)?;
    if start != *b"fLaC" {
        return Ok(false);
    }
    loop {
        file.read_exact(&mut start)?;
        let [kind, size @ ..] = start;
        let size = u32::from_be_bytes([0, size[0], size[1], size[2]]);
        let mut block = Vec::new();
        file.by_ref().take(size.into()).read_to_end(&mut block)?;
        if kind & !LAST == COMMENTS {
            let mark = text(MEETING);
            let mut parts = block.windows(mark.len());
            // Outros programas mudam a caixa do nome.
            return Ok(parts.any(|part| part.eq_ignore_ascii_case(&mark)));
        }
        if kind & LAST != 0 {
            return Ok(false);
        }
    }
}

fn bytes(component: &impl BitRepr) -> io::Result<Vec<u8>> {
    let mut sink = flacenc::bitsink::ByteSink::new();
    component.write(&mut sink).map_err(other)?;
    Ok(sink.as_slice().to_vec())
}

fn other(error: impl std::fmt::Debug) -> io::Error {
    io::Error::other(format!("{error:?}"))
}

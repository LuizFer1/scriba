//! Compacta o WAV da gravação em FLAC, quadro a quadro, sem o arquivo
//! inteiro na memória.

use std::fs::File;
use std::io::{self, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use flacenc::component::{BitRepr, StreamInfo};
use flacenc::constant::MIN_BLOCK_SIZE;
use flacenc::error::Verify as _;
use flacenc::source::{Fill as _, FrameBuf};

use crate::wav::WavReader;

/// Grava em `dest` o som de `wav`. `dest` só aparece inteiro.
pub fn encode(wav: &Path, dest: &Path) -> io::Result<()> {
    let mut source = WavReader::open(wav)?;
    if source.samples == 0 {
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
    let mut info = StreamInfo::new(source.rate as usize, 1, 16).map_err(other)?;
    // O cabeçalho tem tamanho fixo: vai vazio agora e é regravado no fim.
    out.write_all(&header(&info)?)?;
    let mut total = 0;
    for number in 0.. {
        let mut samples: Vec<i32> = source.read(block)?.into_iter().map(i32::from).collect();
        if samples.is_empty() {
            break;
        }
        // O FLAC não aceita quadro menor; o que falta vira silêncio.
        samples.resize(samples.len().max(MIN_BLOCK_SIZE), 0);
        total += samples.len();
        let mut buffer = FrameBuf::with_size(1, samples.len()).map_err(other)?;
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
    out.write_all(&header(&info)?)
}

/// A marca do formato e o bloco STREAMINFO, o único.
fn header(info: &StreamInfo) -> io::Result<Vec<u8>> {
    let body = bytes(info)?;
    let mut header = b"fLaC".to_vec();
    header.push(0x80);
    header.extend((body.len() as u32).to_be_bytes().iter().skip(1));
    header.extend(body);
    Ok(header)
}

fn bytes(component: &impl BitRepr) -> io::Result<Vec<u8>> {
    let mut sink = flacenc::bitsink::ByteSink::new();
    component.write(&mut sink).map_err(other)?;
    Ok(sink.as_slice().to_vec())
}

fn other(error: impl std::fmt::Debug) -> io::Error {
    io::Error::other(format!("{error:?}"))
}

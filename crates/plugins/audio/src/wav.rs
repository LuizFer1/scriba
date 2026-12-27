//! WAV mono de 16 bits, o temporário da gravação. O tamanho do arquivo vale
//! mais que o cabeçalho: cortado em qualquer ponto, o que ficou é lido.

use std::fs::File;
use std::io::{self, Read as _, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

const HEADER: u64 = 44;
const SAMPLE: u64 = 2;

pub struct WavWriter<W> {
    out: W,
    rate: u32,
    bytes: u32,
}

impl<W: Write + Seek> WavWriter<W> {
    pub fn new(mut out: W, rate: u32) -> io::Result<Self> {
        out.write_all(&header(rate, 0))?;
        Ok(Self {
            out,
            rate,
            bytes: 0,
        })
    }

    pub fn write(&mut self, samples: &[i16]) -> io::Result<()> {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.out.write_all(&bytes)?;
        self.bytes = self.bytes.saturating_add(bytes.len() as u32);
        Ok(())
    }

    /// Declara no cabeçalho o que já foi escrito.
    pub fn update_header(&mut self) -> io::Result<()> {
        self.out.seek(SeekFrom::Start(0))?;
        let written = self.out.write_all(&header(self.rate, self.bytes));
        // De volta ao fim mesmo na falha, para o que vier não cobrir o som.
        self.out.seek(SeekFrom::End(0))?;
        written?;
        self.out.flush()
    }
}

fn header(rate: u32, bytes: u32) -> Vec<u8> {
    let mut header = Vec::with_capacity(HEADER as usize);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&bytes.saturating_add(36).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&16u32.to_le_bytes());
    // PCM, um canal.
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&rate.to_le_bytes());
    header.extend_from_slice(&rate.saturating_mul(SAMPLE as u32).to_le_bytes());
    header.extend_from_slice(&(SAMPLE as u16).to_le_bytes());
    header.extend_from_slice(&16u16.to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&bytes.to_le_bytes());
    header
}

/// Um WAV gravado pelo [`WavWriter`], lido aos poucos.
pub struct WavReader {
    data: io::Take<File>,
    /// Zero se o arquivo acaba antes do fim do cabeçalho.
    pub rate: u32,
    /// Amostras inteiras no arquivo.
    pub samples: u64,
}

impl WavReader {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        let (rate, samples) = if size < HEADER {
            (0, 0)
        } else {
            let mut header = [0; HEADER as usize];
            file.read_exact(&mut header)?;
            (rate_in(&header)?, (size - HEADER) / SAMPLE)
        };
        Ok(Self {
            data: file.take(samples * SAMPLE),
            rate,
            samples,
        })
    }

    pub fn duration(&self) -> Duration {
        match self.rate {
            0 => Duration::ZERO,
            rate => Duration::from_secs_f64(self.samples as f64 / f64::from(rate)),
        }
    }

    /// Até `max` amostras; vazio no fim.
    pub fn read(&mut self, max: usize) -> io::Result<Vec<i16>> {
        let mut bytes = Vec::new();
        (&mut self.data)
            .take(max as u64 * SAMPLE)
            .read_to_end(&mut bytes)?;
        let (pairs, _) = bytes.as_chunks();
        Ok(pairs.iter().copied().map(i16::from_le_bytes).collect())
    }
}

fn rate_in(header: &[u8]) -> io::Result<u32> {
    let rate = header.get(24..28).and_then(|bytes| bytes.try_into().ok());
    match rate.map(u32::from_le_bytes) {
        Some(rate) if rate > 0 && header.starts_with(b"RIFF") => Ok(rate),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "not a WAV file")),
    }
}

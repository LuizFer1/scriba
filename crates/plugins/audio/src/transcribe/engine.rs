//! O motor em C++. Só roda no processo que transcreve.

use std::path::Path;

use transcribe_cpp::{
    Backend, DiarizeOptions, DiarizeSession, DiarizeSessionOptions, Error, Model, ModelOptions,
    RunOptions, Session, SessionOptions, SpeakerSegment, TranscriptStyle,
};

use super::chunks::RATE;
use super::machine;
use super::sides::FRAME;
use super::voices::Voiced;
use super::worker::{Engine, Failure, Job, Separator, SoundFeed, Stop};

struct Cohere {
    session: Session,
    options: RunOptions,
}

fn failed(error: Error) -> Failure {
    Failure::Model(error.to_string())
}

fn open(model: &Path) -> Result<Model, Failure> {
    if !machine::can_transcribe() {
        return Err(Failure::Machine);
    }
    let options = ModelOptions {
        backend: Backend::Cpu,
        ..Default::default()
    };
    Model::load_with(model, &options).map_err(failed)
}

fn threads() -> i32 {
    i32::try_from(machine::threads()).unwrap_or(2)
}

/// Carrega o modelo de `job`: leva segundos e ocupa a memória toda dele.
pub fn load(job: &Job) -> Result<Box<dyn Engine>, Failure> {
    let model = open(&job.model)?;
    let options = SessionOptions {
        n_threads: threads(),
        ..Default::default()
    };
    let style = if job.clean {
        TranscriptStyle::Clean
    } else {
        TranscriptStyle::Verbatim
    };
    Ok(Box::new(Cohere {
        session: model.session_with(&options).map_err(failed)?,
        options: RunOptions {
            language: Some(job.language.clone()),
            transcript_style: style,
            ..Default::default()
        },
    }))
}

impl Engine for Cohere {
    fn hear(&mut self, sound: &[f32]) -> Result<String, Failure> {
        match self.session.run(sound, &self.options) {
            Ok(done) => Ok(done.text),
            Err(Error::InputTooShort(_)) => Ok(String::new()),
            // O modelo entrou em laço ou falou demais: vale o que saiu antes.
            Err(error @ (Error::OutputTruncated { .. } | Error::OutputRepetition { .. })) => {
                Ok(error
                    .partial()
                    .map(|made| made.text.clone())
                    .unwrap_or_default())
            }
            Err(error) => Err(Failure::Engine(error.to_string())),
        }
    }
}

struct Nemotron(DiarizeSession);

/// Carrega o modelo de vozes.
pub fn voices(model: &Path) -> Result<Box<dyn Separator>, Failure> {
    let options = DiarizeSessionOptions {
        n_threads: threads(),
        ..Default::default()
    };
    let session = open(model)?.diarize_session_with(&options);
    Ok(Box::new(Nemotron(session.map_err(failed)?)))
}

impl Separator for Nemotron {
    fn separate(&mut self, next: SoundFeed) -> Result<Vec<Voiced>, Stop> {
        let failed = |error: Error| Failure::Engine(error.to_string());
        // Aos poucos: o som inteiro de uma reunião longa não cabe na conta da
        // memória.
        let mut stream = self.0.stream(&DiarizeOptions::default()).map_err(failed)?;
        loop {
            let sound = next()?;
            if sound.is_empty() {
                break;
            }
            stream.feed(&sound).map_err(failed)?;
        }
        let found = stream.flush().map_err(failed)?;
        Ok(found.segments.iter().filter_map(voiced).collect())
    }
}

fn voiced(segment: &SpeakerSegment) -> Option<Voiced> {
    const MILLISECONDS: usize = 1000 * FRAME / RATE;
    let frame = |at: i64| Some(usize::try_from(at).ok()? / MILLISECONDS);
    Some(Voiced {
        voice: u8::try_from(segment.speaker_id).ok()?,
        frames: frame(segment.t0_ms)?..frame(segment.t1_ms)?,
    })
}

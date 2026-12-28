//! O motor em C++. Só roda no processo que transcreve.

use transcribe_cpp::{
    Backend, Error, Model, ModelOptions, RunOptions, Session, SessionOptions, TranscriptStyle,
};

use super::machine;
use super::worker::{Engine, Failure, Job};

struct Cohere {
    session: Session,
    options: RunOptions,
}

/// Carrega o modelo de `job`: leva segundos e ocupa a memória toda dele.
pub fn load(job: &Job) -> Result<Box<dyn Engine>, Failure> {
    if !machine::can_transcribe() {
        return Err(Failure::Machine);
    }
    let failed = |error: Error| Failure::Model(error.to_string());
    let options = ModelOptions {
        backend: Backend::Cpu,
        ..Default::default()
    };
    let model = Model::load_with(&job.model, &options).map_err(failed)?;
    let options = SessionOptions {
        n_threads: i32::try_from(machine::threads()).unwrap_or(2),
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

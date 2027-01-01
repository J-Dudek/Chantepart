//! Enregistrement au micro.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use chantepart_core::audio::{self, MAX_MINUTES};
use chantepart_core::project::write_atomic;
use chantepart_core::{Lang, Text, text};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use serde::Serialize;

/// État envoyé à l'interface pendant l'enregistrement.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Level {
    pub seconds: f32,
    /// Crête depuis le dernier envoi (0 à 1).
    pub peak: f32,
}

pub struct Recorder {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Take>,
}

pub struct Take {
    samples: Vec<f32>,
    rate: u32,
}

#[derive(Default)]
struct Tape {
    samples: Vec<f32>,
    peak: f32,
    failed: bool,
}

impl Recorder {
    /// Ouvre le micro par défaut. Rend la main une fois l'enregistrement commencé.
    pub fn start(report: impl Fn(Level) + Send + 'static) -> Result<Self, Text> {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready, answer) = channel();
        let halted = stop.clone();
        // Le flux audio ne peut pas changer de fil : il naît et meurt dans celui-ci.
        let thread = std::thread::spawn(move || {
            let tape = Arc::new(Mutex::new(Tape::default()));
            let (stream, rate) = match open(&tape) {
                Ok(opened) => opened,
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return Take {
                        samples: Vec::new(),
                        rate: 0,
                    };
                }
            };
            let _ = ready.send(Ok(()));
            let most = longest(rate);
            loop {
                std::thread::sleep(Duration::from_millis(60));
                let mut tape = tape.lock().unwrap_or_else(PoisonError::into_inner);
                report(Level {
                    seconds: tape.samples.len() as f32 / rate as f32,
                    peak: std::mem::take(&mut tape.peak).min(1.0),
                });
                if halted.load(Ordering::Relaxed) || tape.failed || tape.samples.len() >= most {
                    break;
                }
            }
            drop(stream);
            let mut tape = tape.lock().unwrap_or_else(PoisonError::into_inner);
            Take {
                samples: std::mem::take(&mut tape.samples),
                rate,
            }
        });
        wait(&answer)?;
        Ok(Self { stop, thread })
    }

    pub fn finish(self) -> Result<Take, Text> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.join().map_err(|_| {
            text!(
                "L'enregistrement s'est interrompu.",
                "The recording was interrupted."
            )
        })
    }
}

impl Take {
    /// Écrit la prise dans `dir` sous un nom encore libre.
    pub fn save(&self, dir: &Path, lang: Lang) -> Result<PathBuf, Text> {
        if self.samples.len() < self.rate as usize {
            return Err(text!(
                "L'enregistrement est trop court.",
                "The recording is too short."
            ));
        }
        if self.samples.iter().all(|s| s.abs() < 1e-3) {
            return Err(text!(
                "Le micro n'a rien capté. Vérifiez qu'il est branché et autorisé.",
                "The microphone picked up nothing. Check that it is plugged in and allowed."
            ));
        }
        std::fs::create_dir_all(dir).map_err(Text::raw)?;
        let name = match lang {
            Lang::Fr => "Enregistrement",
            Lang::En => "Recording",
        };
        let path = (1..)
            .map(|n| dir.join(format!("{name} {n}.wav")))
            .find(|p| !p.exists())
            .unwrap_or_default();
        let data = audio::wav(self.rate, 1, &self.samples);
        write_atomic(&path, &data).map_err(|e| e.text())?;
        Ok(path)
    }
}

/// Nombre d'échantillons accepté par l'analyse, à une seconde près.
fn longest(rate: u32) -> usize {
    rate as usize * (60 * MAX_MINUTES as usize - 1)
}

fn wait(answer: &Receiver<Result<(), Text>>) -> Result<(), Text> {
    answer
        .recv_timeout(Duration::from_secs(10))
        .unwrap_or_else(|_| {
            Err(text!(
                "Le micro ne répond pas.",
                "The microphone is not responding."
            ))
        })
}

fn open(tape: &Arc<Mutex<Tape>>) -> Result<(cpal::Stream, u32), Text> {
    let refused = |e: cpal::Error| {
        text!(
            "Le micro n'a pas pu être ouvert : {e}",
            "The microphone could not be opened: {e}"
        )
    };
    let device = cpal::default_host()
        .default_input_device()
        .ok_or_else(|| text!("Aucun micro n'a été trouvé.", "No microphone was found."))?;
    let config = device.default_input_config().map_err(refused)?;
    let rate = config.sample_rate();
    let stream = match config.sample_format() {
        SampleFormat::F32 => listen::<f32>(&device, config.into(), tape),
        SampleFormat::I16 => listen::<i16>(&device, config.into(), tape),
        SampleFormat::U16 => listen::<u16>(&device, config.into(), tape),
        SampleFormat::I32 => listen::<i32>(&device, config.into(), tape),
        SampleFormat::U8 => listen::<u8>(&device, config.into(), tape),
        other => {
            return Err(text!(
                "Le micro utilise un format inconnu ({other}).",
                "The microphone uses an unknown format ({other})."
            ));
        }
    }
    .map_err(refused)?;
    stream.play().map_err(refused)?;
    Ok((stream, rate))
}

fn listen<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    tape: &Arc<Mutex<Tape>>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels).max(1);
    let most = longest(config.sample_rate);
    let (writer, broken) = (tape.clone(), tape.clone());
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            let mut tape = writer.lock().unwrap_or_else(PoisonError::into_inner);
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().map(|s| f32::from_sample_(*s)).sum();
                let sample = sum / channels as f32;
                tape.peak = tape.peak.max(sample.abs());
                if tape.samples.len() < most {
                    tape.samples.push(sample);
                }
            }
        },
        move |error| {
            // Une coupure brève ou un changement de réglage n'arrête pas la prise.
            use cpal::ErrorKind::{DeviceChanged, RealtimeDenied, Xrun};
            if !matches!(error.kind(), DeviceChanged | RealtimeDenied | Xrun) {
                broken.lock().unwrap_or_else(PoisonError::into_inner).failed = true;
            }
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuse_les_prises_vides() {
        let dir = tempfile::tempdir().unwrap();
        let take = |seconds: usize, value| Take {
            samples: vec![value; 8000 * seconds],
            rate: 8000,
        };
        assert!(take(0, 0.5).save(dir.path(), Lang::Fr).is_err());
        assert!(take(2, 0.0).save(dir.path(), Lang::Fr).is_err());
        let first = take(2, 0.5).save(dir.path(), Lang::Fr).unwrap();
        let second = take(2, 0.5).save(dir.path(), Lang::Fr).unwrap();
        assert!(
            first.ends_with("Enregistrement 1.wav") && second.ends_with("Enregistrement 2.wav")
        );
        assert_eq!(audio::decode(&first).unwrap().seconds().round(), 2.0);
    }
}

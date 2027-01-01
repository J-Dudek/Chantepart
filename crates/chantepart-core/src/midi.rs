//! Export MIDI, en sons réels.

use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

use crate::arrange::Arrangement;
use crate::instrument;
use crate::notation::{BEAT, normalise_as};
use crate::{Error, Result, Text};

const TICKS: u32 = 480;

pub fn export(score: &Arrangement) -> Result<Vec<u8>> {
    let instrument = instrument::find(&score.instrument)?;
    let mut notes = score.notes.clone();
    let meter = score.time();
    normalise_as(&mut notes, meter.compound);

    let tempo =
        (60_000_000.0 / score.tempo.clamp(20.0, 400.0) * BEAT as f32 / meter.beat() as f32) as u32;
    let (beats, unit) = meter.signature();
    let mut track = vec![
        meta(MetaMessage::Tempo(u24::new(tempo))),
        meta(MetaMessage::TimeSignature(
            beats,
            unit.ilog2() as u8,
            if meter.compound { 36 } else { 24 },
            8,
        )),
        event(
            0,
            MidiMessage::ProgramChange {
                program: u7::new(instrument.sound.program),
            },
        ),
    ];
    let scale = TICKS / BEAT;
    let mut clock = 0;
    for note in &notes {
        let key = u7::new((note.pitch - instrument.transposition).clamp(0, 127) as u8);
        let (start, end) = (
            note.start.saturating_mul(scale),
            note.end().saturating_mul(scale),
        );
        // Une légère séparation rend les notes répétées audibles.
        let release = if note.slur { end } else { end - scale / 2 };
        let vel = u7::new(84);
        track.push(event(start - clock, MidiMessage::NoteOn { key, vel }));
        track.push(event(
            release - start,
            MidiMessage::NoteOff {
                key,
                vel: u7::new(0),
            },
        ));
        clock = release;
    }
    write(track)
}

/// Note jouée, en secondes et en sons réels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    pub from: f64,
    pub to: f64,
    pub pitch: i32,
    /// De 0 à 1.
    pub force: f32,
}

/// Écrit une interprétation telle quelle : reprises déroulées, nuances et points d'orgue compris.
pub fn heard(notes: &[Heard], program: u8, tempo: f64) -> Result<Vec<u8>> {
    let tempo = tempo.clamp(20.0, 400.0);
    let ticks = |seconds: f64| (seconds * tempo / 60.0 * f64::from(TICKS)).round() as u32;
    let mut events: Vec<(u32, bool, u8, u8)> = Vec::new();
    for note in notes {
        let key = note.pitch.clamp(0, 127) as u8;
        let start = ticks(note.from);
        let force = (note.force.clamp(0.0, 1.0) * 90.0) as u8 + 30;
        events.push((start, true, key, force));
        events.push((ticks(note.to).max(start + 1), false, key, 0));
    }
    // Au même instant, une note s'arrête avant que la suivante commence.
    events.sort_unstable();
    let program = u7::new(program);
    let mut track = vec![
        meta(MetaMessage::Tempo(u24::new((60_000_000.0 / tempo) as u32))),
        event(0, MidiMessage::ProgramChange { program }),
    ];
    let mut clock = 0;
    for (at, on, key, force) in events {
        let (key, vel) = (u7::new(key), u7::new(force));
        let message = if on {
            MidiMessage::NoteOn { key, vel }
        } else {
            MidiMessage::NoteOff { key, vel }
        };
        track.push(event(at - clock, message));
        clock = at;
    }
    write(track)
}

fn write(mut track: Vec<TrackEvent>) -> Result<Vec<u8>> {
    track.push(meta(MetaMessage::EndOfTrack));
    let smf = Smf {
        header: Header::new(
            Format::SingleTrack,
            Timing::Metrical(u15::new(TICKS as u16)),
        ),
        tracks: vec![track],
    };
    let mut out = Vec::new();
    smf.write(&mut out)
        .map_err(|e| Error::Export(Text::raw(e)))?;
    Ok(out)
}

fn meta(message: MetaMessage<'_>) -> TrackEvent<'_> {
    TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(message),
    }
}

fn event<'a>(delta: u32, message: MidiMessage) -> TrackEvent<'a> {
    TrackEvent {
        delta: u28::new(delta.min((1 << 28) - 1)),
        kind: TrackEventKind::Midi {
            channel: u4::new(0),
            message,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::{
        Options, arrange,
        tests::{analysis, clair},
    };
    use crate::instrument::Level;
    use crate::rhythm::RhythmOptions;

    #[test]
    fn interpretation_libre() {
        let note = |from, to, pitch| Heard {
            from,
            to,
            pitch,
            force: 0.5,
        };
        let data = heard(&[note(0.0, 0.5, 60), note(0.5, 1.5, 60)], 56, 120.0).unwrap();
        let smf = Smf::parse(&data).unwrap();
        let mut clock = 0;
        let keys: Vec<(u32, bool)> = smf.tracks[0]
            .iter()
            .filter_map(|e| {
                clock += e.delta.as_int();
                match e.kind {
                    TrackEventKind::Midi { message, .. } => match message {
                        MidiMessage::NoteOn { .. } => Some((clock, true)),
                        MidiMessage::NoteOff { .. } => Some((clock, false)),
                        _ => None,
                    },
                    _ => None,
                }
            })
            .collect();
        assert_eq!(keys, [(0, true), (480, false), (480, true), (1440, false)]);
    }

    #[test]
    fn sons_reels_quel_que_soit_l_instrument() {
        for id in [
            "flute",
            "clarinette-sib",
            "saxophone-baryton",
            "flute-a-bec-soprano",
        ] {
            let options = Options {
                instrument: id.into(),
                level: Level::Expert,
                keep_key: true,
                octave: 0,
                rhythm: RhythmOptions {
                    tempo: Some(120.0),
                    ..Default::default()
                },
                spoken: Default::default(),
                follow: Default::default(),
                shift: None,
            };
            let score = arrange(&analysis(&clair()), &options, &[]).unwrap();
            let bytes = export(&score).unwrap();
            let smf = Smf::parse(&bytes).unwrap();
            let classes: Vec<u8> = smf.tracks[0]
                .iter()
                .filter_map(|e| match e.kind {
                    TrackEventKind::Midi {
                        message: MidiMessage::NoteOn { key, .. },
                        ..
                    } => Some(key.as_int() % 12),
                    _ => None,
                })
                .collect();
            assert_eq!(classes, [0, 0, 0, 2, 4, 2, 0, 4, 2, 2, 0], "{id}");
        }
    }
}

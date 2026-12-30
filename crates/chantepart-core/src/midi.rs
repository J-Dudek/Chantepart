//! Export MIDI, en sons réels.

use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

use crate::arrange::Arrangement;
use crate::instrument;
use crate::notation::{BEAT, normalise_as};
use crate::{Error, Result};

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
                program: u7::new(program(&instrument.timbre)),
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
        .map_err(|e| Error::Export(e.to_string()))?;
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

/// Programme General MIDI le plus proche du timbre.
fn program(timbre: &str) -> u8 {
    match timbre {
        "flute" => 73,
        "reed-open" => 65,
        "brass" => 56,
        "string" => 40,
        _ => 71, // clarinette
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

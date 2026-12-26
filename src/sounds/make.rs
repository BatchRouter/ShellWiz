//! The sounds, made by code. They share one scale and one soft bell, so that
//! they belong together.
use super::Event;
use std::f32::consts::TAU;

const RATE: usize = 48_000;

/// Notes of one scale in which any two sound well together.
const A4: f32 = 440.;
const D5: f32 = 587.33;
const E5: f32 = 659.26;
const A5: f32 = 880.;
const B5: f32 = 987.77;
const D6: f32 = 1174.66;
const E6: f32 = 1318.51;

/// When it starts, its pitch, how loud it is, and in how many seconds it has
/// faded to a third. From left (-1) to right (1).
struct Note {
    at: f32,
    pitch: f32,
    loud: f32,
    fade: f32,
    side: f32,
}

const fn note(at: f32, pitch: f32, loud: f32, fade: f32, side: f32) -> Note {
    Note {
        at,
        pitch,
        loud,
        fade,
        side,
    }
}

fn notes(event: Event) -> Vec<Note> {
    match event {
        Event::Message => vec![
            note(0., A5, 0.5, 0.16, -0.2),
            note(0.09, D6, 0.55, 0.24, 0.2),
        ],
        Event::Warning => vec![
            note(0., B5, 0.5, 0.13, 0.),
            note(0.15, B5, 0.5, 0.13, 0.),
            note(0.3, E5, 0.55, 0.26, 0.),
        ],
        Event::Problem => vec![note(0., E5, 0.55, 0.16, 0.), note(0.14, A4, 0.65, 0.3, 0.)],
        Event::Attention => vec![note(0., A5, 0.5, 0.14, 0.)],
        Event::Connected => vec![note(0., D5, 0.5, 0.12, -0.3), note(0.08, A5, 0.5, 0.2, 0.3)],
        Event::Removed => vec![note(0., A5, 0.5, 0.12, 0.3), note(0.08, D5, 0.5, 0.2, -0.3)],
        Event::Volume => vec![note(0., E5, 0.4, 0.045, 0.)],
        Event::Done => vec![
            note(0., D5, 0.4, 0.14, -0.2),
            note(0.07, A5, 0.45, 0.16, 0.),
            note(0.14, E6, 0.4, 0.28, 0.2),
        ],
        Event::Window => vec![note(0., A4, 0.25, 0.04, 0.)],
        Event::Hello => vec![
            note(0., A4, 0.4, 0.5, -0.3),
            note(0.13, D5, 0.4, 0.5, -0.1),
            note(0.26, E5, 0.4, 0.5, 0.1),
            note(0.39, A5, 0.45, 0.7, 0.3),
        ],
        Event::Goodbye => vec![
            note(0., A5, 0.4, 0.4, 0.3),
            note(0.14, E5, 0.4, 0.45, 0.),
            note(0.28, A4, 0.45, 0.6, -0.3),
        ],
        // Twice the same call and a rest, to be played again and again.
        Event::Alarm => [0., 0.62]
            .into_iter()
            .flat_map(|start| {
                [(0., A5), (0.13, D6), (0.26, A5), (0.39, D6)]
                    .map(|(at, pitch)| note(start + at, pitch, 0.6, 0.14, 0.))
            })
            .collect(),
    }
}

/// A soft bell: the tone, and less of its overtones, which fade sooner.
fn bell(since: f32, note: &Note) -> f32 {
    const OVERTONES: [(f32, f32, f32); 4] = [
        (1., 1., 1.),
        (2., 0.22, 0.6),
        (3.01, 0.08, 0.35),
        (5.4, 0.03, 0.15),
    ];
    // Without this, the sudden start would click.
    let start = (since / 0.004).min(1.);
    let sum: f32 = OVERTONES
        .iter()
        .map(|(times, loud, fade)| {
            loud * (-since / (note.fade * fade)).exp() * (TAU * note.pitch * times * since).sin()
        })
        .sum();
    start * start * (3. - 2. * start) * note.loud * sum
}

/// Left and right, from -1 to 1.
fn samples(event: Event) -> Vec<[f32; 2]> {
    let notes = notes(event);
    // After five times that, less than a hundredth is left.
    let long = notes.iter().map(|note| note.at + note.fade * 5.);
    let count = (long.fold(0., f32::max) * RATE as f32) as usize;
    let dry: Vec<_> = (0..count)
        .map(|at| {
            let now = at as f32 / RATE as f32;
            let mut both = [0.; 2];
            for note in notes.iter().filter(|note| note.at <= now) {
                let value = bell(now - note.at, note);
                both[0] += value * (1. - note.side.max(0.) * 0.5);
                both[1] += value * (1. + note.side.min(0.) * 0.5);
            }
            both
        })
        .collect();
    // A little of a small room, the sides swapped.
    let echo = |at: usize, side: usize| {
        [(0.031, 0.1), (0.053, 0.07), (0.089, 0.04)]
            .iter()
            .filter_map(|(late, loud)| {
                let at = at.checked_sub((late * RATE as f32) as usize)?;
                Some(dry[at][1 - side] * loud)
            })
            .sum::<f32>()
    };
    let end = |at: usize| ((count - at) as f32 / (0.1 * RATE as f32)).min(1.);
    (0..count)
        .map(|at| [0, 1].map(|side| (dry[at][side] + echo(at, side)) * 0.6 * end(at)))
        .collect()
}

/// A sound as a WAV file with 16 bits.
pub fn wav(event: Event) -> Vec<u8> {
    let samples = samples(event);
    let long = (samples.len() * 4) as u32;
    let rate = RATE as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + long).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16_u32.to_le_bytes());
    // Plain samples, two channels.
    out.extend([1, 0, 2, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 4).to_le_bytes());
    out.extend([4, 0, 16, 0]);
    out.extend(b"data");
    out.extend(long.to_le_bytes());
    for value in samples.into_iter().flatten() {
        let value = (value.clamp(-1., 1.) * f32::from(i16::MAX)) as i16;
        out.extend(value.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_starts_and_ends_in_silence_and_is_never_too_loud() {
        for (event, _) in super::super::EVENTS {
            let all = samples(event);
            let most = |part: &[[f32; 2]]| part.iter().flatten().fold(0_f32, |a, b| a.max(b.abs()));
            assert!(most(&all[..8]) < 0.01, "{event:?} clicks at the start");
            assert!(most(&all[all.len() - 48..]) < 0.001, "{event:?} is cut off");
            let peak = most(&all);
            assert!((0.08..0.75).contains(&peak), "{event:?}: {peak}");
            // No step between two samples that the ear would hear as a crack.
            let step = all.windows(2).map(|two| (two[1][0] - two[0][0]).abs());
            assert!(step.fold(0., f32::max) < 0.25, "{event:?}");
            let seconds = all.len() as f32 / RATE as f32;
            assert!(seconds < 6., "{event:?}: {seconds} s");
        }
    }

    #[test]
    fn the_file_says_how_long_it_is() {
        let file = wav(Event::Volume);
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(number(4) + 8, file.len());
        assert_eq!(number(40) + 44, file.len());
    }
}

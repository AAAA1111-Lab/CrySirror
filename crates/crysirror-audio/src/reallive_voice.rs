// SPDX-License-Identifier: MPL-2.0
// RealLiveMax PCM16 splice adapted from siglus_rs 0288930, sound/voice_rate.rs.
//! Shorten eligible mono dialogue without changing the decoded sample clock.
use anyhow::{Result, ensure};
use crysirror_tasks::Cancellation;

use crate::voice_compression::{MAX_INPUT_FRAMES, Pcm16};

pub(crate) fn prepare(
    mut samples: Vec<i16>,
    channels: u16,
    rate: u32,
    percent: u16,
    gain: u8,
    cancel: &Cancellation,
) -> Result<Pcm16> {
    ensure!(
        (1..=2).contains(&channels)
            && (8000..=192000).contains(&rate)
            && (100..=300).contains(&percent)
            && !samples.is_empty()
            && samples.len() % usize::from(channels) == 0
            && samples.len() / usize::from(channels) <= MAX_INPUT_FRAMES,
        "RealLiveMax voice transform parameters"
    );
    cancel.check()?;
    if percent > 100 && channels == 1 && samples.len() >= rate as usize / 10 {
        samples = compress(&samples, rate as usize, usize::from(percent), cancel)?;
    }
    if gain != 255 {
        for block in samples.chunks_mut(4096) {
            cancel.check()?;
            for sample in block {
                *sample = (i32::from(*sample) * i32::from(gain) / 255) as i16;
            }
        }
    }
    Ok(Pcm16 {
        rate,
        channels,
        samples,
    })
}

fn trend(data: &[i16], at: usize) -> i32 {
    let mut votes: i32 = 0;
    for &sample in data[..at].iter().rev().take(10) {
        votes += (i32::from(sample) - i32::from(data[at])).signum();
        if votes.abs() >= 3 {
            return votes.signum();
        }
    }
    0
}

// 4B2BC0 searches backwards first. Prefer a match on the continuation
// side of the last sample, then relax the slope condition.
fn align(input: &[i16], pos: usize, output: &[i16], radius: usize) -> usize {
    let Some(&reference) = output.last() else {
        return pos;
    };
    let slope = trend(output, output.len() - 1);
    for wanted in [slope, 0] {
        for direction in [-1isize, 1] {
            let mut best = None;
            for distance in 0..radius {
                let Some(i) = pos.checked_add_signed(direction * distance as isize) else {
                    break;
                };
                let Some(&sample) = input.get(i) else { break };
                if wanted != 0 && trend(input, i) != wanted {
                    continue;
                }
                let delta = i32::from(sample) - i32::from(reference);
                let rank = (delta * wanted > 0, delta.abs());
                if best.is_none_or(|(score, _)| rank < score) {
                    best = Some((rank, i));
                    if delta.abs() <= 100 {
                        break;
                    }
                }
            }
            if let Some((_, i)) = best {
                return i;
            }
        }
    }
    pos
}

// 4B2CA0: a quiet endpoint in the last eleven samples, refined within
// the same half-wave. Equal minima favour the forward search.
fn block_len(data: &[i16], nominal: usize) -> usize {
    if data.len() <= nominal {
        return data.len();
    }
    let end = (nominal - 11..nominal)
        .rev()
        .min_by_key(|&i| data[i].unsigned_abs())
        .unwrap();
    let mut best = end;
    for direction in [1isize, -1] {
        for offset in 1..(end + 1) / 4 {
            let index = end.wrapping_add_signed(direction * offset as isize);
            let Some(&sample) = data.get(index) else {
                break;
            };
            if (sample < 0) != (data[end] < 0) {
                break;
            }
            if sample.unsigned_abs() < data[best].unsigned_abs() {
                best = index;
            }
            if sample == 0 {
                break;
            }
        }
    }
    best + 1
}

fn clip(value: i32) -> i16 {
    value.clamp(-32760, 32760) as i16
}

// 4B2790 / 4B25F0: remove the step at the splice, then crossfade the
// discarded source margins with the tapered samples on either side.
fn join(
    out: &mut [i16],
    mid: usize,
    prev_len: usize,
    input: &[i16],
    prev_end: usize,
    start: usize,
    overlap: usize,
) {
    let delta = (i32::from(out[mid]) - i32::from(out[mid - 1])) >> 1;
    let len = out.len() - mid;
    for (i, sample) in out[mid - prev_len..mid].iter_mut().rev().enumerate() {
        let offset = (delta as f64 / prev_len as f64 * (prev_len - i) as f64) as i32;
        if offset == 0 {
            break;
        }
        *sample = clip(i32::from(*sample) + offset);
    }
    for (i, sample) in out[mid..].iter_mut().enumerate() {
        let offset = (delta as f64 / len as f64 * (len - i) as f64) as i32;
        if offset == 0 {
            break;
        }
        *sample = clip(i32::from(*sample) - offset);
    }
    let left = overlap.min(mid).min(start);
    let right = overlap.min(input.len() - prev_end);
    if left + right <= 1 {
        return;
    }
    let width = (left + right - 1) as f64;
    for (t, sample) in out[mid - left..mid + right.min(len)].iter_mut().enumerate() {
        let (a, b) = if t < left {
            (*sample, clip(i32::from(input[start - left + t]) - delta))
        } else {
            (
                clip(i32::from(input[prev_end + (t - left)]) + delta),
                *sample,
            )
        };
        *sample = clip(
            (f64::from(b) / width * t as f64 + f64::from(a) / width * (width - t as f64)) as i32,
        );
    }
}

fn compress(input: &[i16], rate: usize, percent: usize, cancel: &Cancellation) -> Result<Vec<i16>> {
    let chunk = rate / 80;
    let skip = chunk * (percent - 100) / 100;
    let mut out = Vec::with_capacity(input.len());
    let (mut pos, mut prev_end, mut prev_len) = (0, 0, 0);
    while pos < input.len() && out.len() < input.len() {
        cancel.check()?;
        let start = align(input, pos, &out, chunk / 4);
        let len = block_len(&input[start..], chunk).min(input.len() - out.len());
        let mid = out.len();
        out.extend_from_slice(&input[start..start + len]);
        if mid > 0 {
            join(&mut out, mid, prev_len, input, prev_end, start, rate / 110);
        }
        prev_len = len;
        prev_end = start + len;
        pos = prev_end + skip;
    }
    if out.len() >= 100 {
        for (i, sample) in out.iter_mut().rev().take(100).enumerate() {
            *sample = (i32::from(*sample) * (i + 1) as i32 / 100) as i16;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reallive_voice_mono_shortens_without_resampling_pitch() {
        let rate = 8000;
        let input = (0..8000)
            .map(|i| ((i as f64 * std::f64::consts::TAU / 20.).sin() * 20000.) as i16)
            .collect::<Vec<_>>();
        let result = prepare(input, 1, rate, 200, 255, &Cancellation::default()).unwrap();
        assert_eq!((result.rate, result.channels), (rate, 1));
        assert!((3500..4600).contains(&result.samples.len()));
        let middle = &result.samples[200..result.samples.len() - 200];
        let periods = middle
            .windows(2)
            .filter(|pair| pair[0] <= 0 && pair[1] > 0)
            .count();
        let pitch = periods as f64 * f64::from(rate) / middle.len() as f64;
        assert!(
            (380. ..420.).contains(&pitch),
            "pitch was {pitch}, expected ~400 Hz"
        );

        let flat = prepare(
            vec![20000; 8000],
            1,
            rate,
            200,
            51,
            &Cancellation::default(),
        )
        .unwrap();
        assert_eq!(flat.samples.len(), 4000);
        assert_eq!((flat.samples[0], flat.samples[3999]), (4000, 40));
    }

    #[test]
    fn reallive_voice_short_mono_and_stereo_preserve_layout_and_samples() {
        for (n, channels) in [(799, 1), (8000, 2)] {
            let samples = (0..n)
                .map(|i| (i % 41 - 20) as i16 * 37)
                .collect::<Vec<_>>();
            let pass = prepare(
                samples.clone(),
                channels,
                8000,
                300,
                255,
                &Cancellation::default(),
            )
            .unwrap();
            assert_eq!((pass.rate, pass.channels), (8000, channels));
            assert_eq!(pass.samples, samples);
        }
    }
}

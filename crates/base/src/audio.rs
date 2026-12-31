//! PCM conversion and WAV files.

use anyhow::{Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub rate: u32,
    pub width: u16,
    pub channels: u16,
}

impl Format {
    pub const STT: Self = Self { rate: 16_000, width: 2, channels: 1 };
}

fn decode_sample(bytes: &[u8]) -> i32 {
    match *bytes {
        [a] => (i32::from(a) - 128) << 8,
        [a, b] => i32::from(i16::from_le_bytes([a, b])),
        [a, b, c] => i32::from_le_bytes([0, a, b, c]) >> 16,
        [a, b, c, d] => i32::from_le_bytes([a, b, c, d]) >> 16,
        _ => 0,
    }
}

/// The sample, held at the ends of the 16-bit range.
pub fn saturate_i16(v: i32) -> i16 {
    i16::try_from(v).unwrap_or(if v < 0 { i16::MIN } else { i16::MAX })
}

/// The nearest sample. A value out of range is held at the ends, and NaN is silence.
#[expect(clippy::cast_possible_truncation, reason = "a float cast to an integer saturates, which is the wanted end of the range")]
pub fn round_i16(v: f64) -> i16 {
    v.round() as i16
}

/// Converts raw PCM to 16-bit mono at `rate`: channels are averaged, the rate
/// changes by linear interpolation. Home Assistant already sends 16 kHz
/// 16-bit mono, so in practice this copies the samples.
pub fn to_mono_i16(data: &[u8], from: Format, rate: u32) -> Vec<i16> {
    let width = usize::from(from.width.max(1));
    let channels = usize::from(from.channels.max(1));
    let frame = width * channels;
    let mono: Vec<i32> = data
        .chunks_exact(frame)
        .map(|f| {
            let sum: i32 = f.chunks_exact(width).map(decode_sample).sum();
            sum / i32::try_from(channels).unwrap_or(1)
        })
        .collect();
    let Some(&last) = mono.last() else {
        return Vec::new();
    };
    if from.rate == rate || from.rate == 0 {
        return mono.into_iter().map(saturate_i16).collect();
    }
    let out_len = usize::try_from(mono.len() as u64 * u64::from(rate) / u64::from(from.rate)).unwrap_or(usize::MAX);
    let step = f64::from(from.rate) / f64::from(rate);
    let at = |i: usize| f64::from(mono.get(i).copied().unwrap_or(last));
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * step;
            #[expect(clippy::cast_possible_truncation, reason = "a position inside the input, rounded down on purpose")]
            let idx = pos as usize;
            let frac = pos - idx as f64;
            let (a, b) = (at(idx), at(idx.saturating_add(1)));
            round_i16(a + (b - a) * frac)
        })
        .collect()
}

/// A 16-bit PCM WAV file.
pub fn wav_bytes(pcm: &[i16], rate: u32, channels: u16) -> Vec<u8> {
    let data_len = u32::try_from(pcm.len() * 2).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Format and PCM data of a WAV file. A data size of 0 or 0xFFFFFFFF (a
/// streamed file) means "up to the end".
pub fn parse_wav(data: &[u8]) -> Result<(Format, &[u8])> {
    let Some((_, mut rest)) = data.split_first_chunk::<12>().filter(|(h, _)| h.starts_with(b"RIFF") && h.ends_with(b"WAVE")) else {
        bail!("TTS response is not a RIFF/WAV file");
    };
    let mut format = None;
    while let Some((&[a, b, c, d, s0, s1, s2, s3], body)) = rest.split_first_chunk::<8>() {
        let id = [a, b, c, d];
        let size = usize::try_from(u32::from_le_bytes([s0, s1, s2, s3])).unwrap_or(usize::MAX);
        if &id == b"fmt " {
            let Some(&[_, _, c0, c1, r0, r1, r2, r3, _, _, _, _, _, _, w0, w1]) = body.first_chunk::<16>() else {
                bail!("WAV fmt chunk truncated");
            };
            format = Some(Format { channels: u16::from_le_bytes([c0, c1]), rate: u32::from_le_bytes([r0, r1, r2, r3]), width: u16::from_le_bytes([w0, w1]) / 8 });
        } else if &id == b"data" {
            let fmt = format.ok_or_else(|| anyhow::anyhow!("WAV data before fmt"))?;
            let streamed = size == 0 || u32::try_from(size) == Ok(u32::MAX);
            let pcm = if streamed { body } else { body.get(..size).unwrap_or(body) };
            return Ok((fmt, pcm));
        }
        rest = body.get(size.saturating_add(size & 1)..).unwrap_or_default();
    }
    bail!("WAV without data chunk")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_roundtrip() {
        let pcm = [0i16, 1000, -1000, i16::MAX];
        let wav = wav_bytes(&pcm, 24_000, 1);
        let (fmt, data) = parse_wav(&wav).unwrap();
        assert_eq!(fmt, Format { rate: 24_000, width: 2, channels: 1 });
        assert_eq!(data.len(), 8);
    }

    #[test]
    fn stereo_48k_to_mono_16k() {
        let mut data = Vec::new();
        for _ in 0..48 {
            data.extend_from_slice(&1000i16.to_le_bytes());
            data.extend_from_slice(&3000i16.to_le_bytes());
        }
        let out = to_mono_i16(&data, Format { rate: 48_000, width: 2, channels: 2 }, 16_000);
        assert_eq!(out.len(), 16);
        assert!(out.iter().all(|&s| s == 2000));
    }

    #[test]
    fn same_format_is_a_copy() {
        let pcm = [1i16, -2, 3];
        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        assert_eq!(to_mono_i16(&bytes, Format::STT, 16_000), pcm);
    }
}

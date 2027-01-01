//! IMA ADPCM : quatre bits par échantillon, pour garder le son dans les projets.

const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
const INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// Prédicteur commun au codage et au décodage.
#[derive(Default)]
struct State {
    value: i32,
    index: i32,
}

impl State {
    fn step(&mut self, code: u8) -> i16 {
        let step = STEPS[self.index as usize];
        let mut delta = step >> 3;
        for (bit, part) in [(4, step), (2, step >> 1), (1, step >> 2)] {
            if code & bit != 0 {
                delta += part;
            }
        }
        if code & 8 != 0 {
            delta = -delta;
        }
        self.value = (self.value + delta).clamp(-32_768, 32_767);
        self.index = (self.index + INDEX[usize::from(code & 7)]).clamp(0, 88);
        self.value as i16
    }

    fn code(&self, sample: i16) -> u8 {
        let step = STEPS[self.index as usize];
        let gap = i32::from(sample) - self.value;
        let level = (gap.abs() * 4 / step).min(7) as u8;
        if gap < 0 { level | 8 } else { level }
    }
}

/// Le nombre d'échantillons (32 bits) précède les données.
pub fn encode(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() / 2 + 5);
    out.extend((samples.len() as u32).to_le_bytes());
    let mut state = State::default();
    let mut next = |sample: Option<&i16>| {
        let code = sample.map_or(0, |s| state.code(*s));
        state.step(code);
        code
    };
    for pair in samples.chunks(2) {
        let low = next(pair.first());
        out.push(low | next(pair.get(1)) << 4);
    }
    out
}

pub fn decode(data: &[u8]) -> Option<Vec<i16>> {
    let (head, body) = data.split_first_chunk::<4>()?;
    let count = u32::from_le_bytes(*head) as usize;
    if body.len() != count.div_ceil(2) {
        return None;
    }
    let mut state = State::default();
    let mut out = Vec::with_capacity(body.len() * 2);
    for byte in body {
        out.push(state.step(byte & 15));
        out.push(state.step(byte >> 4));
    }
    out.truncate(count);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fidele_et_quatre_fois_plus_petit() {
        let sound: Vec<i16> = (0..32_001)
            .map(|i| {
                let t = i as f32 / 32_000.0;
                ((t * 440.0 * std::f32::consts::TAU).sin() * 9000.0
                    + (t * 2900.0 * std::f32::consts::TAU).sin() * 3000.0) as i16
            })
            .collect();
        let packed = encode(&sound);
        assert_eq!(packed.len(), 4 + 16_001);
        let back = decode(&packed).unwrap();
        assert_eq!(back.len(), sound.len());
        let energy = |v: &mut dyn Iterator<Item = f64>| v.map(|x| x * x).sum::<f64>();
        let signal = energy(&mut sound.iter().map(|s| f64::from(*s)));
        let noise = energy(
            &mut sound
                .iter()
                .zip(&back)
                .map(|(a, b)| f64::from(*a) - f64::from(*b)),
        );
        let db = 10.0 * (signal / noise).log10();
        assert!(db > 25.0, "{db}");
    }

    #[test]
    fn donnees_tronquees() {
        assert!(decode(&[]).is_none());
        assert!(decode(&[9, 0, 0, 0, 1]).is_none());
        assert_eq!(decode(&encode(&[])), Some(vec![]));
        assert_eq!(decode(&encode(&[i16::MIN; 3])).unwrap().len(), 3);
    }
}

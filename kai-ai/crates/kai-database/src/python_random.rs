use sha2::{Digest, Sha512};

const STATE_SIZE: usize = 624;
const PERIOD: usize = 397;

pub(crate) struct PythonRandom {
    state: [u32; STATE_SIZE],
    index: usize,
}

impl PythonRandom {
    pub(crate) fn from_int(seed: u32) -> Self {
        Self::from_words(&[seed])
    }

    pub(crate) fn from_text(seed: &str) -> Self {
        let mut bytes = seed.as_bytes().to_vec();
        bytes.extend_from_slice(&Sha512::digest(seed.as_bytes()));

        let mut words = Vec::with_capacity(bytes.len().div_ceil(4));
        let mut end = bytes.len();
        while end > 0 {
            let start = end.saturating_sub(4);
            let word = bytes[start..end]
                .iter()
                .fold(0_u32, |value, byte| (value << 8) | u32::from(*byte));
            words.push(word);
            end = start;
        }

        Self::from_words(&words)
    }

    pub(crate) fn randint(&mut self, low: i64, high: i64) -> i64 {
        let width = (high - low + 1) as u64;
        low + i64::from(self.randbelow(width))
    }

    pub(crate) fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.random()
    }

    fn from_words(key: &[u32]) -> Self {
        let mut random = Self {
            state: [0; STATE_SIZE],
            index: STATE_SIZE,
        };
        random.state[0] = 19_650_218;
        for index in 1..STATE_SIZE {
            random.state[index] = 1_812_433_253_u32
                .wrapping_mul(random.state[index - 1] ^ (random.state[index - 1] >> 30))
                .wrapping_add(index as u32);
        }

        let mut state_index = 1;
        let mut key_index = 0;
        for _ in 0..STATE_SIZE.max(key.len()) {
            let previous = random.state[state_index - 1];
            random.state[state_index] = (random.state[state_index]
                ^ ((previous ^ (previous >> 30)).wrapping_mul(1_664_525)))
            .wrapping_add(key[key_index])
            .wrapping_add(key_index as u32);
            state_index += 1;
            key_index += 1;
            if state_index >= STATE_SIZE {
                random.state[0] = random.state[STATE_SIZE - 1];
                state_index = 1;
            }
            if key_index >= key.len() {
                key_index = 0;
            }
        }

        for _ in 0..STATE_SIZE - 1 {
            let previous = random.state[state_index - 1];
            random.state[state_index] = (random.state[state_index]
                ^ ((previous ^ (previous >> 30)).wrapping_mul(1_566_083_941)))
            .wrapping_sub(state_index as u32);
            state_index += 1;
            if state_index >= STATE_SIZE {
                random.state[0] = random.state[STATE_SIZE - 1];
                state_index = 1;
            }
        }
        random.state[0] = 0x8000_0000;
        random
    }

    fn randbelow(&mut self, upper_exclusive: u64) -> u32 {
        let bits = u64::BITS - upper_exclusive.leading_zeros();
        loop {
            let candidate = self.next_u32() >> (u32::BITS - bits);
            if u64::from(candidate) < upper_exclusive {
                return candidate;
            }
        }
    }

    fn random(&mut self) -> f64 {
        let high = u64::from(self.next_u32() >> 5);
        let low = u64::from(self.next_u32() >> 6);
        ((high << 26) + low) as f64 / 9_007_199_254_740_992.0
    }

    fn next_u32(&mut self) -> u32 {
        if self.index >= STATE_SIZE {
            for index in 0..STATE_SIZE {
                let next = (index + 1) % STATE_SIZE;
                let period_index = (index + PERIOD) % STATE_SIZE;
                let combined = (self.state[index] & 0x8000_0000) | (self.state[next] & 0x7fff_ffff);
                let mut value = self.state[period_index] ^ (combined >> 1);
                if combined & 1 != 0 {
                    value ^= 0x9908_b0df;
                }
                self.state[index] = value;
            }
            self.index = 0;
        }

        let mut value = self.state[self.index];
        self.index += 1;
        value ^= value >> 11;
        value ^= (value << 7) & 0x9d2c_5680;
        value ^= (value << 15) & 0xefc6_0000;
        value ^= value >> 18;
        value
    }
}

#[cfg(test)]
mod tests {
    use super::PythonRandom;

    #[test]
    fn integer_seeds_match_python_randint() {
        for (seed, expected) in [
            (20_261_114, 637_598_246),
            (20_260_101, 596_029_440),
            (20_260_228, 1_770_679_812),
        ] {
            assert_eq!(
                PythonRandom::from_int(seed).randint(500_000_000, 2_000_000_000),
                expected
            );
        }
    }

    #[test]
    fn text_seeds_match_python_uniform() {
        for (seed, expected) in [
            ("1-20000-dichvu", 0.090_691_569_508_526_8),
            ("42-30000-congnghe", -0.011_557_184_210_281_624),
            ("7-10000-sanxuat", -0.110_165_900_036_272_6),
        ] {
            assert_eq!(PythonRandom::from_text(seed).uniform(-0.12, 0.12), expected);
        }
    }
}

//! The inputs `fuzz(seeds, check)` tries under `rsc test --fuzz`: random
//! changes to the seeds, and the shrinking of an input that fails `check`.

use std::time::Instant;

/// How long `rsc test --fuzz` tries inputs and the seed of its generator.
#[derive(Debug, Clone, Copy)]
pub struct FuzzSettings {
    pub until: Instant,
    pub seed: u64,
}

/// What a `fuzz` call tried, for the test report.
#[derive(Debug, Clone, Default)]
pub struct FuzzReport {
    /// How many inputs `check` was called with, the seeds included.
    pub runs: u64,
    /// The input that failed `check`, escaped, with its length.
    pub failing_input: Option<String>,
}

/// splitmix64: small, and the same sequence for a seed on every platform.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 up to, not including, `n` (`n` > 0).
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// One element of an input: a byte of `Bytes` or a character of `String`,
/// so that a changed `String` stays valid UTF-8.
pub(crate) trait Unit: Copy {
    fn random(rng: &mut Rng) -> Self;
}

const INTERESTING_BYTES: &[u8] = &[
    0x00, 0xFF, 0x7F, 0x80, 0x01, 0xFE, b' ', b'\n', b'"', b'\\', b'0', b'!', b'%', b'{',
];

impl Unit for u8 {
    fn random(rng: &mut Rng) -> Self {
        match rng.below(3) {
            0 => INTERESTING_BYTES[rng.below(INTERESTING_BYTES.len())],
            1 => b' ' + rng.below(95) as u8,
            _ => rng.next() as u8,
        }
    }
}

const INTERESTING_CHARS: &[char] = &[
    '\0',
    '\n',
    '\t',
    '\r',
    ' ',
    '"',
    '\\',
    '$',
    '{',
    '}',
    '!',
    '%',
    '0',
    '-',
    '\u{7F}',
    'é',
    'ß',
    '€',
    '\u{200B}',
    '\u{FEFF}',
    '\u{FFFD}',
    '\u{FFFF}',
    '😀',
    '\u{10FFFF}',
];

impl Unit for char {
    fn random(rng: &mut Rng) -> Self {
        match rng.below(4) {
            0 => INTERESTING_CHARS[rng.below(INTERESTING_CHARS.len())],
            1 | 2 => char::from(b' ' + rng.below(95) as u8),
            _ => char::from_u32(rng.next() as u32 % 0x11_0000).unwrap_or('\u{FFFD}'),
        }
    }
}

/// `input` with one to four random changes: an element replaced, inserted
/// or deleted, a run of elements deleted or repeated, or a run of another
/// input of the corpus put in.
pub(crate) fn mutate<T: Unit>(input: &[T], corpus: &[Vec<T>], rng: &mut Rng) -> Vec<T> {
    let mut out = input.to_vec();
    for _ in 0..=rng.below(4) {
        if out.is_empty() {
            let count = 1 + rng.below(8);
            out.extend((0..count).map(|_| T::random(rng)));
            continue;
        }
        let at = rng.below(out.len());
        match rng.below(6) {
            0 => out[at] = T::random(rng),
            1 => out.insert(rng.below(out.len() + 1), T::random(rng)),
            2 => {
                out.remove(at);
            }
            3 => {
                let end = (at + 1 + rng.below(8)).min(out.len());
                out.drain(at..end);
            }
            4 => {
                let end = (at + 1 + rng.below(8)).min(out.len());
                let run: Vec<T> = out[at..end].to_vec();
                out.splice(end..end, run);
            }
            _ => {
                let other = &corpus[rng.below(corpus.len())];
                if other.is_empty() {
                    continue;
                }
                let start = rng.below(other.len());
                let end = (start + 1 + rng.below(16)).min(other.len());
                let to = rng.below(out.len() + 1);
                out.splice(to..to, other[start..end].iter().copied());
            }
        }
    }
    out
}

/// The shortest input found, by deleting runs of elements, that still
/// fails: what `fails` answers for a candidate. Stops at `until`.
pub(crate) fn minimize<T: Copy>(
    input: Vec<T>,
    until: Instant,
    mut fails: impl FnMut(&[T]) -> bool,
) -> Vec<T> {
    let mut best = input;
    let mut size = best.len().div_ceil(2).max(1);
    let mut at = 0usize;
    for _ in 0..100_000 {
        if best.is_empty() || Instant::now() >= until {
            break;
        }
        if at >= best.len() {
            if size == 1 {
                break;
            }
            size = size.div_ceil(2);
            at = 0;
            continue;
        }
        let end = (at + size).min(best.len());
        let candidate: Vec<T> = best[..at].iter().chain(&best[end..]).copied().collect();
        if fails(&candidate) {
            best = candidate;
        } else {
            at += size;
        }
    }
    best
}

/// `Bytes` as the test report shows them: escaped text, the length, and
/// the hex that `Bytes.from_hex` reads back.
pub(crate) fn describe_bytes(bytes: &[u8]) -> String {
    let mut text = String::from("\"");
    for &byte in bytes {
        match byte {
            b'"' => text.push_str("\\\""),
            b'\\' => text.push_str("\\\\"),
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b'\t' => text.push_str("\\t"),
            b' '..=b'~' => text.push(char::from(byte)),
            _ => text.push_str(&format!("\\x{byte:02x}")),
        }
    }
    text.push('"');
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let unit = if bytes.len() == 1 { "byte" } else { "bytes" };
    format!("{text} ({} {unit}, hex \"{hex}\")", bytes.len())
}

/// A `String` as the test report shows it: a literal that can be pasted
/// into the seeds, and its length in characters, as `.len()` counts.
pub(crate) fn describe_text(text: &str) -> String {
    let mut literal = String::from("\"");
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => literal.push_str("\\\""),
            '\\' => literal.push_str("\\\\"),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => literal.push_str("\\$"),
            c if c.is_control() || matches!(c, '\u{200B}' | '\u{FEFF}' | '\u{FFFF}') => {
                literal.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
            }
            c => literal.push(c),
        }
    }
    literal.push('"');
    let count = text.chars().count();
    let unit = if count == 1 {
        "character"
    } else {
        "characters"
    };
    format!("{literal} ({count} {unit})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_gives_the_same_numbers_every_time() {
        let draw = |seed| {
            let mut rng = Rng::new(seed);
            (rng.next(), rng.next())
        };

        assert_eq!(draw(7), draw(7));
    }

    #[test]
    fn minimize_keeps_only_what_makes_the_input_fail() {
        let input: Vec<u8> = b"abc\xffdef".to_vec();
        let until = Instant::now() + std::time::Duration::from_secs(5);

        assert_eq!(
            minimize(input, until, |candidate| candidate.contains(&0xFF)),
            vec![0xFF]
        );
    }

    #[test]
    fn bytes_are_shown_escaped_with_their_length_and_hex() {
        assert_eq!(
            describe_bytes(b"a\"\xff"),
            "\"a\\\"\\xff\" (3 bytes, hex \"6122ff\")"
        );
    }

    #[test]
    fn text_is_shown_as_a_literal_with_its_length_in_characters() {
        assert_eq!(
            describe_text("é\n${x}\u{1}"),
            "\"é\\n\\${x}\\u{1}\" (7 characters)"
        );
    }
}

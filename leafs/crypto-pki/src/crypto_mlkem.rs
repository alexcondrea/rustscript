//! ML-KEM (FIPS 203), the post-quantum key encapsulation of Go's
//! `crypto/mlkem`: a decapsulation key is its 64-byte seed, an
//! encapsulation key and a ciphertext are the bytes FIPS 203 gives them, so
//! they travel to and from other implementations as they are.
//!
//! Randomness comes from the leaf's own generator and goes in through the
//! deterministic entry points, so the crate's `rand_core` does not have to
//! match the leaf's.

use std::sync::Arc;

use ml_kem::kem::{Decapsulate, KeyExport};
use ml_kem::{B32, MlKem768, MlKem1024, Seed};
use rand::RngCore;

use crate::value::{EnumData, EnumVal, StructVal, Value};

pub(crate) const SEED_LEN: usize = 64;
const ENCAPSULATION_KEY_768: usize = 1184;
const ENCAPSULATION_KEY_1024: usize = 1568;
const CIPHERTEXT_768: usize = 1088;
const CIPHERTEXT_1024: usize = 1568;

/// The parameter sets of `MlKem`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Params {
    MlKem768,
    MlKem1024,
}

impl Params {
    pub(crate) fn of_variant(variant: &str) -> Result<Params, String> {
        match variant {
            "MlKem768" => Ok(Params::MlKem768),
            "MlKem1024" => Ok(Params::MlKem1024),
            other => Err(format!("`MlKem` has no variant `{other}`")),
        }
    }

    fn variant(self) -> &'static str {
        match self {
            Params::MlKem768 => "MlKem768",
            Params::MlKem1024 => "MlKem1024",
        }
    }
}

/// A fresh seed from the system's secure generator.
pub(crate) fn generate_seed() -> Vec<u8> {
    let mut seed = vec![0u8; SEED_LEN];
    rand::rngs::OsRng.fill_bytes(&mut seed);
    seed
}

fn seed_of(seed: &[u8]) -> Result<Seed, String> {
    Seed::try_from(seed).map_err(|_| {
        format!(
            "an ML-KEM decapsulation key is a {SEED_LEN}-byte seed, found {} bytes",
            seed.len()
        )
    })
}

/// The encapsulation key of the decapsulation key `seed`.
pub(crate) fn encapsulation_key(params: Params, seed: &[u8]) -> Result<Vec<u8>, String> {
    let seed = seed_of(seed)?;
    Ok(match params {
        Params::MlKem768 => ml_kem::DecapsulationKey::<MlKem768>::from_seed(seed)
            .encapsulation_key()
            .to_bytes()
            .to_vec(),
        Params::MlKem1024 => ml_kem::DecapsulationKey::<MlKem1024>::from_seed(seed)
            .encapsulation_key()
            .to_bytes()
            .to_vec(),
    })
}

/// The shared key and the ciphertext of `encapsulation_key` for the
/// randomness `m`; the parameter set follows from the key's length.
pub(crate) fn encapsulate(
    encapsulation_key: &[u8],
    m: &[u8; 32],
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let m = B32::from(*m);
    let invalid = |_| "the bytes are no valid ML-KEM encapsulation key".to_string();
    match encapsulation_key.len() {
        ENCAPSULATION_KEY_768 => {
            let key = ml_kem::EncapsulationKey::<MlKem768>::new(
                encapsulation_key.try_into().expect("the length is checked"),
            )
            .map_err(invalid)?;
            let (ciphertext, shared) = key.encapsulate_deterministic(&m);
            Ok((shared.to_vec(), ciphertext.to_vec()))
        }
        ENCAPSULATION_KEY_1024 => {
            let key = ml_kem::EncapsulationKey::<MlKem1024>::new(
                encapsulation_key.try_into().expect("the length is checked"),
            )
            .map_err(invalid)?;
            let (ciphertext, shared) = key.encapsulate_deterministic(&m);
            Ok((shared.to_vec(), ciphertext.to_vec()))
        }
        other => Err(format!(
            "an ML-KEM encapsulation key has {ENCAPSULATION_KEY_768} bytes (ML-KEM-768) or {ENCAPSULATION_KEY_1024} (ML-KEM-1024), found {other}"
        )),
    }
}

/// The shared key of `ciphertext`; a ciphertext of the right length that
/// was not made for this key gives a key unrelated to the sender's
/// (implicit rejection, FIPS 203), never an error.
pub(crate) fn decapsulate(
    params: Params,
    seed: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, String> {
    let seed = seed_of(seed)?;
    let wrong = |expected: usize| {
        format!(
            "an {} ciphertext has {expected} bytes, found {}",
            match params {
                Params::MlKem768 => "ML-KEM-768",
                Params::MlKem1024 => "ML-KEM-1024",
            },
            ciphertext.len()
        )
    };
    Ok(match params {
        Params::MlKem768 => {
            let ciphertext = ciphertext.try_into().map_err(|_| wrong(CIPHERTEXT_768))?;
            ml_kem::DecapsulationKey::<MlKem768>::from_seed(seed)
                .decapsulate(ciphertext)
                .to_vec()
        }
        Params::MlKem1024 => {
            let ciphertext = ciphertext.try_into().map_err(|_| wrong(CIPHERTEXT_1024))?;
            ml_kem::DecapsulationKey::<MlKem1024>::from_seed(seed)
                .decapsulate(ciphertext)
                .to_vec()
        }
    })
}

/// The `params` and the `seed` of an `MlKemKey` value.
pub(crate) fn key_of(value: &Value) -> Result<(Params, &[u8]), String> {
    let Value::Struct(key) = value else {
        return Err(format!("expected an `MlKemKey`, got {value}"));
    };
    let field = |name: &str| {
        key.fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, v)| v)
    };
    match (field("params"), field("seed")) {
        (Some(Value::Enum(params)), Some(Value::Bytes(seed))) => {
            Ok((Params::of_variant(&params.variant)?, seed.as_slice()))
        }
        _ => Err("an `MlKemKey` has `params: MlKem` and `seed: Bytes`".into()),
    }
}

pub(crate) fn key_value(params: Params, seed: Vec<u8>) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "MlKemKey".to_string(),
        fields: vec![
            (
                "params".to_string(),
                Value::Enum(Arc::new(EnumVal {
                    enum_name: "MlKem".to_string(),
                    variant: params.variant().to_string(),
                    data: EnumData::Unit,
                })),
            ),
            ("seed".to_string(), Value::Bytes(Arc::new(seed))),
        ],
    }))
}

pub(crate) fn encapsulation_value(shared_key: Vec<u8>, ciphertext: Vec<u8>) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "MlKemEncapsulation".to_string(),
        fields: vec![
            ("shared_key".to_string(), Value::Bytes(Arc::new(shared_key))),
            ("ciphertext".to_string(), Value::Bytes(Arc::new(ciphertext))),
        ],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha3::Shake128;
    use sha3::digest::{ExtendableOutput, Update, XofReader};

    fn seed(byte: u8) -> Vec<u8> {
        vec![byte; SEED_LEN]
    }

    fn round_trip(params: Params) -> (Vec<u8>, Vec<u8>) {
        let encapsulation = encapsulation_key(params, &seed(7)).unwrap();
        let (shared, ciphertext) = encapsulate(&encapsulation, &[9; 32]).unwrap();
        (shared, decapsulate(params, &seed(7), &ciphertext).unwrap())
    }

    #[test]
    fn both_sides_of_ml_kem_768_share_the_key() {
        let (sent, received) = round_trip(Params::MlKem768);

        assert_eq!(sent, received);
    }

    #[test]
    fn both_sides_of_ml_kem_1024_share_the_key() {
        let (sent, received) = round_trip(Params::MlKem1024);

        assert_eq!(sent, received);
    }

    #[test]
    fn keys_and_ciphertexts_have_the_sizes_of_fips_203() {
        let sizes: Vec<(usize, usize, usize)> = [Params::MlKem768, Params::MlKem1024]
            .into_iter()
            .map(|params| {
                let key = encapsulation_key(params, &seed(1)).unwrap();
                let (shared, ciphertext) = encapsulate(&key, &[2; 32]).unwrap();
                (key.len(), ciphertext.len(), shared.len())
            })
            .collect();

        assert_eq!(sizes, vec![(1184, 1088, 32), (1568, 1568, 32)]);
    }

    #[test]
    fn a_changed_ciphertext_gives_another_key_and_no_error() {
        let key = encapsulation_key(Params::MlKem768, &seed(3)).unwrap();
        let (shared, mut ciphertext) = encapsulate(&key, &[4; 32]).unwrap();
        ciphertext[0] ^= 1;

        let received = decapsulate(Params::MlKem768, &seed(3), &ciphertext).unwrap();

        assert_ne!(received, shared);
    }

    #[test]
    fn a_ciphertext_of_the_other_parameter_set_is_refused() {
        let key = encapsulation_key(Params::MlKem1024, &seed(5)).unwrap();
        let (_, ciphertext) = encapsulate(&key, &[6; 32]).unwrap();

        assert!(decapsulate(Params::MlKem768, &seed(5), &ciphertext).is_err());
    }

    #[test]
    fn a_seed_of_another_length_is_refused() {
        assert!(encapsulation_key(Params::MlKem768, &[0; 32]).is_err());
    }

    #[test]
    fn an_encapsulation_key_of_another_length_is_refused() {
        assert!(encapsulate(&[0; 1000], &[0; 32]).is_err());
    }

    #[test]
    fn an_encapsulation_key_with_coefficients_out_of_range_is_refused() {
        assert!(encapsulate(&[0xff; ENCAPSULATION_KEY_768], &[0; 32]).is_err());
    }

    /// The accumulated vectors of C2SP CCTV for final FIPS 203, as the
    /// `ml-kem` crate checks them: one SHAKE-128 stream gives the seeds,
    /// the randomness and random ciphertexts, a second one hashes every
    /// key, ciphertext and shared key.
    fn accumulated(params: Params, count: usize) -> String {
        let mut inputs = Shake128::default().finalize_xof();
        let mut accumulator = Shake128::default();
        let ciphertext_len = match params {
            Params::MlKem768 => CIPHERTEXT_768,
            Params::MlKem1024 => CIPHERTEXT_1024,
        };
        for _ in 0..count {
            let mut seed = [0u8; SEED_LEN];
            inputs.read(&mut seed);
            let key = encapsulation_key(params, &seed).unwrap();
            accumulator.update(&key);
            accumulator.update(&expanded_decapsulation_key(params, &seed));
            let mut m = [0u8; 32];
            inputs.read(&mut m);
            let (shared, ciphertext) = encapsulate(&key, &m).unwrap();
            accumulator.update(&ciphertext);
            accumulator.update(&shared);
            let mut random = vec![0u8; ciphertext_len];
            inputs.read(&mut random);
            accumulator.update(&decapsulate(params, &seed, &random).unwrap());
        }
        let mut digest = [0u8; 32];
        accumulator.finalize_xof().read(&mut digest);
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[allow(deprecated)]
    fn expanded_decapsulation_key(params: Params, seed: &[u8]) -> Vec<u8> {
        use ml_kem::ExpandedKeyEncoding;
        let seed = seed_of(seed).unwrap();
        match params {
            Params::MlKem768 => ml_kem::DecapsulationKey::<MlKem768>::from_seed(seed)
                .to_expanded_bytes()
                .to_vec(),
            Params::MlKem1024 => ml_kem::DecapsulationKey::<MlKem1024>::from_seed(seed)
                .to_expanded_bytes()
                .to_vec(),
        }
    }

    #[test]
    fn ml_kem_768_gives_the_accumulated_cctv_vectors() {
        assert_eq!(
            accumulated(Params::MlKem768, 100),
            "8d65b902f28edc683cebee2872962fd165a4d197c9e24ec74caa4470270df0b7"
        );
    }

    #[test]
    fn ml_kem_1024_gives_the_accumulated_cctv_vectors() {
        assert_eq!(
            accumulated(Params::MlKem1024, 100),
            "c3ffe9ebecfa479c142656cbfbc6417efa05b77e994fe538eef4daed166363df"
        );
    }
}

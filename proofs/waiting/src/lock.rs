//! Locking a thought with a key that can't unlock it (HPKE, RFC 9180). `lock` is public, the key that opens it is only in the graph.
use crate::R;
use hpke::{
    Deserializable, HpkeError, Kem as _, OpModeR, OpModeS, Serializable,
    aead::{AeadTag, AesGcm256},
    inout::InOutBuf,
    kdf::HkdfSha256,
    kem::X25519HkdfSha256 as Kem,
};
use zeroize::Zeroizing;

const ABOUT: &[u8] = b"noeo waiting 1";
/// The length of a thought would show from outside, so only these sizes exist.
const SIZES: [usize; 4] = [512, 4096, 16384, 65536];
const AROUND: usize = 32 + 16; // the one-time key and the seal
pub const LONGEST: usize = SIZES[3] - 20;

pub struct Pair {
    pub unlock: Zeroizing<Vec<u8>>,
    pub lock: Vec<u8>,
}
pub fn pair() -> Pair {
    let (unlock, lock) = Kem::gen_keypair();
    Pair {
        unlock: Zeroizing::new(unlock.to_bytes().to_vec()),
        lock: lock.to_bytes().to_vec(),
    }
}
pub fn lock_of(unlock: &[u8]) -> R<Vec<u8>> {
    let unlock = <Kem as hpke::Kem>::PrivateKey::from_bytes(unlock).map_err(|e| e.to_string())?;
    Ok(Kem::sk_to_pk(&unlock).to_bytes().to_vec())
}
pub fn right_size(bytes: u64) -> bool {
    SIZES.iter().any(|s| (s + AROUND) as u64 == bytes)
}

pub fn seal(lock: &[u8], id: [u8; 16], text: &[u8]) -> R<Vec<u8>> {
    let size = *SIZES
        .iter()
        .find(|s| text.len() + 20 <= **s)
        .ok_or("too long")?;
    let mut out = vec![0; 32 + size];
    out[32..48].copy_from_slice(&id);
    out[48..52].copy_from_slice(&(text.len() as u32).to_le_bytes());
    out[52..52 + text.len()].copy_from_slice(text);
    let lock = <Kem as hpke::Kem>::PublicKey::from_bytes(lock).map_err(|e| e.to_string())?;
    let done = hpke::single_shot_seal_inout_detached::<AesGcm256, HkdfSha256, Kem>(
        &OpModeS::Base,
        &lock,
        ABOUT,
        InOutBuf::from(&mut out[32..]),
        b"",
    );
    let (once, tag) = match done {
        Ok(x) => x,
        Err(e) => {
            zeroize::Zeroize::zeroize(&mut out);
            return Err(e.to_string().into());
        }
    };
    out[..32].copy_from_slice(&once.to_bytes());
    out.extend_from_slice(&tag.to_bytes());
    Ok(out)
}

pub fn open(unlock: &[u8], sealed: &[u8]) -> Result<([u8; 16], Zeroizing<String>), HpkeError> {
    if !right_size(sealed.len() as u64) {
        return Err(HpkeError::OpenError);
    }
    let (once, rest) = sealed.split_at(32);
    let (words, tag) = rest.split_at(rest.len() - 16);
    let mut words = Zeroizing::new(words.to_vec());
    hpke::single_shot_open_inout_detached::<AesGcm256, HkdfSha256, Kem>(
        &OpModeR::Base,
        &<Kem as hpke::Kem>::PrivateKey::from_bytes(unlock)?,
        &<Kem as hpke::Kem>::EncappedKey::from_bytes(once)?,
        ABOUT,
        InOutBuf::from(words.as_mut_slice()),
        b"",
        &AeadTag::from_bytes(tag)?,
    )?;
    let long = u32::from_le_bytes(words[16..20].try_into().unwrap_or_default()) as usize;
    let text = words
        .get(20..20 + long)
        .and_then(|t| std::str::from_utf8(t).ok())
        .ok_or(HpkeError::OpenError)?;
    Ok((
        words[..16].try_into().unwrap_or_default(),
        Zeroizing::new(text.to_string()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_right_key_opens_it_and_nothing_may_change() {
        let (a, b) = (pair(), pair());
        let sealed = seal(&a.lock, [7; 16], "a thought, é".as_bytes()).unwrap();
        assert_eq!(sealed.len(), seal(&a.lock, [7; 16], b"").unwrap().len());
        let (id, text) = open(&a.unlock, &sealed).unwrap();
        assert_eq!((id, text.as_str()), ([7; 16], "a thought, é"));
        assert_eq!(lock_of(&a.unlock).unwrap(), a.lock);
        assert!(open(&b.unlock, &sealed).is_err());
        for i in [0, 40, sealed.len() - 1] {
            let mut bad = sealed.clone();
            bad[i] ^= 1;
            assert!(open(&a.unlock, &bad).is_err());
        }
        assert!(open(&a.unlock, &sealed[..100]).is_err() && open(&a.unlock, &[]).is_err());
        assert!(
            seal(&a.lock, [0; 16], &vec![b'x'; LONGEST]).is_ok()
                && seal(&a.lock, [0; 16], &vec![b'x'; LONGEST + 1]).is_err()
        );
    }
}

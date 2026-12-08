use sha2::{Digest, Sha256};

pub(crate) struct RequestHash([u8; 32]);

impl RequestHash {
    pub(crate) fn from_parts<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> Self {
        let mut hasher = Sha256::new();

        for part in parts {
            let len = u64::try_from(part.len()).expect("request part length must fit into u64");
            // Length-prefixing prevents ambiguous concatenations:
            // ["ab", "c"] and ["a", "bc"] produce different hashes.
            hasher.update(len.to_be_bytes());
            hasher.update(part);
        }

        Self(hasher.finalize().into())
    }
}

impl AsRef<[u8; 32]> for RequestHash {
    fn as_ref(&self) -> &[u8; 32] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_prefix_prevents_ambiguous_concatenation() {
        let a = RequestHash::from_parts([b"ab".as_slice(), b"c"]);
        let b = RequestHash::from_parts([b"a".as_slice(), b"bc"]);
        assert_ne!(a.as_ref(), b.as_ref());
    }
}

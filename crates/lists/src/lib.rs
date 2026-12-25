//! The signed lists. There is one small file that says which lists there are now, with a signature, and one packed file
//! for each list, named after what is in it. So a list can never change without the signed file changing too, and
//! somebody who controls the server or the network can not hide a hole or make one up.
//!
//! They can still keep new lists from us. That is why the signed file says when it was made, and Lockline shows its
//! age, and never goes back to an older one.

use flate2::read::GzDecoder;
use ring::digest::{SHA256, digest};
use ring::signature::{ED25519, Ed25519KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;

/// The name of the signed file.
pub const INDEX: &str = "lists.json";

/// Goes in front of what is signed, so that a signature for something else can never be used here.
const PURPOSE: &[u8] = b"lockline lists 1\n";

/// No real list is this large.
pub const LARGEST: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    /// When it was made, in seconds since 1970. A later one has a larger number.
    pub made: u64,
    pub lists: BTreeMap<String, List>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    /// SHA-256 of the list before it is packed.
    pub hash: String,
    pub size: u64,
}

impl List {
    pub fn of(content: &[u8]) -> List {
        List {
            hash: hex(digest(&SHA256, content).as_ref()),
            size: content.len() as u64,
        }
    }

    /// The name of the packed file.
    pub fn file(&self) -> String {
        format!("{}.gz", self.hash)
    }

    /// Unpacks it, and checks that it is the right one. It never takes more memory than the signed size.
    pub fn open(&self, packed: impl Read) -> Result<Vec<u8>, String> {
        if self.size > LARGEST {
            return Err("the list is too large".into());
        }
        let mut content = Vec::new();
        let read = GzDecoder::new(packed).take(self.size + 1).read_to_end(&mut content);
        read.map_err(|error| format!("the list is damaged: {error}"))?;
        if List::of(&content) != *self {
            return Err("the list is not the one that was signed".into());
        }
        Ok(content)
    }
}

impl Index {
    /// The signature as a line of its own, and then the text that it is for.
    pub fn sign(&self, key: &Ed25519KeyPair) -> Result<Vec<u8>, String> {
        let text = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        let signature = key.sign(&[PURPOSE, &text].concat());
        Ok([hex(signature.as_ref()).as_bytes(), b"\n", &text].concat())
    }

    /// Reads nothing before the signature is right. There can be two keys, for the time when one takes over.
    pub fn open(file: &[u8], keys: &[[u8; 32]]) -> Result<Index, String> {
        let wrong = || "The lists do not have the right signature, so I did not use them".to_string();
        let end = file.iter().position(|byte| *byte == b'\n').ok_or_else(wrong)?;
        let (signature, text) = (from_hex(&file[..end]).ok_or_else(wrong)?, &file[end + 1..]);
        let signed = [PURPOSE, text].concat();
        let right = |key: &[u8; 32]| {
            UnparsedPublicKey::new(&ED25519, key)
                .verify(&signed, &signature)
                .is_ok()
        };
        if !keys.iter().any(right) {
            return Err(wrong());
        }
        let index: Index = serde_json::from_slice(text).map_err(|error| format!("The lists are damaged: {error}"))?;
        // The hash becomes a part of an address.
        let plain = |list: &List| list.hash.len() == 64 && list.hash.bytes().all(|byte| byte.is_ascii_hexdigit());
        index
            .lists
            .values()
            .all(plain)
            .then_some(index)
            .ok_or_else(|| "The lists are damaged".into())
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex(text: &[u8]) -> Option<Vec<u8>> {
    let digit = |byte: u8| char::from(byte).to_digit(16).map(|digit| digit as u8);
    if !text.len().is_multiple_of(2) {
        return None;
    }
    text.chunks_exact(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use ring::signature::KeyPair;
    use std::io::Write;

    fn key(seed: u8) -> (Ed25519KeyPair, [u8; 32]) {
        let key = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
        let public = key.public_key().as_ref().try_into().unwrap();
        (key, public)
    }

    fn pack(content: &[u8]) -> Vec<u8> {
        let mut packed = GzEncoder::new(Vec::new(), Compression::best());
        packed.write_all(content).unwrap();
        packed.finish().unwrap()
    }

    #[test]
    fn only_takes_what_was_signed() {
        let ((ours, public), (theirs, _)) = (key(1), key(2));
        let index = Index {
            made: 5,
            lists: [("npm.txt".to_string(), List::of(b"a"))].into(),
        };
        let file = index.sign(&ours).unwrap();
        assert_eq!(Index::open(&file, &[public]), Ok(index.clone()));
        assert_eq!(Index::open(&file, &[key(3).1, public]), Ok(index.clone()));
        assert!(Index::open(&file, &[]).is_err());
        assert!(Index::open(&index.sign(&theirs).unwrap(), &[public]).is_err());
        for at in 0..file.len() {
            let mut changed = file.clone();
            changed[at] ^= 1;
            assert!(Index::open(&changed, &[public]).is_err(), "byte {at}");
            assert!(Index::open(&file[..at], &[public]).is_err(), "cut at {at}");
        }
    }

    #[test]
    fn only_opens_the_right_list() {
        let list = List::of(b"web");
        assert_eq!(list.open(pack(b"web").as_slice()), Ok(b"web".to_vec()));
        assert!(list.open(pack(b"weB").as_slice()).is_err());
        assert!(list.open(&b"web"[..]).is_err());
        // A small file that becomes a very large one is stopped at the signed size.
        assert!(list.open(pack(&vec![0; 2_000_000]).as_slice()).is_err());
    }
}

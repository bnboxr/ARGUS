//! The Phase I keyring and the key roles (`spec/boot-key-revocation-v1.md` §2, §3).
//!
//! In Phase I the trust set is compiled into the loader. This module is that
//! set, in one place, so the manifest check and the revocation-list check
//! resolve a `key_id` through the same lookup and disagree about nothing.
//!
//! What a keyring is *not*: it is not an enrolment mechanism. Nothing here can
//! add a key at runtime — the array is filled at compile time and a loader that
//! trusts another key is a newly built loader, signed with K1
//! (`spec/boot-key-revocation-v1.md` §7.1).
//!
//! Roles are the spec's numbering, kept verbatim because they go on the wire in
//! `KEYREV.MF` (§4.2): 1 = K1 (`db`), 2 = K2 (detached kernel signature,
//! reserved and refused in v1), 3 = K3 (`ARGUS.MF`), 4 = K5 (recovery). The role
//! is not part of a key's identity — the same key used in two roles has the
//! same `key_id` — so `lookup` matches on the id and callers that care about
//! the role ask for it explicitly.

use crate::rsa::PublicKey;

/// The most keys a Phase I keyring can hold: K1, K2, K3, K5.
pub const MAX_KEYS: usize = 4;

pub const ROLE_K1: u8 = 1;
pub const ROLE_K2: u8 = 2;
pub const ROLE_K3: u8 = 3;
pub const ROLE_K5: u8 = 4;

/// The role as the spec and the serial log name it.
pub fn role_name(role: u8) -> &'static str {
    match role {
        ROLE_K1 => "K1",
        ROLE_K2 => "K2",
        ROLE_K3 => "K3",
        ROLE_K5 => "K5",
        _ => "?",
    }
}

/// One key with the role the compiled build trusts it in.
#[derive(Clone, Copy)]
pub struct KeyringEntry {
    pub role: u8,
    pub key: PublicKey,
}

impl KeyringEntry {
    const fn zero() -> KeyringEntry {
        KeyringEntry {
            role: 0,
            key: PublicKey { n: [0u8; 256], e: 0 },
        }
    }
    pub fn key_id(&self) -> [u8; 16] {
        self.key.key_id()
    }
}

/// A fixed-size set of trusted public keys. No allocation, no mutation at
/// runtime.
#[derive(Clone, Copy)]
pub struct Keyring {
    entries: [KeyringEntry; MAX_KEYS],
    count: usize,
}

impl Keyring {
    pub const fn empty() -> Keyring {
        Keyring {
            entries: [KeyringEntry::zero(); MAX_KEYS],
            count: 0,
        }
    }

    /// Add a key in a role. A fifth key is dropped: `MAX_KEYS` is the whole
    /// Phase I hierarchy, and a silent overflow would trust a key in the wrong
    /// role. The loader's own keyring is a `const`, so an overflow is a build
    /// concern, checked by `tests/crypto-kat.sh`.
    pub const fn add(mut self, role: u8, key: PublicKey) -> Keyring {
        if self.count < MAX_KEYS {
            self.entries[self.count] = KeyringEntry { role, key };
            self.count += 1;
        }
        self
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn get(&self, index: usize) -> Option<&KeyringEntry> {
        if index < self.count {
            Some(&self.entries[index])
        } else {
            None
        }
    }

    /// Resolve a `key_id` to the key in the ring, whatever its role.
    pub fn lookup(&self, key_id: &[u8; 16]) -> Option<&KeyringEntry> {
        let mut i = 0;
        while i < self.count {
            let e = &self.entries[i];
            if &e.key.key_id() == key_id {
                return Some(e);
            }
            i += 1;
        }
        None
    }

    /// Resolve a `key_id` only when it is in the ring **in this role**. For
    /// the manifest that is `ROLE_K3`; for a revocation list's signer it is the
    /// `signer_role` the file declares.
    pub fn lookup_role(&self, key_id: &[u8; 16], role: u8) -> Option<&KeyringEntry> {
        match self.lookup(key_id) {
            Some(e) if e.role == role => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const K3: PublicKey = PublicKey { n: [0x03; 256], e: 65537 };
    const K1: PublicKey = PublicKey { n: [0x01; 256], e: 65537 };
    const K5: PublicKey = PublicKey { n: [0x05; 256], e: 65537 };

    fn ring() -> Keyring {
        Keyring::empty()
            .add(ROLE_K3, K3)
            .add(ROLE_K1, K1)
            .add(ROLE_K5, K5)
    }

    #[test]
    fn lookup_by_id_and_role() {
        let r = ring();
        assert_eq!(r.len(), 3);
        assert_eq!(r.lookup(&K3.key_id()).map(|e| e.role), Some(ROLE_K3));
        assert_eq!(r.lookup(&K1.key_id()).map(|e| e.role), Some(ROLE_K1));
        assert_eq!(r.lookup(&K5.key_id()).map(|e| e.role), Some(ROLE_K5));
        assert!(r.lookup(&[0xaa; 16]).is_none());
    }

    #[test]
    fn lookup_role_refuses_the_wrong_role() {
        let r = ring();
        assert!(r.lookup_role(&K3.key_id(), ROLE_K3).is_some());
        assert!(r.lookup_role(&K3.key_id(), ROLE_K1).is_none());
        // K2 has no key in the ring in Phase I.
        assert!(r.lookup_role(&K3.key_id(), ROLE_K2).is_none());
    }

    #[test]
    fn max_keys_is_a_hard_cap() {
        let mut r = Keyring::empty();
        for i in 0..8u8 {
            r = r.add(ROLE_K3, PublicKey { n: [i; 256], e: 3 });
        }
        assert_eq!(r.len(), MAX_KEYS);
    }

    #[test]
    fn role_names_are_the_spec_s() {
        assert_eq!(role_name(ROLE_K1), "K1");
        assert_eq!(role_name(ROLE_K2), "K2");
        assert_eq!(role_name(ROLE_K3), "K3");
        assert_eq!(role_name(ROLE_K5), "K5");
        assert_eq!(role_name(9), "?");
    }
}

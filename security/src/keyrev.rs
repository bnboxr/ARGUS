//! `\ARGUS\KEYREV.MF` — the signed key-revocation list,
//! `spec/boot-key-revocation-v1.md` §4 and §5.
//!
//! One definition of the 740-byte record, shared by the loader (`bootloader/`)
//! and the host tool (`tools/sign-manifest`), the same way `abmeta.rs` and
//! `confirm.rs` are shared: field order, endianness and padding cannot drift
//! between the signer and the verifier because there is only one codec.
//!
//! Layout, little-endian, 740 bytes (spec §4.2):
//!
//! | offset | size | field |
//! |--------|------|-------|
//! | 0x000  | 8    | `magic` = `"ARGUSKR\0"` |
//! | 0x008  | 4    | `fmt_version` = 1 |
//! | 0x00C  | 4    | `flags` = 0 |
//! | 0x010  | 8    | `rev_seq` |
//! | 0x018  | 8    | `issued_counter` |
//! | 0x020  | 1    | `entry_count` (0..=8) |
//! | 0x021  | 1    | `signer_role` (1 = K1, 3 = K3) |
//! | 0x022  | 2    | `pad` = 0 |
//! | 0x024  | 16   | `signer_key_id` |
//! | 0x034  | 12   | `pad` = 0 |
//! | 0x040  | 8x48 | entries |
//! | 0x1C0  | 32   | `payload_digest` = SHA-256 of `[0, 0x1C0)` |
//! | 0x1E0  | 2    | `sig_alg` = 1 (RSA-2048 PKCS#1 v1.5 / SHA-256) |
//! | 0x1E2  | 2    | `sig_len` = 256 |
//! | 0x1E4  | 256  | `signature` over SHA-256(`payload_digest`) |
//!
//! The file on the ESP is 8192 bytes: two 4096-byte copies, at 0 and 4096,
//! each holding one independently signed record. `FILE_SIZE` and `COPY_SIZE`
//! are here so reader and writer agree on them too.
//!
//! What the code enforces, and what it deliberately does not:
//!
//! * The whole list is valid or invalid. One bad entry invalidates the file
//!   (§4.3: "nicio aplicare parțială").
//! * Fail-open is the loader's choice, not this module's: a list that fails
//!   `verify` is reported as an error and the loader boots without revocations
//!   and says `event=not_applied` (§4.4). This module never invents a refusal
//!   from a broken file.
//! * An entry is **active** when `effective_floor >= effective_security_version`
//!   and **pending** otherwise (§5). The floor does not live here; the caller
//!   passes it to [`RevocationSet::lookup`], so the rule has one home.
//!
//! Error codes. Spec §4.4 writes `E_KEYREV_INVALID` for an invalid list and
//! §11 K10 names `E_KEYREV_FORMAT` for rule violations (role 1/2, duplicate,
//! self-revocation). Both are kept, split by cause so neither test is lying:
//! a structural or rule violation is `E_KEYREV_FORMAT`, a digest/signature or
//! signer-authority failure is `E_KEYREV_INVALID`. Both mean exactly the same
//! thing to the loader: the file is invalid in its entirety and is not applied.

use crate::keys::{self, Keyring, ROLE_K1, ROLE_K3, ROLE_K5};
use crate::rsa::{self, PublicKey};
use crate::sha256;

pub const MAGIC: [u8; 8] = *b"ARGUSKR\0";
pub const FORMAT_VERSION: u32 = 1;
pub const SIZE: usize = 740;
/// Bytes covered by `payload_digest`: header + entries.
pub const PAYLOAD_LEN: usize = 0x1C0;
pub const SIGNATURE_OFFSET: usize = 0x1E4;
/// One copy of the record inside `KEYREV.MF`; the file holds two.
pub const COPY_SIZE: usize = 4096;
/// The preallocated file size: two copies, never resized (spec §4.1).
pub const FILE_SIZE: usize = 8192;
pub const MAX_ENTRIES: usize = 8;
pub const ENTRY_SIZE: usize = 48;
pub const ENTRIES_OFFSET: usize = 0x40;
pub const SIG_ALG_RSA2048_PKCS1_SHA256: u16 = 1;
pub const SIG_LEN: u16 = 256;
pub const ACTION_REVOKE: u8 = 1;

/// One entry: revoke `key_id` (in `role`) from `effective_security_version`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub role: u8,
    pub action: u8,
    pub key_id: [u8; 16],
    pub effective_security_version: u64,
    /// Informative only: the loader does not check that the replacement key
    /// exists, and an entry is not invalid when it is zero (§4.2).
    pub replacement_key_id: [u8; 16],
}

impl Entry {
    pub const fn zero() -> Entry {
        Entry {
            role: 0,
            action: 0,
            key_id: [0u8; 16],
            effective_security_version: 0,
            replacement_key_id: [0u8; 16],
        }
    }
}

/// The decoded list. Fields keep the spec's names so the specification can be
/// read alongside the code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RevocationList {
    pub fmt_version: u32,
    pub flags: u32,
    pub rev_seq: u64,
    pub issued_counter: u64,
    pub entry_count: u8,
    pub signer_role: u8,
    pub signer_key_id: [u8; 16],
    pub entries: [Entry; MAX_ENTRIES],
    pub payload_digest: [u8; 32],
    pub sig_alg: u16,
    pub sig_len: u16,
    pub signature: [u8; 256],
}

/// Why a list was refused. `code()` is the string the serial log carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyrevError {
    /// Fewer than `SIZE` bytes: a truncated copy, not a list.
    TooShort(usize),
    BadMagic,
    UnsupportedFormat(u32),
    UnsupportedFlags(u32),
    NonZeroPad(&'static str),
    BadEntryCount(u8),
    /// `signer_role` is not K1 or K3: K5 never signs a revocation, K2 is reserved.
    BadSignerRole(u8),
    BadAction(u8),
    /// Entry role 1 (K1) or 2 (K2), or anything else outside {3, 4}.
    BadRole(u8),
    /// `entry.key_id == signer_key_id`.
    SelfRevocation,
    DuplicateKey([u8; 16]),
    ReplacementEqualsKey([u8; 16]),
    /// Entry slot at or after `entry_count` is not all zero.
    TrailingNonZero(u8),
    UnknownSigner([u8; 16]),
    /// The key is in the ring, but not in the role the file declares.
    SignerRoleMismatch { declared: u8, actual: u8 },
    /// The §3 table forbids this (signer, target) combination.
    NotPermitted { signer_role: u8, target_role: u8, key_id: [u8; 16] },
    PayloadDigestMismatch,
    UnsupportedSigAlg(u16),
    BadSigLen(u16),
    SignatureInvalid,
}

impl KeyrevError {
    pub fn code(&self) -> &'static str {
        match self {
            KeyrevError::TooShort(_)
            | KeyrevError::BadMagic
            | KeyrevError::UnsupportedFormat(_)
            | KeyrevError::UnsupportedFlags(_)
            | KeyrevError::NonZeroPad(_)
            | KeyrevError::BadEntryCount(_)
            | KeyrevError::BadSignerRole(_)
            | KeyrevError::BadAction(_)
            | KeyrevError::BadRole(_)
            | KeyrevError::SelfRevocation
            | KeyrevError::DuplicateKey(_)
            | KeyrevError::ReplacementEqualsKey(_)
            | KeyrevError::TrailingNonZero(_)
            | KeyrevError::NotPermitted { .. }
            | KeyrevError::UnsupportedSigAlg(_)
            | KeyrevError::BadSigLen(_) => "E_KEYREV_FORMAT",
            KeyrevError::UnknownSigner(_)
            | KeyrevError::SignerRoleMismatch { .. }
            | KeyrevError::PayloadDigestMismatch
            | KeyrevError::SignatureInvalid => "E_KEYREV_INVALID",
        }
    }

    /// Human-readable detail for the serial line. Static text: the loader
    /// prints the code, the detail and the copy; the numbers are in the code.
    pub fn detail(&self) -> &'static str {
        match self {
            KeyrevError::TooShort(_) => "copy shorter than 740 bytes",
            KeyrevError::BadMagic => "magic is not ARGUSKR\\0",
            KeyrevError::UnsupportedFormat(_) => "unsupported fmt_version",
            KeyrevError::UnsupportedFlags(_) => "unknown flag bits set",
            KeyrevError::NonZeroPad(_) => "padding is not zero",
            KeyrevError::BadEntryCount(_) => "entry_count is over 8",
            KeyrevError::BadSignerRole(_) => "signer_role is not K1 or K3",
            KeyrevError::BadAction(_) => "action is not 1 (REVOKE)",
            KeyrevError::BadRole(_) => "entry role is not K3 or K5",
            KeyrevError::SelfRevocation => "an entry revokes its own signer",
            KeyrevError::DuplicateKey(_) => "the same key_id appears twice",
            KeyrevError::ReplacementEqualsKey(_) => "replacement_key_id equals key_id",
            KeyrevError::TrailingNonZero(_) => "an entry past entry_count is not zero",
            KeyrevError::UnknownSigner(_) => "signer_key_id is not a compiled key",
            KeyrevError::SignerRoleMismatch { .. } => "signer_role does not match the key's role",
            KeyrevError::NotPermitted { .. } => "the signer may not revoke that role",
            KeyrevError::PayloadDigestMismatch => "payload_digest does not cover these fields",
            KeyrevError::UnsupportedSigAlg(_) => "unsupported sig_alg",
            KeyrevError::BadSigLen(_) => "sig_len is not 256",
            KeyrevError::SignatureInvalid => "signature does not verify",
        }
    }
}

fn put_u16(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}
fn put_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_u64(buf: &mut [u8], off: usize, v: u64) {
    buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
}
fn get_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}
fn get_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}
fn get_u64(buf: &[u8], off: usize) -> u64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&buf[off..off + 8]);
    u64::from_le_bytes(b)
}
fn get_array<const N: usize>(buf: &[u8], off: usize) -> [u8; N] {
    let mut b = [0u8; N];
    b.copy_from_slice(&buf[off..off + N]);
    b
}

impl RevocationList {
    /// A list with every field zero except the format constants.
    pub const fn blank() -> RevocationList {
        RevocationList {
            fmt_version: FORMAT_VERSION,
            flags: 0,
            rev_seq: 1,
            issued_counter: 1,
            entry_count: 0,
            signer_role: ROLE_K3,
            signer_key_id: [0u8; 16],
            entries: [Entry::zero(); MAX_ENTRIES],
            payload_digest: [0u8; 32],
            sig_alg: SIG_ALG_RSA2048_PKCS1_SHA256,
            sig_len: SIG_LEN,
            signature: [0u8; 256],
        }
    }

    /// Serialise to the wire format. `payload_digest` and `signature` are
    /// written as stored; computing them is the signer's job.
    pub fn encode(&self) -> [u8; SIZE] {
        let mut b = [0u8; SIZE];
        b[0..8].copy_from_slice(&MAGIC);
        put_u32(&mut b, 0x008, self.fmt_version);
        put_u32(&mut b, 0x00C, self.flags);
        put_u64(&mut b, 0x010, self.rev_seq);
        put_u64(&mut b, 0x018, self.issued_counter);
        b[0x020] = self.entry_count;
        b[0x021] = self.signer_role;
        b[0x024..0x034].copy_from_slice(&self.signer_key_id);
        for i in 0..MAX_ENTRIES {
            let e = &self.entries[i];
            let o = ENTRIES_OFFSET + i * ENTRY_SIZE;
            b[o] = e.role;
            b[o + 1] = e.action;
            b[o + 8..o + 24].copy_from_slice(&e.key_id);
            put_u64(&mut b, o + 24, e.effective_security_version);
            b[o + 32..o + 48].copy_from_slice(&e.replacement_key_id);
        }
        b[0x1C0..0x1E0].copy_from_slice(&self.payload_digest);
        put_u16(&mut b, 0x1E0, self.sig_alg);
        put_u16(&mut b, 0x1E2, self.sig_len);
        b[SIGNATURE_OFFSET..SIGNATURE_OFFSET + 256].copy_from_slice(&self.signature);
        b
    }

    /// SHA-256 over every field before `payload_digest`.
    pub fn compute_payload_digest(&self) -> [u8; 32] {
        let encoded = self.encode();
        sha256::digest(&encoded[..PAYLOAD_LEN])
    }

    /// The digest the RSA signature is computed over: SHA-256 of the 32-byte
    /// `payload_digest`. Same two levels as the manifest.
    pub fn signing_digest(&self) -> [u8; 32] {
        sha256::digest(&self.payload_digest)
    }

    /// Parse and apply the rules that do not need the keyring (§4.3 rules 1–4,
    /// plus the format constants). Does **not** check the signer, the §3
    /// table, the digest or the signature — that is [`verify`].
    pub fn decode(bytes: &[u8]) -> Result<RevocationList, KeyrevError> {
        if bytes.len() < SIZE {
            return Err(KeyrevError::TooShort(bytes.len()));
        }
        if bytes[0..8] != MAGIC {
            return Err(KeyrevError::BadMagic);
        }

        let mut entries = [Entry::zero(); MAX_ENTRIES];
        for i in 0..MAX_ENTRIES {
            let o = ENTRIES_OFFSET + i * ENTRY_SIZE;
            entries[i] = Entry {
                role: bytes[o],
                action: bytes[o + 1],
                key_id: get_array(bytes, o + 8),
                effective_security_version: get_u64(bytes, o + 24),
                replacement_key_id: get_array(bytes, o + 32),
            };
        }

        let m = RevocationList {
            fmt_version: get_u32(bytes, 0x008),
            flags: get_u32(bytes, 0x00C),
            rev_seq: get_u64(bytes, 0x010),
            issued_counter: get_u64(bytes, 0x018),
            entry_count: bytes[0x020],
            signer_role: bytes[0x021],
            signer_key_id: get_array(bytes, 0x024),
            entries,
            payload_digest: get_array(bytes, 0x1C0),
            sig_alg: get_u16(bytes, 0x1E0),
            sig_len: get_u16(bytes, 0x1E2),
            signature: get_array(bytes, SIGNATURE_OFFSET),
        };

        // Rule 1–2: format constants and padding.
        if m.fmt_version != FORMAT_VERSION {
            return Err(KeyrevError::UnsupportedFormat(m.fmt_version));
        }
        if m.flags != 0 {
            return Err(KeyrevError::UnsupportedFlags(m.flags));
        }
        if bytes[0x022] != 0 || bytes[0x023] != 0 {
            return Err(KeyrevError::NonZeroPad("header 0x022"));
        }
        if bytes[0x034..0x040].iter().any(|b| *b != 0) {
            return Err(KeyrevError::NonZeroPad("header 0x034"));
        }
        if m.sig_alg != SIG_ALG_RSA2048_PKCS1_SHA256 {
            return Err(KeyrevError::UnsupportedSigAlg(m.sig_alg));
        }
        if m.sig_len != SIG_LEN {
            return Err(KeyrevError::BadSigLen(m.sig_len));
        }
        if m.signer_role != ROLE_K1 && m.signer_role != ROLE_K3 {
            return Err(KeyrevError::BadSignerRole(m.signer_role));
        }

        // Rule 3: entry_count and the entries past it.
        if m.entry_count as usize > MAX_ENTRIES {
            return Err(KeyrevError::BadEntryCount(m.entry_count));
        }
        for i in m.entry_count as usize..MAX_ENTRIES {
            let o = ENTRIES_OFFSET + i * ENTRY_SIZE;
            if bytes[o..o + ENTRY_SIZE].iter().any(|b| *b != 0) {
                return Err(KeyrevError::TrailingNonZero(i as u8));
            }
        }

        // Rule 4: every entry on its own.
        for i in 0..m.entry_count as usize {
            let o = ENTRIES_OFFSET + i * ENTRY_SIZE;
            let e = &m.entries[i];
            if bytes[o + 2..o + 8].iter().any(|b| *b != 0) {
                return Err(KeyrevError::NonZeroPad("entry"));
            }
            if e.action != ACTION_REVOKE {
                return Err(KeyrevError::BadAction(e.action));
            }
            if e.role != ROLE_K3 && e.role != ROLE_K5 {
                return Err(KeyrevError::BadRole(e.role));
            }
            if e.key_id == m.signer_key_id {
                return Err(KeyrevError::SelfRevocation);
            }
            if e.replacement_key_id == e.key_id {
                return Err(KeyrevError::ReplacementEqualsKey(e.key_id));
            }
            for j in 0..i {
                if m.entries[j].key_id == e.key_id {
                    return Err(KeyrevError::DuplicateKey(e.key_id));
                }
            }
        }

        Ok(m)
    }
}

/// Is `signer` allowed to revoke `target`? The table of spec §3, verbatim:
/// K1 → {K3, K5}; K3 → {K5}; K5 → nothing; nobody → K1; K2 neither as signer
/// nor as target in v1.
pub fn permitted(signer_role: u8, target_role: u8) -> bool {
    match signer_role {
        ROLE_K1 => target_role == ROLE_K3 || target_role == ROLE_K5,
        ROLE_K3 => target_role == ROLE_K5,
        _ => false,
    }
}

/// Full validation: rules 1–4 via [`RevocationList::decode`], then the signer
/// resolves in `keyring` in the declared role (5), the §3 table (6), the
/// payload digest (7) and the RSA signature (8).
pub fn verify(bytes: &[u8], keyring: &Keyring) -> Result<RevocationList, KeyrevError> {
    let m = RevocationList::decode(bytes)?;

    // Rule 5: the signer is a compiled key, in the role the file declares.
    let signer: &keys::KeyringEntry = match keyring.lookup(&m.signer_key_id) {
        None => return Err(KeyrevError::UnknownSigner(m.signer_key_id)),
        Some(e) if e.role != m.signer_role => {
            return Err(KeyrevError::SignerRoleMismatch {
                declared: m.signer_role,
                actual: e.role,
            })
        }
        Some(e) => e,
    };

    // Rule 6: authority flows strictly down the §3 table.
    for i in 0..m.entry_count as usize {
        let e = &m.entries[i];
        if !permitted(m.signer_role, e.role) {
            return Err(KeyrevError::NotPermitted {
                signer_role: m.signer_role,
                target_role: e.role,
                key_id: e.key_id,
            });
        }
    }

    // Rule 7: cheap corruption check before the RSA operation.
    if m.compute_payload_digest() != m.payload_digest {
        return Err(KeyrevError::PayloadDigestMismatch);
    }

    // Rule 8: the signature, over SHA-256(payload_digest) with the same
    // verifier the manifest uses.
    match rsa::verify_pkcs1v15_sha256(&signer.key, &m.signing_digest(), &m.signature) {
        Ok(()) => Ok(m),
        Err(_) => Err(KeyrevError::SignatureInvalid),
    }
}

/// What a key's revocation state is at a given effective floor (§5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// No entry names this key.
    Absent,
    /// An entry names it, but `effective_floor < effective_security_version`.
    Pending { role: u8, effective: u64 },
    /// An entry names it and `effective_floor >= effective_security_version`.
    Active { role: u8, effective: u64 },
}

/// The list as the loader holds it: either a validated list or nothing. It
/// carries no validity flag because an invalid list is never turned into a
/// `RevocationSet` — the loader boots with `absent` and says `not_applied`.
#[derive(Clone, Copy)]
pub struct RevocationSet {
    pub present: bool,
    pub rev_seq: u64,
    pub signer_role: u8,
    entry_count: u8,
    entries: [Entry; MAX_ENTRIES],
}

impl RevocationSet {
    pub const fn absent() -> RevocationSet {
        RevocationSet {
            present: false,
            rev_seq: 0,
            signer_role: 0,
            entry_count: 0,
            entries: [Entry::zero(); MAX_ENTRIES],
        }
    }

    pub fn from_list(l: &RevocationList) -> RevocationSet {
        let mut entries = [Entry::zero(); MAX_ENTRIES];
        let mut i = 0;
        while i < l.entry_count as usize && i < MAX_ENTRIES {
            entries[i] = l.entries[i];
            i += 1;
        }
        RevocationSet {
            present: true,
            rev_seq: l.rev_seq,
            signer_role: l.signer_role,
            entry_count: i as u8,
            entries,
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries[..self.entry_count as usize]
    }

    pub fn len(&self) -> usize {
        self.entry_count as usize
    }

    pub fn is_empty(&self) -> bool {
        self.entry_count == 0
    }

    /// The one rule of §5: an entry is active when the effective floor has
    /// reached its `effective_security_version`, pending until then. Matching
    /// is on `key_id` — the role is carried for the log, never used to skip a
    /// key, because a key used in two roles has one id (spec §2).
    pub fn lookup(&self, key_id: &[u8; 16], effective_floor: u64) -> Status {
        let mut i = 0;
        let mut found: Option<Entry> = None;
        while i < self.entry_count as usize {
            if &self.entries[i].key_id == key_id {
                // Duplicates are rejected at validation; if a future format
                // ever allowed them, the highest effective wins (most cautious).
                match found {
                    Some(f) if f.effective_security_version >= self.entries[i].effective_security_version => {}
                    _ => found = Some(self.entries[i]),
                }
            }
            i += 1;
        }
        match found {
            None => Status::Absent,
            Some(e) if effective_floor >= e.effective_security_version => Status::Active {
                role: e.role,
                effective: e.effective_security_version,
            },
            Some(e) => Status::Pending {
                role: e.role,
                effective: e.effective_security_version,
            },
        }
    }
}

/// Build the 8192-byte file from a signed 740-byte record: the same record in
/// copy A (offset 0) and copy B (offset 4096), the rest zero. The loader never
/// writes this file; the host tool does (spec §4.1).
pub fn encode_file(record: &[u8; SIZE]) -> [u8; FILE_SIZE] {
    let mut file = [0u8; FILE_SIZE];
    file[..SIZE].copy_from_slice(record);
    file[COPY_SIZE..COPY_SIZE + SIZE].copy_from_slice(record);
    file
}

/// Sign a list in place: `payload_digest` first, then the RSA signature over
/// it with the private exponent (host tool only — same split as the manifest).
pub fn seal(list: &mut RevocationList, priv_d: &[u8; 256], pubkey: &PublicKey) {
    list.signer_key_id = pubkey.key_id();
    list.payload_digest = list.compute_payload_digest();
    list.signature = rsa::sign_pkcs1v15_sha256(priv_d, &pubkey.n, &list.signing_digest());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RevocationList {
        let mut l = RevocationList::blank();
        l.rev_seq = 7;
        l.issued_counter = 3;
        l.signer_role = ROLE_K1;
        l.signer_key_id = [0x11; 16];
        l.entry_count = 2;
        l.entries[0] = Entry {
            role: ROLE_K3,
            action: ACTION_REVOKE,
            key_id: [0x22; 16],
            effective_security_version: 12,
            replacement_key_id: [0x33; 16],
        };
        l.entries[1] = Entry {
            role: ROLE_K5,
            action: ACTION_REVOKE,
            key_id: [0x44; 16],
            effective_security_version: 3,
            replacement_key_id: [0u8; 16],
        };
        l.payload_digest = l.compute_payload_digest();
        l
    }

    #[test]
    fn size_is_the_sum_of_the_fields() {
        assert_eq!(0x40 + 8 * 0x30, PAYLOAD_LEN);
        assert_eq!(PAYLOAD_LEN + 32 + 2 + 2 + 256, SIZE);
        assert_eq!(sample().encode().len(), SIZE);
    }

    #[test]
    fn round_trip() {
        let l = sample();
        assert_eq!(RevocationList::decode(&l.encode()), Ok(l));
    }

    #[test]
    fn every_payload_byte_is_covered_by_the_digest() {
        let l = sample();
        let good = l.encode();
        let mut uncaught = 0;
        for i in 0..PAYLOAD_LEN {
            let mut bad = good;
            bad[i] ^= 0x01;
            match RevocationList::decode(&bad) {
                Err(_) => {}
                Ok(m) => {
                    if m.compute_payload_digest() == m.payload_digest {
                        uncaught += 1;
                    }
                }
            }
        }
        assert_eq!(uncaught, 0, "a flipped payload bit was not caught");
    }

    #[test]
    fn magic_and_truncation() {
        let mut bad = sample().encode();
        bad[0] = b'X';
        assert_eq!(RevocationList::decode(&bad), Err(KeyrevError::BadMagic));
        let bytes = sample().encode();
        assert_eq!(
            RevocationList::decode(&bytes[..SIZE - 1]),
            Err(KeyrevError::TooShort(SIZE - 1))
        );
    }

    #[test]
    fn entry_count_over_eight_is_invalid() {
        let mut bad = sample().encode();
        bad[0x20] = 9;
        assert_eq!(RevocationList::decode(&bad), Err(KeyrevError::BadEntryCount(9)));
    }

    #[test]
    fn entries_past_entry_count_must_be_zero() {
        let mut l = sample();
        l.entry_count = 1;
        let mut bad = l.encode();
        // Entry 1 is still populated in the bytes, one past the count.
        bad[ENTRIES_OFFSET + ENTRY_SIZE] = ROLE_K5;
        assert_eq!(
            RevocationList::decode(&bad),
            Err(KeyrevError::TrailingNonZero(1))
        );
        l.entries[1] = Entry::zero();
        assert!(RevocationList::decode(&l.encode()).is_ok());
    }

    #[test]
    fn role_one_and_two_invalidate_the_file() {
        for role in [1u8, 2] {
            let mut l = sample();
            l.entry_count = 1;
            l.entries[0].role = role;
            l.entries[1] = Entry::zero();
            assert_eq!(
                RevocationList::decode(&l.encode()),
                Err(KeyrevError::BadRole(role)),
                "role {} must be refused",
                role
            );
        }
    }

    #[test]
    fn self_revocation_invalidates_the_file() {
        let mut l = sample();
        l.entry_count = 1;
        l.entries[0].key_id = l.signer_key_id;
        l.entries[1] = Entry::zero();
        assert_eq!(
            RevocationList::decode(&l.encode()),
            Err(KeyrevError::SelfRevocation)
        );
    }

    #[test]
    fn duplicate_key_invalidates_the_file() {
        let mut l = sample();
        l.entries[1].key_id = l.entries[0].key_id;
        assert_eq!(
            RevocationList::decode(&l.encode()),
            Err(KeyrevError::DuplicateKey(l.entries[0].key_id))
        );
    }

    #[test]
    fn replacement_equal_to_key_is_invalid() {
        let mut l = sample();
        l.entries[1].replacement_key_id = l.entries[1].key_id;
        assert_eq!(
            RevocationList::decode(&l.encode()),
            Err(KeyrevError::ReplacementEqualsKey(l.entries[1].key_id))
        );
    }

    #[test]
    fn non_zero_padding_is_invalid() {
        let l = sample();
        for off in [0x22, 0x34, ENTRIES_OFFSET + 2] {
            let mut bad = l.encode();
            bad[off] = 1;
            assert!(
                matches!(RevocationList::decode(&bad), Err(KeyrevError::NonZeroPad(_))),
                "padding byte at 0x{:x} was accepted",
                off
            );
        }
    }

    #[test]
    fn signer_role_must_be_k1_or_k3() {
        for role in [0u8, 2, ROLE_K5] {
            let mut l = sample();
            l.signer_role = role;
            assert_eq!(
                RevocationList::decode(&l.encode()),
                Err(KeyrevError::BadSignerRole(role))
            );
        }
    }

    #[test]
    fn the_permission_table_is_spec_3() {
        assert!(permitted(ROLE_K1, ROLE_K3));
        assert!(permitted(ROLE_K1, ROLE_K5));
        assert!(!permitted(ROLE_K1, ROLE_K1));
        assert!(!permitted(ROLE_K1, 2));
        assert!(!permitted(ROLE_K3, ROLE_K3));
        assert!(permitted(ROLE_K3, ROLE_K5));
        assert!(!permitted(ROLE_K3, ROLE_K1));
        assert!(!permitted(ROLE_K5, ROLE_K3));
        assert!(!permitted(ROLE_K5, ROLE_K5));
    }

    #[test]
    fn unknown_signer_is_invalid() {
        let l = sample();
        let mut ring = Keyring::empty();
        ring = ring.add(ROLE_K3, PublicKey { n: [0x99; 256], e: 65537 });
        assert_eq!(
            verify(&l.encode(), &ring),
            Err(KeyrevError::UnknownSigner(l.signer_key_id))
        );
    }

    #[test]
    fn signer_role_must_match_the_ring_role() {
        // A key in the ring as K3, file claims K1.
        let mut l = sample();
        let k1 = PublicKey { n: [0x77; 256], e: 65537 };
        l.signer_key_id = k1.key_id();
        l.signer_role = ROLE_K1;
        l.payload_digest = l.compute_payload_digest();
        let ring = Keyring::empty().add(ROLE_K3, k1);
        assert_eq!(
            verify(&l.encode(), &ring),
            Err(KeyrevError::SignerRoleMismatch {
                declared: ROLE_K1,
                actual: ROLE_K3
            })
        );
    }

    #[test]
    fn a_k3_signer_may_not_revoke_k3() {
        let mut l = sample();
        l.entry_count = 1;
        l.signer_role = ROLE_K3;
        l.entries[0].role = ROLE_K3;
        l.entries[1] = Entry::zero();
        l.payload_digest = l.compute_payload_digest();
        let k3 = PublicKey { n: [0x55; 256], e: 65537 };
        l.signer_key_id = k3.key_id();
        l.payload_digest = l.compute_payload_digest();
        let ring = Keyring::empty().add(ROLE_K3, k3);
        assert_eq!(
            verify(&l.encode(), &ring),
            Err(KeyrevError::NotPermitted {
                signer_role: ROLE_K3,
                target_role: ROLE_K3,
                key_id: l.entries[0].key_id
            })
        );
    }

    #[test]
    fn a_good_signer_with_a_bad_signature_is_invalid() {
        // Digest correct, signature is not: rule 8 fails, rule 7 passes.
        let mut l = sample();
        let k1 = PublicKey { n: [0x77; 256], e: 65537 };
        l.signer_role = ROLE_K1;
        l.signer_key_id = k1.key_id();
        l.payload_digest = l.compute_payload_digest();
        l.signature = [0u8; 256];
        let ring = Keyring::empty().add(ROLE_K1, k1);
        assert_eq!(
            verify(&l.encode(), &ring),
            Err(KeyrevError::SignatureInvalid)
        );
    }

    #[test]
    fn a_bad_payload_digest_is_caught_before_the_signature() {
        let l = sample();
        let k1 = PublicKey { n: [0x77; 256], e: 65537 };
        let mut bad = l;
        bad.signer_role = ROLE_K1;
        bad.signer_key_id = k1.key_id();
        bad.payload_digest = [0u8; 32];
        let ring = Keyring::empty().add(ROLE_K1, k1);
        assert_eq!(
            verify(&bad.encode(), &ring),
            Err(KeyrevError::PayloadDigestMismatch)
        );
    }

    #[test]
    fn absent_set_revokes_nothing() {
        let s = RevocationSet::absent();
        assert_eq!(s.lookup(&[0x22; 16], 100), Status::Absent);
        assert_eq!(s.len(), 0);
        assert!(!s.present);
    }

    #[test]
    fn pending_until_the_floor_reaches_effective() {
        let l = sample();
        let s = RevocationSet::from_list(&l);
        // entry 0: K3, effective 12; entry 1: K5, effective 3.
        assert_eq!(
            s.lookup(&[0x22; 16], 11),
            Status::Pending { role: ROLE_K3, effective: 12 }
        );
        assert_eq!(
            s.lookup(&[0x22; 16], 12),
            Status::Active { role: ROLE_K3, effective: 12 }
        );
        assert_eq!(
            s.lookup(&[0x22; 16], 13),
            Status::Active { role: ROLE_K3, effective: 12 }
        );
        assert_eq!(
            s.lookup(&[0x44; 16], 2),
            Status::Pending { role: ROLE_K5, effective: 3 }
        );
        assert_eq!(
            s.lookup(&[0x44; 16], 3),
            Status::Active { role: ROLE_K5, effective: 3 }
        );
        // A key that is not in the list is absent whatever the floor.
        assert_eq!(s.lookup(&[0x99; 16], 1000), Status::Absent);
    }

    #[test]
    fn file_is_two_copies_at_0_and_4096() {
        let record = sample().encode();
        let file = encode_file(&record);
        assert_eq!(file.len(), FILE_SIZE);
        assert_eq!(&file[..SIZE], &record[..]);
        assert_eq!(&file[COPY_SIZE..COPY_SIZE + SIZE], &record[..]);
        assert!(file[SIZE..COPY_SIZE].iter().all(|b| *b == 0));
        assert!(file[COPY_SIZE + SIZE..].iter().all(|b| *b == 0));
    }

    #[test]
    fn error_codes_split_format_from_invalid() {
        assert_eq!(KeyrevError::BadRole(1).code(), "E_KEYREV_FORMAT");
        assert_eq!(KeyrevError::SelfRevocation.code(), "E_KEYREV_FORMAT");
        assert_eq!(KeyrevError::DuplicateKey([0; 16]).code(), "E_KEYREV_FORMAT");
        assert_eq!(KeyrevError::SignatureInvalid.code(), "E_KEYREV_INVALID");
        assert_eq!(KeyrevError::PayloadDigestMismatch.code(), "E_KEYREV_INVALID");
        assert_eq!(KeyrevError::UnknownSigner([0; 16]).code(), "E_KEYREV_INVALID");
    }

    // ---- known-answer test made with the committed test key ---------------
    //
    // Produced outside this crate by
    //   sign-manifest keyrev sign --key keys/test/manifest-key.pem --signer-role K3 \
    //     --rev-seq 5 --issued-counter 2 \
    //     --revoke K5:<k5 key id>:7 --out ...
    // and verified here with the K3 TEST key (not a root of trust). It proves
    // the decoder and the RSA verifier agree with the host tool on a real file,
    // the same way rsa.rs carries an openssl signature.
    fn unhex(s: &str) -> std::vec::Vec<u8> {
        let clean: std::vec::Vec<u8> = s.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
        (0..clean.len() / 2)
            .map(|i| {
                let hi = (clean[i * 2] as char).to_digit(16).unwrap() as u8;
                let lo = (clean[i * 2 + 1] as char).to_digit(16).unwrap() as u8;
                (hi << 4) | lo
            })
            .collect()
    }

    const TEST_K3_N: &str = "c25a125e43c644f32db38775bc2aa15bc63028c548a3062c9c8215d2a19aea7246846be26327e19b75275774f9ca2230f2fb6bfeee07bff0707373a06ec5d0ee0c94d93e029a8e5930ea1175fc31d60c03635deebb2fae8fc0460811f08f9fe429cafe63c349fc451af86a7f04451327874215a59ff09f2325843496beaa9ee9bfca7b71fe87574e17984b8ae27a1408c0844dfcbf1260d7a26bb9ae8f9002de8554be38951b8f57f376ae9a00e2cdb625e421841707ea32fe0b63405becff005bd32bfae7955773863436c9cfc15154499404fca0c3ab71bd9c4711c92c0ad013d68dc247c148c89dd2ac5cf9898278726ca997bf663c961201d9e9c71ea8cf";

    // KAT_RECORD is filled in by the same command as the KAT in rsa.rs; see
    // the test below for what it must verify.
    const KAT_RECORD: &str = "41524755534b520001000000000000000500000000000000020000000000000001030000a6f3c213903d4febbf9ef2d132a056590000000000000000000000000401000000000000aeddd91c0d170f0f66bcad1455c99eaf07000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000072cb58904f90508a51b026e2055e73ee324cedd1768339fa248654c3ad16936d010000010d4105d684ee882b98ec74bf6092cd72a52ff074e8c746b55b1ff6b3a7984e57f0127ccaab7c8696c051da551396aa09ac183d32bdc998e7dfe7257a824843f573fdaa12d3a3b7ade2b3742a301b04c6c06462f493e9f1f846ad92a068bde931d72db658c2a33173b179a9607fc7ee17122efee3965c31fa08fe4bdfa89266dac70ee9e175b696bdafaa4af4302b80e446d4d308e0807701d5e1add88cc815581cf5518060f77fa527fc5715ad813c5d65843a66c5ef0cfd0a8b14cfb913cad4158176e82027bb1b108bf4adf900aa4901ceea0ce3a6ac8323956a31b198071e539b7f0b7efce7222f2e524365c3b8d0485bbf2513d5f6d8cbd1698616f1e67f";

    #[test]
    fn kat_signed_by_the_test_k3_key_verifies() {
        if KAT_RECORD.is_empty() {
            return;
        }
        let n = unhex(TEST_K3_N);
        let mut modulus = [0u8; 256];
        modulus.copy_from_slice(&n);
        let k3 = PublicKey { n: modulus, e: 65537 };
        let ring = Keyring::empty().add(ROLE_K3, k3);
        let bytes = unhex(KAT_RECORD);
        let m = verify(&bytes, &ring).expect("the committed KAT list must verify");
        assert_eq!(m.rev_seq, 5);
        assert_eq!(m.entry_count, 1);
        assert_eq!(m.signer_role, ROLE_K3);
        assert_eq!(m.entries[0].role, ROLE_K5);
        assert_eq!(m.entries[0].effective_security_version, 7);
    }
}

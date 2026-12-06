//! `ArgusBootConfirm` — the kernel-written boot confirmation record.
//!
//! `spec/boot-confirm-v1.md` is the specification; this module is the single
//! definition of it, compiled into **both** the UEFI loader and the kernel, so
//! the writer and the reader cannot drift in field order, endianness or padding
//! — the same reason [`crate::abmeta`] exists.
//!
//! The record is a UEFI **variable**, not a file: `NON_VOLATILE |
//! BOOT_SERVICE_ACCESS | RUNTIME_ACCESS`, 96 bytes, never deleted before a
//! write, always written with the same attributes and size. Only the kernel
//! writes it, at milestone M1, after it has re-hashed its own image; the loader
//! only reads it and matches it against the `AB.META` state it booted from.
//!
//! What it proves, stated honestly (§8): that code which reached M1 in *this*
//! boot wrote the record. It does not prove the writer is our kernel — NVRAM is
//! writable at runtime by any ring-0 code and the record carries CRC-32, not a
//! MAC — and it does not prove a usable system. A forgery can promote a
//! candidate that crashes on every boot: a denial of service, never a bypass of
//! the signature, the digest or the floor, because the slot still has to verify
//! before it is selected.

use crate::crc32::crc32;

/// The variable's name, `CHAR16`, exactly [`NAME_LEN`] characters with **no**
/// terminator counted in `DataSize` (UEFI takes the size separately).
pub const NAME_LEN: usize = 16;
pub const NAME: [u16; NAME_LEN] = [
    b'A' as u16,
    b'r' as u16,
    b'g' as u16,
    b'u' as u16,
    b's' as u16,
    b'B' as u16,
    b'o' as u16,
    b'o' as u16,
    b't' as u16,
    b'C' as u16,
    b'o' as u16,
    b'n' as u16,
    b'f' as u16,
    b'i' as u16,
    b'r' as u16,
    b'm' as u16,
];

/// The same name, NUL-terminated, which is what `GetVariable`/`SetVariable`
/// must actually be handed: UEFI takes the *payload* size separately, but the
/// `CHAR16 *` name is a C string and the firmware walks it until a zero. A name
/// array without the terminator makes the firmware read past the end, and the
/// two callers can then disagree about what the variable is called — measured:
/// the kernel's write succeeded and the loader's read said `absent`.
pub const NAME_NUL: [u16; NAME_LEN + 1] = [
    b'A' as u16,
    b'r' as u16,
    b'g' as u16,
    b'u' as u16,
    b's' as u16,
    b'B' as u16,
    b'o' as u16,
    b'o' as u16,
    b't' as u16,
    b'C' as u16,
    b'o' as u16,
    b'n' as u16,
    b'f' as u16,
    b'i' as u16,
    b'r' as u16,
    b'm' as u16,
    0,
];

/// `{6f1d2a4c-9b3e-4f7a-8c21-0d5e7b9a4c11}`.
///
/// Declared here rather than in the loader's `efi.rs` because both binaries
/// need the *value*: one definition, two users.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guid {
    pub d1: u32,
    pub d2: u16,
    pub d3: u16,
    pub d4: [u8; 8],
}

pub const GUID: Guid = Guid {
    d1: 0x6f1d_2a4c,
    d2: 0x9b3e,
    d3: 0x4f7a,
    d4: [0x8c, 0x21, 0x0d, 0x5e, 0x7b, 0x9a, 0x4c, 0x11],
};

/// `NV | BS | RT`. Identical on every write, never changed: a variable whose
/// attributes change is `EFI_INVALID_PARAMETER` on some firmware.
pub const ATTRIBUTES: u32 = 0x0000_0007;

/// The record is 96 bytes, always.
pub const RECORD_LEN: usize = 96;
/// The CRC covers `[0x00, 0x58)`.
pub const CRC_COVERED: usize = 0x58;

/// `magic` at 0x00. Distinct from `ARGCONF1` (the retired file marker) and from
/// `ARGCONF2` (the 80-byte sketch this replaces).
pub const MAGIC: [u8; 8] = *b"ARGCONF3";
/// The only `fmt` this reader understands.
pub const FMT: u16 = 1;
/// The milestone this loader requires the kernel to have reached.
///
/// M1 for Phase I: the kernel started, validated the handoff and proved its own
/// image. When Phase II brings the scheduler, `MILESTONE_M2` arrives, this
/// constant moves, and the loader's `REQUIRED_MILESTONE` moves in the same
/// commit.
pub const MILESTONE_M1: u8 = 1;

/// The record, decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Record {
    /// 0 = A, 1 = B. Anything else is corrupt.
    pub slot: u8,
    /// [`MILESTONE_M1`] today.
    pub milestone: u8,
    /// Identity of the *boot*. Bit 63 = "the previous boot did not confirm".
    pub boot_nonce: u64,
    /// Identity of the *commit*: the `seq` written by the commit that armed
    /// `boot_nonce`. Any later commit makes this record stale.
    pub ab_seq: u64,
    /// The machine's incarnation. T14/T15 reset it, so a confirmation from an
    /// earlier life cannot survive a factory reset.
    pub ab_epoch: u64,
    /// From the slot's signed manifest.
    pub security_version: u64,
    /// Binds the record to an *image*, not merely to a version.
    pub slot_generation: u64,
    /// The signed digest, echoed — never recomputed by the kernel.
    pub kernel_digest: [u8; 32],
}

impl Record {
    pub const ZERO: Record = Record {
        slot: 0,
        milestone: 0,
        boot_nonce: 0,
        ab_seq: 0,
        ab_epoch: 0,
        security_version: 0,
        slot_generation: 0,
        kernel_digest: [0u8; 32],
    };
}

fn put_u64(buf: &mut [u8], off: usize, v: u64) {
    buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

fn get_u64(buf: &[u8], off: usize) -> u64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&buf[off..off + 8]);
    u64::from_le_bytes(b)
}

fn get_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn get_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

/// Serialise the 96-byte record (format v3, `spec/boot-confirm-v1.md` §1).
pub fn encode(rec: &Record) -> [u8; RECORD_LEN] {
    let mut buf = [0u8; RECORD_LEN];
    buf[0x00..0x08].copy_from_slice(&MAGIC);
    buf[0x08..0x0A].copy_from_slice(&FMT.to_le_bytes());
    // 0x0A..0x0C pad
    buf[0x0C] = rec.slot;
    buf[0x0D] = rec.milestone;
    // 0x0E..0x10 pad
    put_u64(&mut buf, 0x10, rec.boot_nonce);
    put_u64(&mut buf, 0x18, rec.ab_seq);
    put_u64(&mut buf, 0x20, rec.ab_epoch);
    put_u64(&mut buf, 0x28, rec.security_version);
    put_u64(&mut buf, 0x30, rec.slot_generation);
    buf[0x38..0x58].copy_from_slice(&rec.kernel_digest);
    let crc = crc32(&buf[..CRC_COVERED]);
    buf[0x58..0x5C].copy_from_slice(&crc.to_le_bytes());
    // 0x5C..0x60 pad
    buf
}

/// Why a variable's contents are not a record this reader will act on.
///
/// Every one of these is "treat as absent, with its own serial line": nothing
/// is guessed, the same rule `AB.META` §2.4.6 applies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DecodeError {
    /// `DataSize != 96`.
    Size,
    /// No `ARGCONF3`.
    Magic,
    /// `fmt != 1`.
    Fmt,
    /// A padding byte is not zero.
    Pad,
    /// `slot > 1`.
    Slot,
    /// A milestone this build does not know.
    Milestone,
    /// The CRC does not match the bytes.
    Crc,
}

impl DecodeError {
    /// The short phrase the serial line carries in `detail=`.
    pub const fn detail(self) -> &'static str {
        match self {
            DecodeError::Size => "size",
            DecodeError::Magic => "magic",
            DecodeError::Fmt => "fmt",
            DecodeError::Pad => "padding",
            DecodeError::Slot => "slot",
            DecodeError::Milestone => "milestone",
            DecodeError::Crc => "crc",
        }
    }
}

/// Decode and fully validate a variable's contents (§1, "Citire").
pub fn decode(data: &[u8]) -> Result<Record, DecodeError> {
    if data.len() != RECORD_LEN {
        return Err(DecodeError::Size);
    }
    if data[0..8] != MAGIC {
        return Err(DecodeError::Magic);
    }
    if get_u16(data, 0x08) != FMT {
        return Err(DecodeError::Fmt);
    }
    if data[0x0A] != 0 || data[0x0B] != 0 || data[0x0E] != 0 || data[0x0F] != 0 {
        return Err(DecodeError::Pad);
    }
    if data[0x0C] > 1 {
        return Err(DecodeError::Slot);
    }
    if data[0x0D] == 0 {
        return Err(DecodeError::Milestone);
    }
    if get_u32(data, 0x58) != crc32(&data[..CRC_COVERED]) {
        return Err(DecodeError::Crc);
    }
    if data[0x5C..0x60].iter().any(|b| *b != 0) {
        return Err(DecodeError::Pad);
    }
    let mut kernel_digest = [0u8; 32];
    kernel_digest.copy_from_slice(&data[0x38..0x58]);
    Ok(Record {
        slot: data[0x0C],
        milestone: data[0x0D],
        boot_nonce: get_u64(data, 0x10),
        ab_seq: get_u64(data, 0x18),
        ab_epoch: get_u64(data, 0x20),
        security_version: get_u64(data, 0x28),
        slot_generation: get_u64(data, 0x30),
        kernel_digest,
    })
}

/// What the loader requires the record to say, assembled from `AB.META` and the
/// slot's signed manifest *after* `enforce_manifest`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Expectations {
    /// `AB.META.boot_slot()` — the slot this boot runs, not the slot the record
    /// names.
    pub boot_slot: u8,
    pub ab_epoch: u64,
    pub ab_seq: u64,
    pub boot_nonce: u64,
    pub security_version: u64,
    pub slot_generation: u64,
    pub kernel_digest: [u8; 32],
    pub required_milestone: u8,
}

/// Which of the eight tests failed. The order in [`matches`] is the order in
/// `spec/boot-confirm-v1.md` §4 and it is load-bearing: the cheapest, most
/// diagnostic test fires first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mismatch {
    OtherSlot,
    StaleEpoch,
    StaleSeq,
    StaleNonce,
    VersionMismatch,
    GenerationMismatch,
    DigestMismatch,
    MilestoneMismatch,
}

impl Mismatch {
    /// The `event=` value of the serial line for this failure.
    pub const fn event(self) -> &'static str {
        match self {
            Mismatch::OtherSlot => "other_slot",
            Mismatch::StaleEpoch => "stale_epoch",
            Mismatch::StaleSeq => "stale_seq",
            Mismatch::StaleNonce => "stale_nonce",
            Mismatch::VersionMismatch => "version_mismatch",
            Mismatch::GenerationMismatch => "generation_mismatch",
            Mismatch::DigestMismatch => "digest_mismatch",
            Mismatch::MilestoneMismatch => "milestone_mismatch",
        }
    }
}

/// The eight tests, in order. `Ok(())` means the record confirms *this* boot of
/// *this* image.
///
/// Test 3 is the replay defence: any commit after the one that armed the nonce
/// changed `seq`, so an old record can never match again. The loader never
/// deletes the variable — deleting it would lose the confirmation to a power cut
/// and manufacture a false rollback (§4, "Regula de replay").
pub fn matches(rec: &Record, exp: &Expectations) -> Result<(), Mismatch> {
    if rec.slot != exp.boot_slot {
        return Err(Mismatch::OtherSlot);
    }
    if rec.ab_epoch != exp.ab_epoch {
        return Err(Mismatch::StaleEpoch);
    }
    if rec.ab_seq != exp.ab_seq {
        return Err(Mismatch::StaleSeq);
    }
    if rec.boot_nonce != exp.boot_nonce {
        return Err(Mismatch::StaleNonce);
    }
    if rec.security_version != exp.security_version {
        return Err(Mismatch::VersionMismatch);
    }
    if rec.slot_generation != exp.slot_generation {
        return Err(Mismatch::GenerationMismatch);
    }
    if rec.kernel_digest != exp.kernel_digest {
        return Err(Mismatch::DigestMismatch);
    }
    if rec.milestone != exp.required_milestone {
        return Err(Mismatch::MilestoneMismatch);
    }
    Ok(())
}

/// SplitMix64's finaliser: a fixed bijection, not a hash of a secret.
const fn mix64(x: u64) -> u64 {
    let x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The `boot_nonce` for a handoff (§2).
///
/// * uniqueness comes from `seq_next`, unique by construction;
/// * `rdtsc` is here for one reason: after T15 `epoch` returns to 1, so a nonce
///   purely deterministic in `(epoch, seq)` would repeat across the machine's
///   lives and an old confirmation could match;
/// * bit 63 is **not** entropy, it is the one-bit "the previous boot did not
///   confirm" counter `E_AB_STABLE_FAILING` needs. The `0x7FFF…` mask is
///   mandatory: without it `mix64`'s bit 63 would set the flag in about half of
///   all boots in which nothing failed;
/// * `nonce == 0` is forced to 1, because "a handoff exists" *is* the non-zero
///   test at the start of acceptance.
pub fn boot_nonce(epoch: u64, seq_next: u64, rdtsc: u64, prev_unconfirmed: bool) -> u64 {
    let mixed = mix64((epoch << 32) ^ seq_next ^ rdtsc) & 0x7FFF_FFFF_FFFF_FFFF;
    let nonce = mixed | ((prev_unconfirmed as u64) << 63);
    if nonce == 0 {
        1
    } else {
        nonce
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record {
            slot: 1,
            milestone: MILESTONE_M1,
            boot_nonce: 0x8123_4567_89AB_CDEF,
            ab_seq: 7,
            ab_epoch: 2,
            security_version: 5,
            slot_generation: 3,
            kernel_digest: [0xA5; 32],
        }
    }

    fn expectations(rec: &Record) -> Expectations {
        Expectations {
            boot_slot: rec.slot,
            ab_epoch: rec.ab_epoch,
            ab_seq: rec.ab_seq,
            boot_nonce: rec.boot_nonce,
            security_version: rec.security_version,
            slot_generation: rec.slot_generation,
            kernel_digest: rec.kernel_digest,
            required_milestone: MILESTONE_M1,
        }
    }

    // ---- codec ------------------------------------------------------------

    #[test]
    fn round_trip_is_96_bytes() {
        let rec = record();
        let bytes = encode(&rec);
        assert_eq!(bytes.len(), RECORD_LEN);
        assert_eq!(&bytes[0..8], b"ARGCONF3");
        assert_eq!(decode(&bytes), Ok(rec));
    }

    #[test]
    fn every_corruption_is_refused_not_guessed() {
        let bytes = encode(&record());
        assert_eq!(decode(&bytes[..95]), Err(DecodeError::Size));
        let mut b = bytes;
        b[0] ^= 0xFF;
        assert_eq!(decode(&b), Err(DecodeError::Magic));
        let mut b = bytes;
        b[0x08] = 2;
        assert_eq!(decode(&b), Err(DecodeError::Fmt));
        let mut b = bytes;
        b[0x0A] = 1;
        assert_eq!(decode(&b), Err(DecodeError::Pad));
        let mut b = bytes;
        b[0x5D] = 1;
        assert_eq!(decode(&b), Err(DecodeError::Pad));
        let mut b = bytes;
        b[0x0C] = 2;
        assert_eq!(decode(&b), Err(DecodeError::Slot));
        let mut b = bytes;
        b[0x0D] = 0;
        assert_eq!(decode(&b), Err(DecodeError::Milestone));
        // A flipped data byte with the CRC left alone is a CRC failure, and
        // that is the only thing that catches a torn write.
        let mut b = bytes;
        b[0x20] ^= 0x01;
        assert_eq!(decode(&b), Err(DecodeError::Crc));
    }

    // ---- the eight match tests, one per rule -----------------------------

    #[test]
    fn match_1_other_slot() {
        let rec = record();
        let mut exp = expectations(&rec);
        exp.boot_slot = 0;
        assert_eq!(matches(&rec, &exp), Err(Mismatch::OtherSlot));
    }

    #[test]
    fn match_2_stale_epoch() {
        let rec = record();
        let mut exp = expectations(&rec);
        exp.ab_epoch = rec.ab_epoch + 1;
        assert_eq!(matches(&rec, &exp), Err(Mismatch::StaleEpoch));
    }

    #[test]
    fn match_3_stale_seq_is_the_replay_defence() {
        let rec = record();
        let mut exp = expectations(&rec);
        exp.ab_seq = rec.ab_seq + 1;
        assert_eq!(matches(&rec, &exp), Err(Mismatch::StaleSeq));
    }

    #[test]
    fn match_4_stale_nonce() {
        let rec = record();
        let mut exp = expectations(&rec);
        exp.boot_nonce = rec.boot_nonce & !1;
        assert_eq!(matches(&rec, &exp), Err(Mismatch::StaleNonce));
    }

    #[test]
    fn match_5_version_mismatch() {
        let rec = record();
        let mut exp = expectations(&rec);
        exp.security_version = rec.security_version + 1;
        assert_eq!(matches(&rec, &exp), Err(Mismatch::VersionMismatch));
    }

    #[test]
    fn match_6_generation_mismatch() {
        let rec = record();
        let mut exp = expectations(&rec);
        exp.slot_generation = rec.slot_generation + 1;
        assert_eq!(matches(&rec, &exp), Err(Mismatch::GenerationMismatch));
    }

    #[test]
    fn match_7_digest_mismatch() {
        let rec = record();
        let mut exp = expectations(&rec);
        exp.kernel_digest = [0x5A; 32];
        assert_eq!(matches(&rec, &exp), Err(Mismatch::DigestMismatch));
    }

    #[test]
    fn match_8_milestone_mismatch_and_the_match_itself() {
        let rec = record();
        let exp = expectations(&rec);
        assert_eq!(matches(&rec, &exp), Ok(()));
        let mut higher = exp;
        higher.required_milestone = 2;
        assert_eq!(matches(&rec, &higher), Err(Mismatch::MilestoneMismatch));
    }

    // ---- the nonce --------------------------------------------------------

    #[test]
    fn nonce_is_never_zero_and_bit_63_is_the_counter() {
        for seq in 1..64u64 {
            for epoch in 1..3u64 {
                for tsc in [0u64, 1, 0xFFFF_FFFF_FFFF_FFFF] {
                    let ok = boot_nonce(epoch, seq, tsc, false);
                    let failed = boot_nonce(epoch, seq, tsc, true);
                    assert_ne!(ok, 0);
                    assert_eq!(ok >> 63, 0, "bit 63 must not come from mix64");
                    assert_eq!(failed >> 63, 1);
                    assert_eq!(failed & 0x7FFF_FFFF_FFFF_FFFF, ok);
                }
            }
        }
        // The invariant "a handoff exists" is the non-zero test itself.
        assert_ne!(boot_nonce(0, 0, 0, false), 0);
        assert_ne!(boot_nonce(0, 0, 0, true), 0);
    }

    #[test]
    fn nonce_differs_per_seq_and_per_tsc() {
        let a = boot_nonce(1, 10, 1000, false);
        assert_ne!(a, boot_nonce(1, 11, 1000, false));
        assert_ne!(a, boot_nonce(1, 10, 1001, false));
        assert_ne!(a, boot_nonce(2, 10, 1000, false));
    }
}

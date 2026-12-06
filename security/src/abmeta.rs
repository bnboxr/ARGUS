//! `\ARGUS\AB.META` v1 — the A/B slot metadata record (`boot-ab-v1.md` §2).
//!
//! One file, 8192 bytes, created once and **never resized**: two 4096-byte
//! copies, A at offset 0 and B at offset 4096, each carrying its own CRC-32.
//! A commit writes exactly one copy — the one that is *not* the newest valid
//! one — so a power cut at any byte can only damage the copy nobody was
//! reading from (§4.4). The reader takes the valid copy with the highest
//! `(epoch, seq)`.
//!
//! This module is the format and the decision logic only: encode, decode,
//! validate, the §2.4 read rules and the §5 state machine. It is `no_std`, has
//! no I/O and no firmware types, so the same code runs in the loader and under
//! `cargo test` on the host. The loader's `ab.rs` supplies the reads and writes.

use crate::crc32::crc32;

/// `magic` at 0x000.
pub const MAGIC: [u8; 8] = *b"ARGAB001";
/// The only `fmt_version` this reader understands.
pub const FMT_VERSION: u16 = 1;
/// `hdr_len`, fixed.
pub const HDR_LEN: u16 = 64;
/// `record_len`: the CRC covers `[0x000, 0x0EC)`.
pub const RECORD_LEN: u32 = 240;
/// Bytes per copy.
pub const COPY_LEN: usize = 4096;
/// Distance between the two copies.
pub const COPY_STRIDE: usize = 4096;
/// The file is exactly two copies.
pub const FILE_LEN: usize = COPY_LEN * 2;
/// Offset of the per-copy CRC inside a copy.
pub const CRC_OFFSET: usize = 0x0EC;
/// `candidate_slot`/`last_good_slot` value meaning "none".
pub const NO_SLOT: u8 = 0xFF;
/// The owner's decision of 2026-11-28: three attempts, no more.
pub const MAX_ATTEMPTS: u8 = 3;

/// Values of the record-level `state` field (§5).
pub mod state {
    pub const FACTORY: u8 = 0;
    pub const STABLE: u8 = 1;
    pub const CANDIDATE_READY: u8 = 2;
    pub const CANDIDATE_TRYING: u8 = 3;
    pub const CANDIDATE_CONFIRMED: u8 = 4;
    pub const ROLLBACK: u8 = 5;
    pub const RECOVERY: u8 = 6;

    pub const fn name(s: u8) -> &'static str {
        match s {
            FACTORY => "FACTORY",
            STABLE => "STABLE",
            CANDIDATE_READY => "CANDIDATE_READY",
            CANDIDATE_TRYING => "CANDIDATE_TRYING",
            CANDIDATE_CONFIRMED => "CANDIDATE_CONFIRMED",
            ROLLBACK => "ROLLBACK",
            RECOVERY => "RECOVERY",
            _ => "UNKNOWN",
        }
    }
}

/// Values of a per-slot entry `state` field (§2.2).
pub mod slot_state {
    pub const EMPTY: u8 = 0;
    pub const STABLE: u8 = 1;
    pub const CANDIDATE: u8 = 2;

    pub const fn name(s: u8) -> &'static str {
        match s {
            EMPTY => "EMPTY",
            STABLE => "STABLE",
            CANDIDATE => "CANDIDATE",
            _ => "UNKNOWN",
        }
    }
}

/// `flags` bit 0: a recovery boot was requested.
pub const FLAG_RECOVERY_REQUESTED: u32 = 1 << 0;
/// `flags` bit 1: factory defaults.
pub const FLAG_FACTORY_DEFAULTS: u32 = 1 << 1;
/// Every flag bit this version defines. Any other bit set is a refusal.
pub const FLAGS_KNOWN: u32 = FLAG_RECOVERY_REQUESTED | FLAG_FACTORY_DEFAULTS;

/// One 64-byte slot entry (§2.2), at 0x040 (A) and 0x080 (B).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SlotEntry {
    pub state: u8,
    pub index: u8,
    pub security_version: u64,
    pub slot_generation: u64,
    pub manifest_version: u64,
    pub kernel_digest: [u8; 32],
}

impl SlotEntry {
    pub const ZERO: SlotEntry = SlotEntry {
        state: slot_state::EMPTY,
        index: 0,
        security_version: 0,
        slot_generation: 0,
        manifest_version: 0,
        kernel_digest: [0u8; 32],
    };

    /// An entry for a slot whose signed manifest has been verified.
    pub fn filled(
        index: u8,
        state: u8,
        security_version: u64,
        slot_generation: u64,
        manifest_version: u64,
        kernel_digest: [u8; 32],
    ) -> SlotEntry {
        SlotEntry {
            state,
            index,
            security_version,
            slot_generation,
            manifest_version,
            kernel_digest,
        }
    }
}

/// The 240-byte record that both copies carry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Meta {
    pub seq: u64,
    pub epoch: u64,
    pub boot_nonce: u64,
    pub default_slot: u8,
    pub candidate_slot: u8,
    pub last_good_slot: u8,
    pub state: u8,
    pub attempts_used: u8,
    pub flags: u32,
    pub pending_floor: u64,
    pub slots: [SlotEntry; 2],
}

impl Meta {
    /// The record a first-time bootstrap starts from: nothing installed yet.
    pub const EMPTY: Meta = Meta {
        seq: 0,
        epoch: 1,
        boot_nonce: 0,
        default_slot: 0,
        candidate_slot: NO_SLOT,
        last_good_slot: NO_SLOT,
        state: state::FACTORY,
        attempts_used: 0,
        flags: 0,
        pending_floor: 0,
        slots: [SlotEntry::ZERO, SlotEntry::ZERO],
    };

    /// The slot this boot runs: the candidate while one is being tried,
    /// otherwise the default.
    pub fn boot_slot(&self) -> u8 {
        match self.state {
            state::CANDIDATE_READY | state::CANDIDATE_TRYING | state::CANDIDATE_CONFIRMED => {
                self.candidate_slot
            }
            _ => self.default_slot,
        }
    }

    /// `(epoch, seq)` — the ordering key between the two copies (§2.4.5).
    pub fn order(&self) -> (u64, u64) {
        (self.epoch, self.seq)
    }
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

/// Serialise one 4096-byte copy: header, two slot entries, zeroes, CRC at 0x0EC.
pub fn encode(m: &Meta) -> [u8; COPY_LEN] {
    let mut buf = [0u8; COPY_LEN];
    buf[0x000..0x008].copy_from_slice(&MAGIC);
    buf[0x008..0x00A].copy_from_slice(&FMT_VERSION.to_le_bytes());
    buf[0x00A..0x00C].copy_from_slice(&HDR_LEN.to_le_bytes());
    buf[0x00C..0x010].copy_from_slice(&RECORD_LEN.to_le_bytes());
    put_u64(&mut buf, 0x010, m.seq);
    put_u64(&mut buf, 0x018, m.epoch);
    put_u64(&mut buf, 0x020, m.boot_nonce);
    buf[0x028] = m.default_slot;
    buf[0x029] = m.candidate_slot;
    buf[0x02A] = m.last_good_slot;
    buf[0x02B] = m.state;
    buf[0x02C] = m.attempts_used;
    // 0x02D..0x030 pad
    buf[0x030..0x034].copy_from_slice(&m.flags.to_le_bytes());
    // 0x034..0x038 pad
    put_u64(&mut buf, 0x038, m.pending_floor);

    for (i, e) in m.slots.iter().enumerate() {
        let base = 0x040 + i * 0x40;
        buf[base] = e.state;
        // The index field is the entry's position, always: it is what lets the
        // reader catch an entry that was moved from one half of the record to
        // the other (§2.2). Writing it from the position means the two can
        // never drift apart in a record this code produced.
        buf[base + 1] = i as u8;
        put_u64(&mut buf, base + 0x04, e.security_version);
        put_u64(&mut buf, base + 0x0C, e.slot_generation);
        put_u64(&mut buf, base + 0x14, e.manifest_version);
        buf[base + 0x20..base + 0x40].copy_from_slice(&e.kernel_digest);
    }

    let crc = crc32(&buf[..CRC_OFFSET]);
    buf[CRC_OFFSET..CRC_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
    buf
}

/// Why one copy is not usable. The distinction matters: `Version` is a refusal
/// to guess (§2.4.6), `Crc`/`Layout` are damage (§2.4.3/4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CopyError {
    /// No `magic`: this copy was never written (a fresh, zeroed file).
    Absent,
    /// `magic` is there but `fmt_version` is not 1.
    Version,
    /// A structural field is wrong: `hdr_len`, `record_len`, a slot `index`,
    /// non-zero padding, an unknown flag bit.
    Layout,
    /// The CRC does not match the bytes.
    Crc,
}

impl CopyError {
    /// The short phrase the serial line uses for this copy.
    pub const fn detail(self) -> &'static str {
        match self {
            CopyError::Absent => "absent",
            CopyError::Version => "version unsupported",
            CopyError::Layout => "layout invalid",
            CopyError::Crc => "crc fail",
        }
    }
}

/// Decode and fully validate one copy (§2.4.1).
pub fn decode_copy(buf: &[u8]) -> Result<Meta, CopyError> {
    if buf.len() < COPY_LEN {
        // A short read cannot carry a magic either; treat as absent unless the
        // bytes we do have start with our magic, in which case it is damage.
        if buf.len() >= 8 && buf[..8] == MAGIC {
            return Err(CopyError::Layout);
        }
        return Err(CopyError::Absent);
    }
    if buf[0..8] != MAGIC {
        return Err(CopyError::Absent);
    }
    if get_u16(buf, 0x008) != FMT_VERSION {
        return Err(CopyError::Version);
    }
    if get_u16(buf, 0x00A) != HDR_LEN || get_u32(buf, 0x00C) != RECORD_LEN {
        return Err(CopyError::Layout);
    }
    let crc_stored = get_u32(buf, CRC_OFFSET);
    if crc32(&buf[..CRC_OFFSET]) != crc_stored {
        return Err(CopyError::Crc);
    }

    let mut slots = [SlotEntry::ZERO; 2];
    for (i, e) in slots.iter_mut().enumerate() {
        let base = 0x040 + i * 0x40;
        // The index field must match the position, which is what catches a
        // slot entry moved from one half of the record to the other.
        if buf[base + 1] as usize != i {
            return Err(CopyError::Layout);
        }
        if buf[base + 2] != 0 || buf[base + 3] != 0 {
            return Err(CopyError::Layout);
        }
        if buf[base + 0x1C..base + 0x20].iter().any(|b| *b != 0) {
            return Err(CopyError::Layout);
        }
        let mut digest = [0u8; 32];
        digest.copy_from_slice(&buf[base + 0x20..base + 0x40]);
        *e = SlotEntry {
            state: buf[base],
            index: buf[base + 1],
            security_version: get_u64(buf, base + 0x04),
            slot_generation: get_u64(buf, base + 0x0C),
            manifest_version: get_u64(buf, base + 0x14),
            kernel_digest: digest,
        };
    }

    // Padding and reserved bytes must be zero, and no undefined flag bit may be
    // set: a field we do not understand is a record we must not act on.
    if buf[0x02D..0x030].iter().any(|b| *b != 0) {
        return Err(CopyError::Layout);
    }
    if buf[0x034..0x038].iter().any(|b| *b != 0) {
        return Err(CopyError::Layout);
    }
    if buf[0x0C0..CRC_OFFSET].iter().any(|b| *b != 0) {
        return Err(CopyError::Layout);
    }
    let flags = get_u32(buf, 0x030);
    if flags & !FLAGS_KNOWN != 0 {
        return Err(CopyError::Layout);
    }

    Ok(Meta {
        seq: get_u64(buf, 0x010),
        epoch: get_u64(buf, 0x018),
        boot_nonce: get_u64(buf, 0x020),
        default_slot: buf[0x028],
        candidate_slot: buf[0x029],
        last_good_slot: buf[0x02A],
        state: buf[0x02B],
        attempts_used: buf[0x02C],
        flags,
        pending_floor: get_u64(buf, 0x038),
        slots,
    })
}

/// The cross-field consistency checks of §2.4.7. Any failure means the record
/// is not something a correct commit could have produced, so it is corrupt.
pub fn check_consistency(m: &Meta) -> Result<(), &'static str> {
    let has_candidate = m.candidate_slot != NO_SLOT;
    let state_wants_candidate = matches!(
        m.state,
        state::CANDIDATE_READY | state::CANDIDATE_TRYING | state::CANDIDATE_CONFIRMED
    );

    if m.default_slot > 1 {
        return Err("default_slot out of range");
    }
    if m.last_good_slot != NO_SLOT && m.last_good_slot > 1 {
        return Err("last_good_slot out of range");
    }
    if has_candidate && m.candidate_slot > 1 {
        return Err("candidate_slot out of range");
    }
    if m.attempts_used > MAX_ATTEMPTS {
        return Err("attempts_used above the limit of 3");
    }
    if has_candidate && !state_wants_candidate {
        return Err("candidate_slot set in a state that has no candidate");
    }
    if state_wants_candidate && !has_candidate {
        return Err("candidate state with no candidate_slot");
    }
    if has_candidate && m.candidate_slot == m.default_slot {
        return Err("candidate_slot equals default_slot");
    }
    if m.state > state::RECOVERY {
        return Err("state out of range");
    }
    if has_candidate && m.slots[m.candidate_slot as usize].state != slot_state::CANDIDATE {
        return Err("candidate slot entry is not CANDIDATE");
    }
    if m.slots[m.default_slot as usize].state != slot_state::STABLE {
        return Err("default slot entry is not STABLE");
    }
    if m.last_good_slot != NO_SLOT
        && m.slots[m.last_good_slot as usize].state == slot_state::EMPTY
    {
        return Err("last_good_slot points at an empty slot");
    }
    Ok(())
}

/// Which copy a record was read from, for the serial line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CopyId {
    A,
    B,
}

impl CopyId {
    pub const fn name(self) -> &'static str {
        match self {
            CopyId::A => "A",
            CopyId::B => "B",
        }
    }
    pub const fn other(self) -> CopyId {
        match self {
            CopyId::A => CopyId::B,
            CopyId::B => CopyId::A,
        }
    }
}

/// What the other copy looked like when one copy was valid.
pub type OtherCopy = CopyError;

/// A successful read of both copies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReadResult {
    /// The authoritative record.
    pub meta: Meta,
    /// The copy it came from.
    pub copy: CopyId,
    /// Why the other copy was not used.
    pub other: Option<CopyError>,
    /// The CRC stored in the other copy, for the `copy_torn` line.
    pub other_crc: u32,
}

/// Why a read of both copies produced no record (§2.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadError {
    /// Neither copy carries a magic: the file was never written.
    Absent,
    /// At least one copy carries our magic but neither is valid.
    Corrupt,
    /// Both copies carry a format version this reader does not know.
    Version,
    /// Both copies are valid and carry the same `(epoch, seq)`, which a
    /// correct commit cannot produce.
    Seq,
}

impl ReadError {
    pub const fn code(self) -> &'static str {
        match self {
            ReadError::Absent => "E_AB_ABSENT",
            ReadError::Corrupt => "E_AB_CORRUPT",
            ReadError::Version => "E_AB_VERSION",
            ReadError::Seq => "E_AB_SEQ",
        }
    }
}

/// Apply the read rules of §2.4 to the two 4096-byte copies.
pub fn read_two(copy_a: &[u8], copy_b: &[u8]) -> Result<ReadResult, ReadError> {
    let a = decode_copy(copy_a);
    let b = decode_copy(copy_b);

    let a_ok = a.is_ok();
    let b_ok = b.is_ok();

    if !a_ok && !b_ok {
        // §2.4.6 first: an unknown format version is a refusal to guess, not
        // damage, and it must not be reported as corruption.
        let version_a = a == Err(CopyError::Version);
        let version_b = b == Err(CopyError::Version);
        let absent_a = a == Err(CopyError::Absent);
        let absent_b = b == Err(CopyError::Absent);
        if absent_a && absent_b {
            return Err(ReadError::Absent);
        }
        if (version_a && absent_b) || (version_b && absent_a) || (version_a && version_b) {
            return Err(ReadError::Version);
        }
        return Err(ReadError::Corrupt);
    }

    let (meta, copy, other_err) = if a_ok && b_ok {
        let ma = a.unwrap();
        let mb = b.unwrap();
        if ma.order() == mb.order() {
            // §2.4.5: a correct commit always increments `seq`, so equality is
            // impossible from a correct *commit*. The bootstrap of §4.5 is the
            // one writer that does produce it: it writes the same record to
            // both copies. That state has to be readable on the next boot, so
            // byte-identical copies are accepted (copy A is reported); two
            // different records at the same `(epoch, seq)` are still refused.
            if copy_a == copy_b {
                (ma, CopyId::A, None)
            } else {
                return Err(ReadError::Seq);
            }
        } else if ma.order() > mb.order() {
            (ma, CopyId::A, None)
        } else {
            (mb, CopyId::B, None)
        }
    } else if a_ok {
        (a.unwrap(), CopyId::A, b.err())
    } else {
        (b.unwrap(), CopyId::B, a.err())
    };

    check_consistency(&meta).map_err(|_| ReadError::Corrupt)?;

    let other_crc = match copy {
        CopyId::A => crc_stored(copy_b),
        CopyId::B => crc_stored(copy_a),
    };

    Ok(ReadResult {
        meta,
        copy,
        other: other_err,
        other_crc,
    })
}

fn crc_stored(buf: &[u8]) -> u32 {
    if buf.len() >= CRC_OFFSET + 4 {
        get_u32(buf, CRC_OFFSET)
    } else {
        0
    }
}

/// The `\ARGUS\AB.META` bytes for a bootstrap where both copies are written
/// from the same record (§4.5).
pub fn encode_file(m: &Meta) -> [u8; FILE_LEN] {
    let copy = encode(m);
    let mut out = [0u8; FILE_LEN];
    out[0..COPY_LEN].copy_from_slice(&copy);
    out[COPY_STRIDE..COPY_STRIDE + COPY_LEN].copy_from_slice(&copy);
    out
}

// ---------------------------------------------------------------------------
// The state machine (§5)
// ---------------------------------------------------------------------------

/// What the loader observed, which is what drives a transition.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trigger {
    /// Metadata absent and a slot verified: bootstrap it as STABLE (T1).
    BootstrapOk,
    /// Metadata absent and nothing verified (T2).
    BootstrapFail,
    /// A verified install landed in the inactive slot (T3).
    InstallVerified,
    /// The loader selected the candidate and is about to count an attempt (T4).
    SelectCandidate,
    /// A confirmation matching nonce/slot/security_version/ab_seq (T5).
    ConfirmMatch,
    /// The next boot found no matching confirmation (T7/T8).
    NoConfirm,
    /// The candidate did not verify at boot (T11).
    CandidateInvalid,
    /// A stable boot with nothing pending (T16).
    StableBoot,
    /// The operator reset from recovery (T14/T15).
    RecoveryReset,
    /// Something refused that has no transition of its own (T12/T13).
    Fatal,
    /// The rollback boot reached M and confirmed the stable slot (T9).
    RollbackConfirm,
}

/// The result of applying a trigger to a state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Transition {
    pub from: u8,
    pub to: u8,
    /// The write step this transition commits, if it commits one.
    pub step: Option<Step>,
}

/// The write steps of §4 and §10, in the order they happen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// Bootstrap: copy A, then copy B.
    W0,
    /// Candidate install: slot entry CANDIDATE, state CANDIDATE_READY.
    W1,
    /// Attempt 1 counted.
    W2,
    /// Attempt 2 counted.
    W3,
    /// Attempt 3 counted.
    W4,
    /// Rollback: candidate emptied, state ROLLBACK.
    W5,
    /// Promotion: slot STABLE, pending_floor set, fresh handoff nonce.
    W6,
    /// The floor file, copy 1 then copy 2.
    W7,
    /// `pending_floor` cleared after the floor is durable.
    W8,
    /// A stable boot: `seq+1` and a fresh handoff nonce. The most frequent
    /// write in the system — one 4096-byte commit per boot
    /// (`spec/boot-confirm-v1.md` §5).
    W9,
}

impl Step {
    pub const fn name(self) -> &'static str {
        match self {
            Step::W0 => "W0",
            Step::W1 => "W1",
            Step::W2 => "W2",
            Step::W3 => "W3",
            Step::W4 => "W4",
            Step::W5 => "W5",
            Step::W6 => "W6",
            Step::W7 => "W7",
            Step::W8 => "W8",
            Step::W9 => "W9",
        }
    }
}

/// Apply §5's table to `(state, trigger)`.
///
/// The illegal transitions listed in §5 are refused with `E_AB_STATE` rather
/// than repaired, which is the whole point of naming them.
pub fn transition(from: u8, trigger: Trigger) -> Result<Transition, &'static str> {
    let mk = |to: u8, step: Option<Step>| {
        Ok(Transition {
            from,
            to,
            step,
        })
    };
    match (from, trigger) {
        // T1
        (state::FACTORY, Trigger::BootstrapOk) => mk(state::STABLE, Some(Step::W0)),
        // T2
        (state::FACTORY, Trigger::BootstrapFail) => mk(state::RECOVERY, None),
        // T3
        (state::STABLE, Trigger::InstallVerified) => {
            mk(state::CANDIDATE_READY, Some(Step::W1))
        }
        // T4
        (state::CANDIDATE_READY, Trigger::SelectCandidate) => {
            mk(state::CANDIDATE_TRYING, Some(Step::W2))
        }
        // T5: decided in RAM, committed by T6
        (state::CANDIDATE_TRYING, Trigger::ConfirmMatch) => {
            mk(state::CANDIDATE_CONFIRMED, None)
        }
        // T6
        (state::CANDIDATE_CONFIRMED, Trigger::ConfirmMatch) => {
            mk(state::STABLE, Some(Step::W6))
        }
        // T7: the caller picks W3 or W4 from `attempts_used`
        (state::CANDIDATE_TRYING, Trigger::NoConfirm) => {
            mk(state::CANDIDATE_TRYING, Some(Step::W3))
        }
        // T8
        (state::CANDIDATE_TRYING, Trigger::Fatal) => mk(state::ROLLBACK, Some(Step::W5)),
        // T11
        (state::CANDIDATE_READY, Trigger::CandidateInvalid) => {
            mk(state::STABLE, Some(Step::W5))
        }
        // T9
        (state::ROLLBACK, Trigger::RollbackConfirm) => mk(state::STABLE, None),
        // T16
        (state::STABLE, Trigger::StableBoot) => mk(state::STABLE, None),
        // T12/T13
        (_, Trigger::Fatal) => mk(state::RECOVERY, None),
        // T14/T15
        (state::RECOVERY, Trigger::RecoveryReset) => mk(state::STABLE, Some(Step::W8)),
        _ => Err("E_AB_STATE"),
    }
}

/// The exhaustion transition is T8, reached when the third attempt has been
/// counted and no confirmation arrived. It is a separate function because it
/// shares the `Fatal` trigger with T12/T13 but means something specific.
pub fn transition_exhausted(from: u8) -> Result<Transition, &'static str> {
    if from != state::CANDIDATE_TRYING {
        return Err("E_AB_STATE");
    }
    Ok(Transition {
        from,
        to: state::ROLLBACK,
        step: Some(Step::W5),
    })
}

/// Which attempt number this commit counts, given the record as read.
pub fn next_attempt(m: &Meta) -> Result<u8, &'static str> {
    if m.state != state::CANDIDATE_READY && m.state != state::CANDIDATE_TRYING {
        return Err("E_AB_STATE");
    }
    if m.attempts_used >= MAX_ATTEMPTS {
        return Err("E_AB_ATTEMPTS_EXHAUSTED");
    }
    Ok(m.attempts_used + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stable_record() -> Meta {
        let mut m = Meta::EMPTY;
        m.seq = 1;
        m.epoch = 1;
        m.state = state::STABLE;
        m.default_slot = 0;
        m.last_good_slot = 0;
        m.slots[0] = SlotEntry::filled(0, slot_state::STABLE, 2, 7, 3, [0x11; 32]);
        m.slots[1] = SlotEntry::filled(1, slot_state::EMPTY, 0, 0, 0, [0u8; 32]);
        m
    }

    #[test]
    fn round_trip() {
        let m = stable_record();
        let buf = encode(&m);
        assert_eq!(buf.len(), COPY_LEN);
        assert_eq!(decode_copy(&buf), Ok(m));
    }

    #[test]
    fn crc_covers_the_seq() {
        let m = stable_record();
        let mut buf = encode(&m);
        buf[0x010] ^= 0x01;
        assert_eq!(decode_copy(&buf), Err(CopyError::Crc));
    }

    #[test]
    fn zeroes_are_absent_not_corrupt() {
        assert_eq!(decode_copy(&[0u8; COPY_LEN]), Err(CopyError::Absent));
        assert_eq!(read_two(&[0u8; COPY_LEN], &[0u8; COPY_LEN]), Err(ReadError::Absent));
    }

    #[test]
    fn format_version_2_is_a_version_refusal() {
        let m = stable_record();
        let mut buf = encode(&m);
        buf[0x008..0x00A].copy_from_slice(&2u16.to_le_bytes());
        let crc = crc32(&buf[..CRC_OFFSET]);
        buf[CRC_OFFSET..CRC_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(decode_copy(&buf), Err(CopyError::Version));
        assert_eq!(read_two(&buf, &[0u8; COPY_LEN]), Err(ReadError::Version));
    }

    #[test]
    fn one_torn_copy_reads_from_the_other() {
        let m = stable_record();
        let mut a = encode(&m);
        let b = encode(&m);
        a[0x050] ^= 0xff;
        let r = read_two(&a, &b).expect("copy B is valid");
        assert_eq!(r.copy, CopyId::B);
        assert_eq!(r.other, Some(CopyError::Crc));
        assert_eq!(r.meta, m);
    }

    #[test]
    fn newest_sequence_wins_either_side() {
        let mut older = stable_record();
        older.seq = 5;
        let mut newer = stable_record();
        newer.seq = 6;
        let r = read_two(&encode(&older), &encode(&newer)).unwrap();
        assert_eq!(r.copy, CopyId::B);
        assert_eq!(r.meta.seq, 6);
        let r = read_two(&encode(&newer), &encode(&older)).unwrap();
        assert_eq!(r.copy, CopyId::A);
        assert_eq!(r.meta.seq, 6);
    }

    #[test]
    fn identical_copies_are_the_bootstrap_state() {
        // §4.5 leaves exactly this on the medium: the same record in both
        // copies. It must be readable on the next boot.
        let m = stable_record();
        let r = read_two(&encode(&m), &encode(&m)).expect("bootstrap state is readable");
        assert_eq!(r.copy, CopyId::A);
        assert_eq!(r.meta, m);
        assert_eq!(r.other, None);
    }

    #[test]
    fn equal_seq_with_different_records_is_impossible() {
        let m = stable_record();
        let mut other = m;
        other.boot_nonce = 9;
        assert_eq!(
            read_two(&encode(&m), &encode(&other)),
            Err(ReadError::Seq)
        );
    }

    #[test]
    fn candidate_equal_to_default_is_corrupt() {
        let mut m = stable_record();
        m.state = state::CANDIDATE_READY;
        m.candidate_slot = 0; // same as default_slot
        m.slots[0] = SlotEntry::filled(0, slot_state::CANDIDATE, 2, 7, 3, [0x11; 32]);
        assert_eq!(check_consistency(&m), Err("candidate_slot equals default_slot"));
        assert_eq!(
            read_two(&encode(&m), &[0u8; COPY_LEN]),
            Err(ReadError::Corrupt)
        );
    }

    #[test]
    fn attempts_above_three_is_corrupt() {
        let mut m = stable_record();
        m.attempts_used = 4;
        assert_eq!(read_two(&encode(&m), &[0u8; COPY_LEN]), Err(ReadError::Corrupt));
    }

    #[test]
    fn both_copies_damaged_is_corrupt_not_absent() {
        let m = stable_record();
        let mut a = encode(&m);
        let mut b = encode(&m);
        a[0x050] ^= 1;
        b[0x050] ^= 1;
        assert_eq!(read_two(&a, &b), Err(ReadError::Corrupt));
    }

    #[test]
    fn a_moved_slot_entry_is_a_layout_error() {
        let m = stable_record();
        let mut buf = encode(&m);
        buf[0x041] = 1; // slot A entry claims to be index 1
        let crc = crc32(&buf[..CRC_OFFSET]);
        buf[CRC_OFFSET..CRC_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(decode_copy(&buf), Err(CopyError::Layout));
    }

    #[test]
    fn unknown_flag_bit_is_refused() {
        let mut m = stable_record();
        m.flags = 1 << 7;
        assert_eq!(decode_copy(&encode(&m)), Err(CopyError::Layout));
    }

    #[test]
    fn file_is_two_identical_copies() {
        let m = stable_record();
        let f = encode_file(&m);
        assert_eq!(f.len(), FILE_LEN);
        assert_eq!(&f[..COPY_LEN], &f[COPY_STRIDE..COPY_STRIDE + COPY_LEN]);
    }

    #[test]
    fn state_machine_matches_the_table() {
        use state::*;
        let cases = [
            (FACTORY, Trigger::BootstrapOk, STABLE, Some(Step::W0)),
            (FACTORY, Trigger::BootstrapFail, RECOVERY, None),
            (STABLE, Trigger::InstallVerified, CANDIDATE_READY, Some(Step::W1)),
            (CANDIDATE_READY, Trigger::SelectCandidate, CANDIDATE_TRYING, Some(Step::W2)),
            (CANDIDATE_TRYING, Trigger::ConfirmMatch, CANDIDATE_CONFIRMED, None),
            (CANDIDATE_CONFIRMED, Trigger::ConfirmMatch, STABLE, Some(Step::W6)),
            (CANDIDATE_TRYING, Trigger::NoConfirm, CANDIDATE_TRYING, Some(Step::W3)),
            (CANDIDATE_READY, Trigger::CandidateInvalid, STABLE, Some(Step::W5)),
            (ROLLBACK, Trigger::RollbackConfirm, STABLE, None),
            (STABLE, Trigger::StableBoot, STABLE, None),
            (RECOVERY, Trigger::RecoveryReset, STABLE, Some(Step::W8)),
        ];
        for (from, trig, to, step) in cases {
            let t = transition(from, trig).unwrap_or_else(|e| panic!("{from} {trig:?} {e}"));
            assert_eq!((t.to, t.step), (to, step), "{from} {trig:?}");
        }
        let t = transition_exhausted(CANDIDATE_TRYING).unwrap();
        assert_eq!((t.to, t.step), (ROLLBACK, Some(Step::W5)));
    }

    #[test]
    fn illegal_transitions_are_refused() {
        use state::*;
        // §5's explicit list.
        assert_eq!(transition(STABLE, Trigger::ConfirmMatch), Err("E_AB_STATE"));
        assert_eq!(
            transition(CANDIDATE_CONFIRMED, Trigger::SelectCandidate),
            Err("E_AB_STATE")
        );
        assert_eq!(
            transition(ROLLBACK, Trigger::SelectCandidate),
            Err("E_AB_STATE")
        );
        assert_eq!(transition_exhausted(STABLE), Err("E_AB_STATE"));
    }

    #[test]
    fn attempts_never_exceed_three() {
        let mut m = stable_record();
        m.state = state::CANDIDATE_TRYING;
        m.candidate_slot = 1;
        m.slots[1] = SlotEntry::filled(1, slot_state::CANDIDATE, 3, 1, 1, [0x22; 32]);
        m.attempts_used = 2;
        assert_eq!(next_attempt(&m), Ok(3));
        m.attempts_used = 3;
        assert_eq!(next_attempt(&m), Err("E_AB_ATTEMPTS_EXHAUSTED"));
    }
}

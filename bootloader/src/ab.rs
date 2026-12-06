//! The A/B slot metadata file: reads, the six-step commit, bootstrap, and the
//! power-cut step marker.
//!
//! The format and the decisions live in `argus_security::abmeta`; this module
//! is the part that needs firmware: reading `\ARGUS\AB.META`, writing one copy
//! at a time through `EFI_FILE_PROTOCOL`, flushing, reading back, and putting
//! the step number on port `0xF4` immediately before every write.
//!
//! Why port `0xF4`: `boot-ab-v1.md` §10 asks for a *real* power cut at the
//! boundary of each write, not a simulated one. The loader announces the step
//! it is about to perform on an unused I/O port; the test harness watches that
//! port (QEMU's `isa-debugcon` at `iobase=0xf4`) and kills the VM with QMP
//! `quit` — no flush, no ACPI shutdown. That is what a power cut looks like to
//! the disk. On a machine with nothing listening on `0xF4` the write is a no-op,
//! so the same binary is what the tests run.

use core::fmt::Write;
use core::ptr::null_mut;

use argus_security::abmeta::{
    self, check_consistency, encode, state, CopyError, CopyId, Meta, ReadError, ReadResult, Step,
    COPY_LEN, COPY_STRIDE, FILE_LEN,
};
use argus_shared::serial::Serial;

use crate::efi::*;
use crate::security;

/// `\ARGUS\AB.META` on the ESP.
pub const AB_PATH: &str = "\\ARGUS\\AB.META";

/// The I/O port the step number is announced on, before every write.
pub const PORT_STEP: u16 = 0xF4;

/// Step markers. The value is what the harness matches on, so these numbers are
/// an interface: changing one means changing `tests/powercut-tests.sh`.
pub const STEP_W0_A: u8 = 0x01;
pub const STEP_W0_B: u8 = 0x02;
pub const STEP_W1: u8 = 0x11;
pub const STEP_W2: u8 = 0x12;
pub const STEP_W3: u8 = 0x13;
pub const STEP_W4: u8 = 0x14;
pub const STEP_W5: u8 = 0x15;
pub const STEP_W6: u8 = 0x16;
pub const STEP_W7A: u8 = 0x17;
pub const STEP_W7B: u8 = 0x18;
pub const STEP_W8: u8 = 0x19;
/// W9: the stable boot's `seq+1` and fresh handoff nonce
/// (`spec/boot-confirm-v1.md` §5).
pub const STEP_W9: u8 = 0x1A;
/// "written and flushed, read-back not yet done" — `0x80 | step`.
pub const STEP_UNVERIFIED: u8 = 0x80;

/// Announce a step on `PORT_STEP`.
///
/// One `out` to an unused port. Nothing in the ARGUS loader reads it back; it
/// exists so a harness outside the VM can cut the power at an exact boundary.
#[inline]
pub fn mark(step: u8) {
    // SAFETY: writing a byte to an unassigned I/O port has no effect on the
    // machine. `nomem`/`nostack` because nothing in memory changes.
    unsafe {
        core::arch::asm!(
            "out dx, al",
            in("dx") PORT_STEP,
            in("al") step,
            options(nomem, nostack, preserves_flags)
        );
    }
    // The byte leaves the VM inside the `out`; the harness still has to see it
    // on a socket, connect to QMP and ask QEMU to stop. Without this pause the
    // guest runs on — under TCG it finishes the very write the marker announces
    // before the host can react — and the "cut at the write boundary" becomes a
    // cut *after* the write. The wait is bounded (~20 ms of the host's TSC) and
    // costs nothing when nothing is listening: it is the handshake that makes
    // §10's real power cut land where it says it does.
    // SAFETY: `rdtsc` is available on every x86-64 this loader targets.
    let start = unsafe { core::arch::x86_64::_rdtsc() };
    while unsafe { core::arch::x86_64::_rdtsc() }.wrapping_sub(start) < 60_000_000 {
        core::hint::spin_loop();
    }
}

/// The step marker for a `Step`, and its name for the serial log.
pub fn marker_for(step: Step) -> u8 {
    match step {
        Step::W0 => STEP_W0_A,
        Step::W1 => STEP_W1,
        Step::W2 => STEP_W2,
        Step::W3 => STEP_W3,
        Step::W4 => STEP_W4,
        Step::W5 => STEP_W5,
        Step::W6 => STEP_W6,
        Step::W7 => STEP_W7A,
        Step::W8 => STEP_W8,
        Step::W9 => STEP_W9,
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// What `\ARGUS\AB.META` said.
pub enum MetaRead {
    /// No file, or a file that carries no magic in either copy (§2.4.2).
    Absent,
    /// One authoritative record.
    Present(ReadResult),
    /// Neither copy is usable. The code is already on the wire.
    Refused(ReadError),
}

/// Read both copies and apply the rules of §2.4, reporting each outcome.
pub fn read(bs: &BootServices, sfs: *mut SimpleFileSystem, ser: &mut Serial) -> MetaRead {
    let (buf, len) = match security::read_file(bs, sfs, AB_PATH, FILE_LEN * 2) {
        Ok(v) => v,
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=meta event=absent path={} detail=\"cannot read the metadata file\" reason={} code=E_AB_ABSENT",
                AB_PATH, reason
            );
            return MetaRead::Absent;
        }
    };

    if len < COPY_LEN {
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=meta event=absent path={} bytes={} detail=\"file shorter than one copy\" code=E_AB_ABSENT",
            AB_PATH, len
        );
        return MetaRead::Absent;
    }

    // SAFETY: `read_file` returned a pool buffer of exactly `len` initialised
    // bytes, valid until ExitBootServices.
    let bytes = unsafe { core::slice::from_raw_parts(buf, len) };
    let copy_a = &bytes[0..COPY_LEN];
    // A file with only one copy's worth of bytes is a file whose second copy
    // was never written: read it as a zeroed copy B, which is "absent" rather
    // than damage.
    let zero = [0u8; COPY_LEN];
    let copy_b: &[u8] = if bytes.len() >= COPY_STRIDE + COPY_LEN {
        &bytes[COPY_STRIDE..COPY_STRIDE + COPY_LEN]
    } else {
        &zero
    };

    match abmeta::read_two(copy_a, copy_b) {
        Ok(r) => {
            // `boot-ab-v1.md` §10 W0: a boot that finds one good copy and one
            // never-written copy says so on the `loaded` line itself, in the
            // field order of the spec (`seq`, `copy`, then the rest).
            let other_absent = r.other == Some(CopyError::Absent);
            let _ = write!(
                ser,
                "[ARGUS-AB] stage=meta event=loaded seq={} copy={}",
                r.meta.seq,
                r.copy.name()
            );
            if other_absent {
                let _ = write!(ser, " detail=\"copy {} absent\"", r.copy.other().name());
            }
            let _ = writeln!(
                ser,
                " epoch={} state={} attempts={} default={} candidate={} last_good={} pending_floor={} path={}",
                r.meta.epoch,
                state::name(r.meta.state),
                r.meta.attempts_used,
                security::slot_name(r.meta.default_slot),
                if r.meta.candidate_slot == abmeta::NO_SLOT {
                    "-".into()
                } else {
                    slot_name_buf(r.meta.candidate_slot)
                },
                if r.meta.last_good_slot == abmeta::NO_SLOT {
                    "-".into()
                } else {
                    slot_name_buf(r.meta.last_good_slot)
                },
                r.meta.pending_floor,
                AB_PATH
            );
            // The other copy, reported only when it is not usable. A clean
            // commit leaves both valid, and then there is nothing to say. A
            // copy that was never written is already on the `loaded` line.
            match r.other {
                None => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=meta event=both_copies_valid copy={} detail=\"both copies valid, newest (epoch,seq) wins\"",
                        r.copy.name()
                    );
                }
                Some(CopyError::Absent) => {}
                Some(_reason) => {
                    // §10 W1/W3. `attempts_used` is carried only when it is
                    // non-zero: the spec's W1 line has no such field and its W3
                    // line does.
                    let _ = write!(
                        ser,
                        "[ARGUS-AB] stage=meta event=copy_torn copy={} crc_stored=0x{:08x} detail=\"using copy {} seq={}",
                        r.copy.other().name(),
                        r.other_crc,
                        r.copy.name(),
                        r.meta.seq
                    );
                    if r.meta.attempts_used != 0 {
                        let _ = write!(ser, " attempts_used={}", r.meta.attempts_used);
                    }
                    let _ = writeln!(ser, "\"");
                }
            }
            MetaRead::Present(r)
        }
        Err(e) => {
            let mut dbuf = Detail::new();
            let detail: &str = match e {
                ReadError::Absent => "neither copy carries the magic",
                ReadError::Corrupt => {
                    let _ = write!(dbuf, "copy A {}, copy B {}", copy_failure(copy_a), copy_failure(copy_b));
                    dbuf.as_str()
                }
                ReadError::Version => "both copies carry an unsupported fmt_version",
                ReadError::Seq => "both copies valid with the same (epoch, seq)",
            };
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=meta event={} detail=\"{}\" code={} path={}",
                match e {
                    ReadError::Absent => "absent",
                    ReadError::Corrupt => "corrupt",
                    ReadError::Version => "version",
                    ReadError::Seq => "seq_equal",
                },
                detail,
                e.code(),
                AB_PATH
            );
            MetaRead::Refused(e)
        }
    }
}

fn copy_failure(buf: &[u8]) -> &'static str {
    match abmeta::decode_copy(buf) {
        Ok(_) => "valid",
        Err(CopyError::Absent) => "absent",
        Err(CopyError::Version) => "version unsupported",
        Err(CopyError::Layout) => "layout invalid",
        Err(CopyError::Crc) => "crc fail",
    }
}

/// A short formatted string for a serial line. `Serial` needs `core::fmt`, and
/// the detail is always short.
pub struct Detail {
    buf: [u8; 96],
    len: usize,
}

impl Detail {
    pub fn new() -> Detail {
        Detail {
            buf: [0u8; 96],
            len: 0,
        }
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl core::fmt::Write for Detail {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

fn slot_name_buf(slot: u8) -> &'static str {
    security::slot_name(slot)
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

fn open_rw(
    sfs: *mut SimpleFileSystem,
    path: &str,
) -> Result<*mut File, &'static str> {
    if sfs.is_null() {
        return Err("no_volume");
    }
    let mut root: *mut File = null_mut();
    // SAFETY: `sfs` is a live protocol pointer; `open_volume` writes the root.
    let s = unsafe { ((*sfs).open_volume)(sfs, &mut root as *mut *mut File) };
    if is_error(s) || root.is_null() {
        return Err("open_volume_failed");
    }

    let mut wide = [0u16; 128];
    let mut n = 0usize;
    for unit in path.encode_utf16() {
        if n + 1 >= wide.len() {
            return Err("path_too_long");
        }
        wide[n] = unit;
        n += 1;
    }
    wide[n] = 0;

    let mut file: *mut File = null_mut();
    // SAFETY: `root` is live, `wide` is a NUL-terminated UCS-2 path, and
    // READ|WRITE|CREATE is the documented read-write-create open. CREATE on an
    // existing file opens it without truncating, which is what makes the file
    // reusable: it is created once at 8192 bytes and never resized.
    let s = unsafe {
        ((*root).open)(
            root,
            &mut file as *mut *mut File,
            wide.as_ptr(),
            EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE | EFI_FILE_MODE_CREATE,
            EFI_FILE_ATTRIBUTE_ARCHIVE,
        )
    };
    if is_error(s) || file.is_null() {
        return Err("open_for_write_failed");
    }
    Ok(file)
}

fn close(file: *mut File) {
    // SAFETY: `file` is a handle we opened and have finished with.
    unsafe { ((*file).close)(file) };
}

/// One `Write` of exactly 4096 bytes at the copy's fixed offset, then `Flush`.
///
/// The single-write rule of §4.2 step 3 is the reason this takes a whole copy:
/// there is no code path here that writes a record field by field.
fn write_copy_at(
    file: *mut File,
    offset: usize,
    bytes: &[u8; COPY_LEN],
) -> Result<(), &'static str> {
    // SAFETY: `file` is live; `set_position` takes a plain u64 offset.
    let s = unsafe { ((*file).set_position)(file, offset as u64) };
    if is_error(s) {
        return Err("set_position_failed");
    }
    let mut to_write = COPY_LEN;
    // SAFETY: `bytes` is 4096 readable bytes and `to_write` says how many the
    // firmware may consume.
    let s = unsafe {
        ((*file).write)(
            file,
            &mut to_write as *mut usize,
            bytes.as_ptr() as *mut u8,
        )
    };
    if is_error(s) || to_write != COPY_LEN {
        return Err("write_failed");
    }
    // SAFETY: `file` is live and ours.
    let s = unsafe { ((*file).flush)(file) };
    if is_error(s) {
        return Err("flush_failed");
    }
    Ok(())
}

/// Read one copy back from the file and check magic + record_len + CRC + seq.
fn read_back(file: *mut File, offset: usize, want_seq: u64) -> Result<(), &'static str> {
    // SAFETY: `file` is live; repositioning is a plain offset.
    let s = unsafe { ((*file).set_position)(file, offset as u64) };
    if is_error(s) {
        return Err("set_position_failed");
    }
    let mut buf = [0u8; COPY_LEN];
    let mut to_read = COPY_LEN;
    // SAFETY: `buf` is 4096 writable bytes and `to_read` bounds the read.
    let s = unsafe { ((*file).read)(file, &mut to_read as *mut usize, buf.as_mut_ptr()) };
    if is_error(s) || to_read != COPY_LEN {
        return Err("read_back_short");
    }
    match abmeta::decode_copy(&buf) {
        Ok(m) if m.seq == want_seq => Ok(()),
        Ok(_) => Err("read_back_seq_mismatch"),
        Err(_) => Err("read_back_invalid"),
    }
}

fn copy_offset(copy: CopyId) -> usize {
    match copy {
        CopyId::A => 0,
        CopyId::B => COPY_STRIDE,
    }
}

/// The six-step commit of §4.2.
///
/// `auth` is what the reader called authoritative; the write goes to the
/// *other* copy, which is the only copy this function ever touches.
pub fn commit(
    _bs: &BootServices,
    sfs: *mut SimpleFileSystem,
    auth: &ReadResult,
    next: &Meta,
    step: Step,
    ser: &mut Serial,
) -> Result<ReadResult, &'static str> {
    let target = auth.copy.other();
    let offset = copy_offset(target);

    // Step 1 is the caller's: it read both copies and refused if neither was
    // valid. Step 2 is the record built above. From here it is I/O.
    if let Err(detail) = check_consistency(next) {
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=commit event=refused step={} detail=\"{}\" code=E_AB_CORRUPT",
            step.name(),
            detail
        );
        return Err("E_AB_CORRUPT");
    }

    let bytes = encode(next);
    let _ = writeln!(
        ser,
        "[ARGUS-AB] stage=commit event=begin step={} seq={} target={} offset=0x{:x} bytes={}",
        step.name(),
        next.seq,
        target.name(),
        offset,
        COPY_LEN
    );

    let file = match open_rw(sfs, AB_PATH) {
        Ok(f) => f,
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=commit event=failed step={} reason={} code=E_AB_WRITE",
                step.name(),
                reason
            );
            return Err("E_AB_WRITE");
        }
    };

    let mut attempt = 0u8;
    let mut last = "not_attempted";
    loop {
        attempt += 1;
        // The marker goes out immediately before the write, so a harness that
        // cuts the power on it stops the machine *at* the write boundary.
        mark(marker_for(step));
        let wrote = write_copy_at(file, offset, &bytes);
        if let Err(reason) = wrote {
            last = reason;
        } else {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=commit event=flushed step={} seq={} target={} attempt={}",
                step.name(),
                next.seq,
                target.name(),
                attempt
            );
            // The "written but not yet read back" boundary. A power cut here is
            // the one case where the machine cannot know whether the record
            // reached the medium: both outcomes are correct, and the next boot
            // reports the state it actually finds (§10 W1).
            mark(STEP_UNVERIFIED | marker_for(step));
            match read_back(file, offset, next.seq) {
                Ok(()) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=commit event=verified step={} seq={} target={} attempt={}",
                        step.name(),
                        next.seq,
                        target.name(),
                        attempt
                    );
                    close(file);
                    return Ok(ReadResult {
                        meta: *next,
                        copy: target,
                        other: None,
                        other_crc: 0,
                    });
                }
                Err(reason) => {
                    last = reason;
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=commit event=unverified step={} seq={} target={} attempt={} reason={} detail=\"commit not confirmed by read-back\"",
                        step.name(),
                        next.seq,
                        target.name(),
                        attempt,
                        reason
                    );
                }
            }
        }
        if attempt >= 2 {
            break;
        }
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=commit event=retry step={} seq={} target={} attempt={}",
            step.name(),
            next.seq,
            target.name(),
            attempt + 1
        );
    }

    close(file);
    let _ = writeln!(
        ser,
        "[ARGUS-AB] stage=commit event=failed step={} seq={} target={} reason={} code=E_AB_WRITE detail=\"the authoritative copy is untouched, the state before the commit stands\"",
        step.name(),
        next.seq,
        target.name(),
        last
    );
    Err("E_AB_WRITE")
}

/// The bootstrap exception of §4.5: there is no authoritative copy yet, so
/// copy A is written completely, flushed and read back, and only then copy B.
/// A power cut between the two leaves A valid and the next boot proceeds.
pub fn bootstrap(
    _bs: &BootServices,
    sfs: *mut SimpleFileSystem,
    rec: &Meta,
    ser: &mut Serial,
) -> Result<(), &'static str> {
    if let Err(detail) = check_consistency(rec) {
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=bootstrap event=refused detail=\"{}\" code=E_AB_CORRUPT",
            detail
        );
        return Err("E_AB_CORRUPT");
    }
    let bytes = encode(rec);
    let file = open_rw(sfs, AB_PATH).map_err(|reason| {
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=bootstrap event=failed reason={} code=E_AB_WRITE",
            reason
        );
        "E_AB_WRITE"
    })?;

    let _ = writeln!(
        ser,
        "[ARGUS-AB] stage=bootstrap event=begin seq={} state={} slot={} bytes={}",
        rec.seq,
        state::name(rec.state),
        security::slot_name(rec.default_slot),
        FILE_LEN
    );

    for (copy, step) in [(CopyId::A, STEP_W0_A), (CopyId::B, STEP_W0_B)] {
        mark(step);
        let offset = copy_offset(copy);
        if let Err(reason) = write_copy_at(file, offset, &bytes) {
            close(file);
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=bootstrap event=failed copy={} reason={} code=E_AB_WRITE",
                copy.name(),
                reason
            );
            return Err("E_AB_WRITE");
        }
        mark(STEP_UNVERIFIED | step);
        if let Err(reason) = read_back(file, offset, rec.seq) {
            close(file);
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=bootstrap event=unverified copy={} reason={} code=E_AB_WRITE",
                copy.name(),
                reason
            );
            return Err("E_AB_WRITE");
        }
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=bootstrap event=copy_written copy={} seq={} offset=0x{:x} verified=1",
            copy.name(),
            rec.seq,
            offset
        );
    }
    close(file);
    let _ = writeln!(
        ser,
        "[ARGUS-AB] stage=bootstrap event=ok seq={} copies=2 state={} default={}",
        rec.seq,
        state::name(rec.state),
        security::slot_name(rec.default_slot)
    );
    Ok(())
}

/// The record a bootstrap writes: the verified slot becomes STABLE and the
/// default, `seq` starts at 1 and `epoch` at 1 (T1, W0).
pub fn bootstrap_record(
    slot: u8,
    security_version: u64,
    slot_generation: u64,
    manifest_version: u64,
    kernel_digest: [u8; 32],
) -> Meta {
    let mut m = Meta::EMPTY;
    m.seq = 1;
    m.epoch = 1;
    m.state = state::STABLE;
    m.default_slot = slot;
    m.last_good_slot = slot;
    m.slots[slot as usize] = abmeta::SlotEntry::filled(
        slot,
        abmeta::slot_state::STABLE,
        security_version,
        slot_generation,
        manifest_version,
        kernel_digest,
    );
    m
}

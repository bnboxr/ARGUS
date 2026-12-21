//! Boot security for Phase I, slice 2a: the signed manifest and the anti-replay
//! floor.
//!
//! Everything in here runs **before** a single byte of the kernel is executed,
//! and the first thing it does is refuse to continue if it cannot prove what it
//! is about to run. The order is deliberate and is the whole design:
//!
//! 1. read `\ARGUS\ARGUS.MF` and parse it (`argus_security::manifest`)
//! 2. check `key_id`, then the RSA-2048 PKCS#1 v1.5 signature over
//!    `payload_digest` with the public key compiled into this image
//! 3. check `min_loader_version` against our own, then `slot` against the slot
//!    actually booting
//! 4. read the floor and refuse a manifest whose `security_version` is below
//!    the effective floor — `max(floor_file, AB.META.pending_floor)`
//! 5. only then read the kernel, and check the digest *inside the signed
//!    manifest* against the exact bytes loaded — the manifest is authoritative,
//!    never a detached signature
//! 6. check the boot config the same way
//! 7. read the kernel-written `ArgusBootConfirm` variable and match it against
//!    the metadata (`spec/boot-confirm-v1.md` §4). The loader never writes and
//!    never deletes it, and it no longer raises the floor on its own word.
//!
//! Each refusal has its own named code and its own serial line, because "boot
//! failed" is not a diagnosis. `tests/manifest-tests.sh` asserts on the codes.
//!
//! What this does *not* do, and the README says so: no enrolment, no A/B slots,
//! no TPM. The floor lives in a file anyone with the disk can rewrite.

use core::fmt::{self, Write};
use core::ptr::null_mut;

use argus_security::abmeta;
use argus_security::confirm;
use argus_security::floor::{self, CopyState, FloorRecord, FILE_SIZE};
use argus_security::keyrev::{self, RevocationSet, Status};
use argus_security::keys::{self, Keyring};
use argus_security::manifest::{Manifest, SLOT_A};
use argus_security::rsa::{self, PublicKey};
use argus_security::sha256;
use argus_shared::fbcon::Line;
use argus_shared::screen;
use argus_shared::serial::Serial;

use crate::efi::*;
use crate::test_key;

/// The loader's own version, as a number, for `min_loader_version`.
///
/// Bumped whenever the manifest format or the checks change in a way an older
/// loader would get wrong. A manifest that demands more than this refuses to
/// boot (`E_LOADER_TOO_OLD`) instead of being misread.
pub const LOADER_VERSION_NUM: u32 = 3;

/// Where a slot's signed manifest lives (`boot-ab-v1.md` §1). Slice 3 replaced
/// the single `\ARGUS\ARGUS.MF` of slice 2 with one directory per slot.
pub const MANIFEST_PATH_A: &str = "\\ARGUS\\SLOT\\A\\ARGUS.MF";
pub const MANIFEST_PATH_B: &str = "\\ARGUS\\SLOT\\B\\ARGUS.MF";
/// The kernel ELF of a slot, authenticated by `kernel_digest` in that slot's
/// signed manifest.
pub const KERNEL_PATH_A: &str = "\\ARGUS\\SLOT\\A\\KERNEL.ELF";
pub const KERNEL_PATH_B: &str = "\\ARGUS\\SLOT\\B\\KERNEL.ELF";

/// The manifest path for slot 0 (A) or 1 (B).
pub fn manifest_path(slot: u8) -> &'static str {
    if slot == 1 {
        MANIFEST_PATH_B
    } else {
        MANIFEST_PATH_A
    }
}

/// The kernel path for slot 0 (A) or 1 (B).
pub fn kernel_path(slot: u8) -> &'static str {
    if slot == 1 {
        KERNEL_PATH_B
    } else {
        KERNEL_PATH_A
    }
}

/// The boot config, covered by `config_digest`.
pub const CONFIG_PATH: &str = "\\ARGUS\\BOOT.CFG";
/// The anti-replay floor. **Placeholder for a TPM NV index** — see README.
pub const FLOOR_PATH: &str = "\\ARGUS\\FLOOR";
// `\ARGUS\CONFIRM` is gone from the boot path: the confirmation is the
// `ArgusBootConfirm` variable, written by the kernel and read by the loader
// (`spec/boot-confirm-v1.md` §5). The retired file marker was `ARGCONF1`.

/// The slot a manifest is expected to be for, when no slot was given. Kept so
/// the single-slot call sites read the same as before; slice 3 passes the slot
/// explicitly.
pub const BOOT_SLOT: u8 = SLOT_A;

/// Upper bound on a file we read into pool memory. The manifest is 473 bytes
/// and the config is a few hundred; 64 KiB is generous and bounded.
const MAX_SMALL_FILE: usize = 64 * 1024;

/// The keys the loader trusts, compiled into the image: the Phase I keyring
/// (`spec/boot-key-revocation-v1.md` §2, `security/src/keys.rs`).
///
/// **These are all test keys.** Their private halves are committed to the
/// repository. See `test_key.rs` and `keys/test/README.md`; the owner has not
/// chosen the real trust root yet (`boot-trust-model-v1.md` §5). K2 is not in
/// the ring: nothing verifies a K2 signature in Phase I.
///
/// The ring only *narrows*: a revocation list can refuse one of these keys and
/// can never enrol another. A new key means a newly built loader signed with K1
/// (§7.1).
const KEYRING: Keyring = Keyring::empty()
    .add(
        keys::ROLE_K3,
        PublicKey {
            n: test_key::TEST_MANIFEST_PUBKEY_N,
            e: test_key::TEST_MANIFEST_PUBKEY_E,
        },
    )
    .add(
        keys::ROLE_K1,
        PublicKey {
            n: test_key::TEST_K1_PUBKEY_N,
            e: test_key::TEST_K1_PUBKEY_E,
        },
    )
    .add(
        keys::ROLE_K5,
        PublicKey {
            n: test_key::TEST_K5_PUBKEY_N,
            e: test_key::TEST_K5_PUBKEY_E,
        },
    );

/// The `key_id` of the compiled K5 (recovery) test key, for the recovery check.
const K5_KEY_ID: [u8; 16] = test_key::TEST_K5_KEY_ID;

/// The signed key-revocation list (`spec/boot-key-revocation-v1.md` §4).
/// **Never written by the loader** — only the install tool writes it.
pub const KEYREV_PATH: &str = "\\ARGUS\\KEYREV.MF";

/// A refusal: which stage refused and which named code it used.
#[derive(Clone, Copy)]
pub struct Refusal {
    pub stage: &'static str,
    pub code: &'static str,
}

/// Print a byte slice as lowercase hex without allocating.
pub struct Hex<'a>(pub &'a [u8]);

impl fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for b in self.0 {
            write!(f, "{:02x}", b)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// File helpers
// ---------------------------------------------------------------------------

/// Open `path` on `sfs` and read the whole file into pool memory.
///
/// The caller owns the buffer; the firmware allocated it and it stays valid
/// until `ExitBootServices`.
pub fn read_file(
    bs: &BootServices,
    sfs: *mut SimpleFileSystem,
    path: &str,
    max_len: usize,
) -> Result<(*mut u8, usize), &'static str> {
    if sfs.is_null() {
        return Err("no_volume");
    }

    let mut root: *mut File = null_mut();
    // SAFETY: `sfs` is a protocol pointer the firmware returned and that we have
    // already used; `open_volume` writes the root handle into `root`.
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
    // SAFETY: `root` is live, `wide` is a NUL-terminated UCS-2 path, and mode
    // READ with attributes 0 is the documented read-only open.
    let s = unsafe {
        ((*root).open)(
            root,
            &mut file as *mut *mut File,
            wide.as_ptr(),
            EFI_FILE_MODE_READ,
            0,
        )
    };
    if is_error(s) || file.is_null() {
        return Err("not_found");
    }

    // Two-call idiom: a null buffer returns the required size.
    let mut info_size: usize = 0;
    // SAFETY: documented two-call idiom; a null buffer returns the size.
    let s = unsafe { ((*file).get_info)(file, &FILE_INFO_GUID, &mut info_size, null_mut()) };
    if s != EFI_BUFFER_TOO_SMALL && is_error(s) {
        return Err("get_info_failed");
    }
    if info_size < 16 || info_size > 4096 {
        return Err("get_info_size_implausible");
    }

    let mut info_buf: *mut u8 = null_mut();
    // SAFETY: allocating `info_size` bytes for the firmware to fill.
    let s = unsafe {
        (bs.allocate_pool)(EFI_LOADER_DATA, info_size, &mut info_buf as *mut *mut u8)
    };
    if is_error(s) || info_buf.is_null() {
        return Err("allocate_info_buffer_failed");
    }
    // SAFETY: `info_buf` has `info_size` writable bytes.
    let s = unsafe { ((*file).get_info)(file, &FILE_INFO_GUID, &mut info_size, info_buf) };
    if is_error(s) {
        return Err("get_info_failed");
    }
    // EFI_FILE_INFO: Size at 0, FileSize at 8.
    // SAFETY: at least 16 bytes were filled, checked above.
    let file_size = unsafe { core::ptr::read_unaligned((info_buf as *const u64).add(1)) } as usize;
    // SAFETY: `info_buf` came from `allocate_pool`; we own it.
    unsafe { (bs.free_pool)(info_buf) };

    if file_size == 0 || file_size > max_len {
        return Err("file_size_implausible");
    }

    let mut buf: *mut u8 = null_mut();
    // SAFETY: allocating `file_size` bytes for the file contents.
    let s = unsafe {
        (bs.allocate_pool)(EFI_LOADER_DATA, file_size, &mut buf as *mut *mut u8)
    };
    if is_error(s) || buf.is_null() {
        return Err("allocate_file_buffer_failed");
    }

    let mut to_read = file_size;
    // SAFETY: `buf` has `file_size` writable bytes and `to_read` never exceeds
    // that; the firmware writes at most `to_read` bytes and shrinks it.
    let s = unsafe { ((*file).read)(file, &mut to_read as *mut usize, buf) };
    // SAFETY: `file` is a live protocol pointer we opened above.
    unsafe { ((*file).close)(file) };
    if is_error(s) {
        return Err("read_failed");
    }
    if to_read != file_size {
        return Err("short_read");
    }
    Ok((buf, to_read))
}

/// Write a two-copy record file (`FLOOR`, `CONFIRM`).
///
/// Copy 2 (offset `0x800`) is written first and flushed, so a power cut in the
/// middle leaves copy 1 (offset 0) holding the previous value and the reader
/// still finds a valid record with the highest sequence number. That ordering
/// is the entire reason these files are 4096 bytes instead of 24 — and the
/// flush is what makes it an ordering rather than an intention: without it both
/// writes sit in the firmware's cache together and `close` is the only thing
/// that deposits either of them.
pub fn write_two_copy_file(
    bs: &BootServices,
    sfs: *mut SimpleFileSystem,
    path: &str,
    data: &[u8; FILE_SIZE],
) -> Result<(), &'static str> {
    write_two_copy_marked(bs, sfs, path, data, 0, 0)
}

/// The same writer, with a power-cut step marker before each copy.
///
/// `mark_first` goes out before copy 2 (offset `0x800`) is written and
/// `mark_second` before copy 1 (offset 0). A marker of 0 means "no marker",
/// which is what the CONFIRM file uses: only the FLOOR has a place in the
/// matrix (`boot-ab-v1.md` §10, W7a/W7b).
///
/// Copy 2 is flushed before `mark_second` goes out, so a cut at that marker
/// really does leave copy 2 new and durable and copy 1 still at its previous
/// value.
pub fn write_two_copy_marked(
    _bs: &BootServices,
    sfs: *mut SimpleFileSystem,
    path: &str,
    data: &[u8; FILE_SIZE],
    mark_first: u8,
    mark_second: u8,
) -> Result<(), &'static str> {
    if sfs.is_null() {
        return Err("no_volume");
    }

    let mut root: *mut File = null_mut();
    // SAFETY: as in `read_file`.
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
    // SAFETY: `root` is live, `wide` is a NUL-terminated path, and
    // READ|WRITE|CREATE is the documented read-write-create open.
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

    // Copy 2 (offset 0x800) first, then copy 1 (offset 0): copy 1 is the one
    // that must survive a cut in the middle.
    let half = FILE_SIZE / 2;
    for (offset, mark) in [(half, mark_first), (0usize, mark_second)] {
        if mark != 0 {
            crate::ab::mark(mark);
        }
        // SAFETY: `file` is live; set_position takes a plain u64 offset.
        let s = unsafe { ((*file).set_position)(file, offset as u64) };
        if is_error(s) {
            // SAFETY: `file` is live and ours to close.
            unsafe { ((*file).close)(file) };
            return Err("set_position_failed");
        }
        let mut to_write = half;
        // SAFETY: `data[offset..]` holds at least `half` bytes and `to_write`
        // says exactly how many the firmware may consume.
        let s = unsafe {
            ((*file).write)(file, &mut to_write as *mut usize, data.as_ptr().add(offset) as *mut u8)
        };
        if is_error(s) || to_write != half {
            // SAFETY: as above.
            unsafe { ((*file).close)(file) };
            return Err("write_failed");
        }
        if offset == half {
            // The durability boundary: copy 2 on the medium before the marker
            // for copy 1 goes out. `close` alone flushes at the very end, which
            // would put both copies inside one unflushed window.
            // SAFETY: `file` is live and ours.
            let s = unsafe { ((*file).flush)(file) };
            if is_error(s) {
                // SAFETY: as above.
                unsafe { ((*file).close)(file) };
                return Err("flush_failed");
            }
        }
    }

    // SAFETY: `file` is live and ours to close. Close flushes on FAT.
    let s = unsafe { ((*file).close)(file) };
    if is_error(s) {
        return Err("close_failed");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------

/// Read and fully verify `\ARGUS\ARGUS.MF`.
///
/// On success the manifest is authentic and is for *this* slot, *this* loader
/// and a version this loader is allowed to run. Nothing about the kernel has
/// been checked yet — that needs the kernel bytes.
pub fn enforce_manifest(
    bs: &BootServices,
    sfs: *mut SimpleFileSystem,
    slot: u8,
    ser: &mut Serial,
) -> Result<Manifest, Refusal> {
    let refuse = |code: &'static str| Refusal {
        stage: "manifest",
        code,
    };

    let path = manifest_path(slot);
    let (buf, len) = match read_file(bs, sfs, path, MAX_SMALL_FILE) {
        Ok(v) => v,
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_MANIFEST_ABSENT detail=\"cannot read {}\" reason={}",
                path, reason
            );
            return Err(refuse("E_MANIFEST_ABSENT"));
        }
    };

    // SAFETY: `read_file` returned a pool buffer of exactly `len` initialised
    // bytes that stays valid until ExitBootServices.
    let bytes = unsafe { core::slice::from_raw_parts(buf, len) };

    let manifest = match Manifest::parse(bytes) {
        Ok(m) => m,
        Err(e) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=manifest result=REFUSED code={} detail=\"{}\" bytes={}",
                e.code(),
                e.detail(),
                len
            );
            return Err(refuse(e.code()));
        }
    };

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=manifest event=parsed bytes={} fmt_version={} manifest_version={} slot={} slot_generation={} security_version={} min_loader_version={} issued_counter={}",
        len,
        manifest.fmt_version,
        manifest.manifest_version,
        slot_name(manifest.slot),
        manifest.slot_generation,
        manifest.security_version,
        manifest.min_loader_version,
        manifest.issued_counter
    );
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=manifest event=digests payload_digest={} kernel_digest={} config_digest={} initrd_digest={}",
        Hex(&manifest.payload_digest),
        Hex(&manifest.kernel_digest),
        Hex(&manifest.config_digest),
        Hex(&manifest.initrd_digest)
    );

    {
        let mut detail = Line::new();
        let _ = write!(
            detail,
            "slot {} security_version {} version {}",
            slot_name(manifest.slot),
            manifest.security_version,
            manifest.manifest_version
        );
        screen::stage("manifest parsed", detail.as_str());
    }

    // --- key id, then signature -------------------------------------------
    // The id is checked first so a manifest signed by some other key is
    // reported as such. A manifest that claims *our* key id but carries a
    // signature made with another key falls through to the signature check and
    // is refused as E_SIG_INVALID, which is the interesting case.
    // A manifest is signed by K3 and by nothing else: the keyring is consulted
    // for the manifest's `key_id` **in the K3 role**, so a key compiled for K1
    // or K5 cannot sign a manifest (`spec/boot-key-revocation-v1.md` §2: the
    // role is validated, the identity is the id).
    let k3 = match KEYRING.get(0) {
        Some(e) => e,
        None => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_KEY_UNKNOWN detail=\"the keyring has no K3 key\""
            );
            return Err(refuse("E_KEY_UNKNOWN"));
        }
    };
    let expected_id = k3.key_id();
    // Defence in depth: the id is derived from the modulus, and the committed
    // constant is the same value checked by `tests/crypto-kat.sh`. If the two
    // ever disagree, something replaced the key without replacing the id.
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=manifest event=key expected_id={} constant_id={} constant_matches={}",
        Hex(&expected_id),
        Hex(&test_key::TEST_MANIFEST_KEY_ID),
        (expected_id == test_key::TEST_MANIFEST_KEY_ID) as u8
    );
    let manifest_key = match KEYRING.lookup_role(&manifest.key_id, keys::ROLE_K3) {
        Some(e) => e.key,
        None => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_KEY_UNKNOWN detail=\"key_id is not a K3 key in the embedded keyring\" key_id={} expected={}",
                Hex(&manifest.key_id),
                Hex(&expected_id)
            );
            return Err(refuse("E_KEY_UNKNOWN"));
        }
    };

    match rsa::verify_pkcs1v15_sha256(
        &manifest_key,
        &manifest.signing_digest(),
        &manifest.signature,
    ) {
        Ok(()) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=manifest event=signature result=VALID alg=rsa2048-pkcs1v15-sha256 key_id={} sig_len={}",
                Hex(&manifest.key_id),
                manifest.sig_len
            );
            screen::stage("signature valid", "RSA-2048 PKCS#1 v1.5, SHA-256");
        }
        Err(e) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_SIG_INVALID detail=\"{}\" alg=rsa2048-pkcs1v15-sha256 key_id={}",
                e.reason(),
                Hex(&manifest.key_id)
            );
            return Err(refuse("E_SIG_INVALID"));
        }
    }

    // --- loader version ----------------------------------------------------
    if manifest.min_loader_version > LOADER_VERSION_NUM {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_LOADER_TOO_OLD detail=\"manifest needs loader >= {} but this loader is {}\"",
            manifest.min_loader_version, LOADER_VERSION_NUM
        );
        return Err(refuse("E_LOADER_TOO_OLD"));
    }

    // --- slot --------------------------------------------------------------
    if manifest.slot != slot {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_SLOT_MISMATCH detail=\"manifest is for slot {} but this boot is slot {}\"",
            slot_name(manifest.slot),
            slot_name(slot)
        );
        return Err(refuse("E_SLOT_MISMATCH"));
    }

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=manifest event=verified result=ACCEPT slot={} security_version={} manifest_version={}",
        slot_name(manifest.slot),
        manifest.security_version,
        manifest.manifest_version
    );
    Ok(manifest)
}

pub fn slot_name(slot: u8) -> &'static str {
    match slot {
        SLOT_A => "A",
        1 => "B",
        _ => "?",
    }
}

// ---------------------------------------------------------------------------
// Floor and confirmation
// ---------------------------------------------------------------------------

pub struct BootState {
    pub floor: FloorRecord,
    /// `true` when the floor file was actually present on the volume.
    pub floor_present: bool,
    /// `max(floor_file, AB.META.pending_floor)`, the `effective_floor` of
    /// `spec/boot-key-revocation-v1.md` §5. The revocation list is evaluated
    /// against this value and nothing else.
    pub effective_floor: u64,
}

/// Read the floor and refuse a rollback.
///
/// The *effective* floor is `max(floor_file, pending_floor)`
/// (`spec/boot-confirm-v1.md` §5). `pending_floor` comes from `AB.META`, where
/// it is the journal of a promotion that has already happened — a kernel wrote
/// a confirmation and the loader committed the transition. It is **not** a
/// prediction and it is not a marker the loader writes before the handoff:
/// `\ARGUS\CONFIRM` is out of the boot path entirely, because a floor that rises
/// on the loader's own word rises on nothing.
pub fn enforce_rollback(
    bs: &BootServices,
    sfs: *mut SimpleFileSystem,
    manifest: &Manifest,
    pending_floor: u64,
    ser: &mut Serial,
) -> Result<BootState, Refusal> {
    let refuse = |stage: &'static str, code: &'static str| Refusal { stage, code };

    // --- floor -------------------------------------------------------------
    let floor_record = match read_file(bs, sfs, FLOOR_PATH, MAX_SMALL_FILE) {
        Ok((buf, len)) => {
            // SAFETY: pool buffer of `len` initialised bytes.
            let bytes = unsafe { core::slice::from_raw_parts(buf, len) };
            match floor::parse_floor_file(bytes) {
                CopyState::Valid(r) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-LOADER] stage=floor event=read result=OK floor={} seq={} path={}",
                        r.floor, r.seq, FLOOR_PATH
                    );
                    (r, true)
                }
                CopyState::Corrupt => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-LOADER] stage=floor result=REFUSED code=E_FLOOR_CORRUPT detail=\"neither copy passes its CRC; the floor value is unknown\" path={} bytes={}",
                        FLOOR_PATH, len
                    );
                    return Err(refuse("floor", "E_FLOOR_CORRUPT"));
                }
                CopyState::Absent => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-LOADER] stage=floor event=absent floor=0 detail=\"no floor record yet (first boot)\" path={}",
                        FLOOR_PATH
                    );
                    (FloorRecord { seq: 0, floor: 0 }, false)
                }
            }
        }
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=floor event=absent floor=0 detail=\"floor file not readable\" reason={}",
                reason
            );
            (FloorRecord { seq: 0, floor: 0 }, false)
        }
    };

    // --- the check ---------------------------------------------------------
    let effective = core::cmp::max(floor_record.0.floor, pending_floor);
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=floor event=enforced floor={} pending={} effective={} manifest_security_version={}",
        floor_record.0.floor,
        pending_floor,
        effective,
        manifest.security_version
    );

    {
        let mut detail = Line::new();
        let _ = write!(
            detail,
            "floor {} pending {} security_version {}",
            floor_record.0.floor,
            pending_floor,
            manifest.security_version
        );
        screen::stage("floor value", detail.as_str());
    }

    if manifest.security_version < effective {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_MANIFEST_ROLLBACK detail=\"security_version {} is below the floor {}\" floor={} pending={}",
            manifest.security_version, effective, floor_record.0.floor, pending_floor
        );
        return Err(refuse("manifest", "E_MANIFEST_ROLLBACK"));
    }

    Ok(BootState {
        floor: floor_record.0,
        floor_present: floor_record.1,
        effective_floor: effective,
    })
}

// ---------------------------------------------------------------------------
// Key revocation (`spec/boot-key-revocation-v1.md`)
// ---------------------------------------------------------------------------

/// Read `\ARGUS\KEYREV.MF`, validate its two copies independently and keep the
/// one with the higher `rev_seq` (§4.3).
///
/// **Fail-open, deliberately** (§4.4): a missing, torn or invalid list never
/// stops the boot; it means revocations are lost, and the log says
/// `event=not_applied` in the invalid case so nobody can read "invalid" as
/// "refused". The loader never writes this file.
pub fn read_keyrev(bs: &BootServices, sfs: *mut SimpleFileSystem, ser: &mut Serial) -> RevocationSet {
    let (buf, len) = match read_file(bs, sfs, KEYREV_PATH, MAX_SMALL_FILE) {
        Ok(v) => v,
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=absent entries=0 detail=\"no key revocation list\" reason={}",
                reason
            );
            return RevocationSet::absent();
        }
    };
    // SAFETY: `read_file` returned a pool buffer of exactly `len` initialised
    // bytes that stays valid until ExitBootServices.
    let bytes = unsafe { core::slice::from_raw_parts(buf, len) };

    let copy = |which: usize| -> &[u8] {
        let start = which * keyrev::COPY_SIZE;
        if bytes.len() <= start {
            &[]
        } else {
            let end = (start + keyrev::COPY_SIZE).min(bytes.len());
            &bytes[start..end]
        }
    };

    let a = keyrev::verify(copy(0), &KEYRING);
    let b = keyrev::verify(copy(1), &KEYRING);

    let chosen = match (a, b) {
        (Ok(ma), Ok(mb)) => {
            // Both copies valid: the higher `rev_seq` wins; a tie keeps A.
            let (kept, other) = if ma.rev_seq >= mb.rev_seq {
                ((ma, "A"), mb)
            } else {
                ((mb, "B"), ma)
            };
            if other.rev_seq != kept.0.rev_seq {
                let _ = writeln!(
                    ser,
                    "[ARGUS-LOADER] stage=keyrev event=copy_seq copy=other rev_seq={} kept={} kept_rev_seq={}",
                    other.rev_seq, kept.1, kept.0.rev_seq
                );
            }
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=read copy={} rev_seq={} entries={} issued_counter={} signer={} signer_key_id={}",
                kept.1,
                kept.0.rev_seq,
                kept.0.entry_count,
                kept.0.issued_counter,
                keys::role_name(kept.0.signer_role),
                Hex(&kept.0.signer_key_id)
            );
            kept.0
        }
        (Ok(ma), Err(eb)) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=invalid copy=B code={} detail=\"{}\"",
                eb.code(),
                eb.detail()
            );
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=copy_torn copy=B kept=A rev_seq={} entries={}",
                ma.rev_seq, ma.entry_count
            );
            ma
        }
        (Err(ea), Ok(mb)) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=invalid copy=A code={} detail=\"{}\"",
                ea.code(),
                ea.detail()
            );
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=copy_torn copy=A kept=B rev_seq={} entries={}",
                mb.rev_seq, mb.entry_count
            );
            mb
        }
        (Err(ea), Err(eb)) => {
            // Neither copy valid: fail open, and say so in two separate events.
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=invalid copy=A code={} detail=\"{}\"",
                ea.code(),
                ea.detail()
            );
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=invalid copy=B code={} detail=\"{}\"",
                eb.code(),
                eb.detail()
            );
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=not_applied entries=0 detail=\"no valid copy; the boot continues with no revocations applied\""
            );
            return RevocationSet::absent();
        }
    };

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=keyrev event=applied rev_seq={} entries={} detail=\"the list is read; entries bite at their effective floor\"",
        chosen.rev_seq, chosen.entry_count
    );
    RevocationSet::from_list(&chosen)
}

/// Refuse a slot whose manifest was signed with a key revoked at this floor
/// (§5, §6). Called between `enforce_rollback` and the kernel read.
///
/// `path` is `slot` or `recovery` — the same function on both paths, so the
/// recovery image can never be exempt from the list.
pub fn enforce_keyrev(
    manifest: &Manifest,
    path: &'static str,
    boot_state: &BootState,
    revocations: &RevocationSet,
    ser: &mut Serial,
) -> Result<(), Refusal> {
    let floor = boot_state.effective_floor;
    let slot = slot_name(manifest.slot);
    match revocations.lookup(&manifest.key_id, floor) {
        Status::Absent => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=ok path={} slot={} key_id={} floor={}",
                path,
                slot,
                Hex(&manifest.key_id),
                floor
            );
            Ok(())
        }
        Status::Pending { role, effective } => {
            // Inert until the confirmed floor reaches it (§5). It does not bite.
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=entry path={} slot={} role={} key_id={} effective={} floor={} state=pending",
                path,
                slot,
                keys::role_name(role),
                Hex(&manifest.key_id),
                effective,
                floor
            );
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=ok path={} slot={} key_id={} floor={}",
                path,
                slot,
                Hex(&manifest.key_id),
                floor
            );
            Ok(())
        }
        Status::Active { role, effective } => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev result=REFUSED code=E_KEY_REVOKED path={} slot={} key_id={} role={} effective={} floor={} state=active",
                path,
                slot,
                Hex(&manifest.key_id),
                keys::role_name(role),
                effective,
                floor
            );
            Err(Refusal {
                stage: "keyrev",
                code: "E_KEY_REVOKED",
            })
        }
    }
}

/// The recovery path's own check: is the K5 recovery key revoked at this floor?
///
/// Phase I has no recovery image loader yet (`boot-ab-v1.md` §5 recovery,
/// slice 3b); what exists is the transition into RECOVERY. The list applies to
/// the recovery key there exactly as it does to a slot, so an active K5 entry
/// makes the recovery path unavailable and leaves the K1 authorisation as the
/// only way out (§6, `DECISION-anti-rollback-escape.md`).
pub fn enforce_recovery_key(
    revocations: &RevocationSet,
    effective_floor: u64,
    ser: &mut Serial,
) -> Result<(), Refusal> {
    match revocations.lookup(&K5_KEY_ID, effective_floor) {
        Status::Absent => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=ok path=recovery key_id={} floor={}",
                Hex(&K5_KEY_ID),
                effective_floor
            );
            Ok(())
        }
        Status::Pending { role, effective } => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=entry path=recovery role={} key_id={} effective={} floor={} state=pending",
                keys::role_name(role),
                Hex(&K5_KEY_ID),
                effective,
                effective_floor
            );
            Ok(())
        }
        Status::Active { role, effective } => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev result=REFUSED code=E_KEY_REVOKED path=recovery key_id={} role={} effective={} floor={} state=active detail=\"the recovery key is revoked; recovery is unavailable\"",
                Hex(&K5_KEY_ID),
                keys::role_name(role),
                effective,
                effective_floor
            );
            Err(Refusal {
                stage: "keyrev",
                code: "E_KEY_REVOKED",
            })
        }
    }
}

/// The floor value alone, for the recovery path where there is no manifest to
/// run `enforce_rollback` against. Absent or corrupt means 0: with no valid
/// floor file nothing can be active, which is the fail-open direction the list
/// itself takes.
pub fn floor_for_recovery(bs: &BootServices, sfs: *mut SimpleFileSystem, ser: &mut Serial) -> u64 {
    match read_file(bs, sfs, FLOOR_PATH, MAX_SMALL_FILE) {
        Ok((buf, len)) => {
            // SAFETY: pool buffer of `len` initialised bytes.
            let bytes = unsafe { core::slice::from_raw_parts(buf, len) };
            match floor::parse_floor_file(bytes) {
                CopyState::Valid(r) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-LOADER] stage=keyrev event=floor path=recovery floor={} path_file={}",
                        r.floor, FLOOR_PATH
                    );
                    r.floor
                }
                _ => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-LOADER] stage=keyrev event=floor path=recovery floor=0 detail=\"no valid floor record for the recovery path\""
                    );
                    0
                }
            }
        }
        Err(_) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=keyrev event=floor path=recovery floor=0 detail=\"no floor file for the recovery path\""
            );
            0
        }
    }
}

/// Persist nothing, and say so.
///
/// Before `spec/boot-confirm-v1.md` this function raised the floor from
/// `\ARGUS\CONFIRM`, a marker the loader wrote itself just before the handoff.
/// That is the loader vouching for its own handoff: it cannot know whether the
/// kernel ran. The floor now rises only from `AB.META.pending_floor`, written in
/// the same commit as a transition that a **kernel-written** confirmation
/// caused (§5, and `boot-ab-v1.md` §8 direction 2). So the only thing left here
/// is the line that reports the floor this boot enforced, which `run.sh` and the
/// tests read.
pub fn commit_boot_state(
    state: &BootState,
    floor_now: u64,
    ser: &mut Serial,
) {
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=floor event=stable floor={} pending=0 detail=\"the loader raises nothing; the floor moves only from a kernel confirmation\"",
        floor_now.max(state.floor.floor)
    );
}

// ---------------------------------------------------------------------------
// The kernel-written confirmation channel
// ---------------------------------------------------------------------------

/// `ArgusBootConfirm`, read through `RuntimeServices.GetVariable`.
///
/// The loader never writes it and never deletes it: deleting it would lose a
/// confirmation to a power cut and manufacture a false rollback (§4, "Regula de
/// replay"). Acceptance is made stale by the commit that follows it, because
/// every commit changes `seq`.
///
/// Every outcome has its own line, and "the firmware says there is no variable"
/// is kept distinct from "the firmware would not tell us", so the log cannot
/// claim the kernel failed to write when the read itself failed.
pub fn read_confirm(system_table: *mut SystemTable, ser: &mut Serial) -> Option<confirm::Record> {
    if system_table.is_null() {
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=confirm event=unreadable status=no_system_table"
        );
        return None;
    }
    // SAFETY: the firmware handed us this table in `efi_main` and it stays
    // valid until `ExitBootServices`; we read one declared field.
    let rt = unsafe { (*system_table).runtime_services } as *mut RuntimeServices;
    if rt.is_null() {
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=confirm event=unreadable status=no_runtime_services"
        );
        return None;
    }

    let name = confirm::NAME_NUL;
    let guid = confirm_guid();
    let mut buf = [0u8; confirm::RECORD_LEN];
    let mut size = buf.len();
    let mut attrs = 0u32;
    // SAFETY: `rt` points at the firmware's runtime services table; `name` and
    // `guid` outlive the call; `buf`/`size` describe a 96-byte buffer the
    // firmware writes at most `size` bytes into and updates `size` to the
    // variable's real length, which we check below before reading it.
    let status = unsafe {
        ((*rt).get_variable)(
            name.as_ptr(),
            &guid,
            &mut attrs,
            &mut size,
            buf.as_mut_ptr(),
        )
    };

    if status == EFI_NOT_FOUND {
        let _ = writeln!(ser, "[ARGUS-AB] stage=confirm event=absent");
        return None;
    }
    if is_error(status) {
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=confirm event=unreadable status=0x{:x}",
            status
        );
        return None;
    }

    // `size` is what the firmware says the variable is. A buffer-too-small read
    // leaves it larger than ours; a wrong length is corruption, not a guess.
    match confirm::decode(&buf[..size.min(buf.len())]) {
        Ok(rec) if size == confirm::RECORD_LEN => {
            if rec.boot_nonce == 0 {
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=confirm event=no_boot_pending variable_nonce=0x{:016x} ab_seq={} detail=\"left over from an earlier life; not touched, not accepted\"",
                    rec.boot_nonce, rec.ab_seq
                );
                return None;
            }
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=confirm event=found slot={} milestone={} ab_seq={} ab_epoch={} security_version={} slot_generation={} nonce=0x{:016x} attributes=0x{:x}",
                slot_name(rec.slot),
                rec.milestone,
                rec.ab_seq,
                rec.ab_epoch,
                rec.security_version,
                rec.slot_generation,
                rec.boot_nonce,
                attrs
            );
            Some(rec)
        }
        Ok(_) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=confirm event=corrupt detail=\"size\" code=E_CONFIRM_CORRUPT variable_bytes={}",
                size
            );
            None
        }
        Err(e) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=confirm event=corrupt detail=\"{}\" code=E_CONFIRM_CORRUPT variable_bytes={}",
                e.detail(),
                size
            );
            None
        }
    }
}

/// The eight tests of §4, in order, against the state this boot is running.
///
/// Returns `true` only when every test passed. A failure prints the event the
/// specification names for it, with the two values that disagreed, so a
/// diagnosis does not need a debugger.
pub fn match_confirm(
    rec: Option<confirm::Record>,
    meta: Option<&abmeta::Meta>,
    manifest: &Manifest,
    required_milestone: u8,
    ser: &mut Serial,
) -> bool {
    let (rec, m) = match (rec, meta) {
        (Some(r), Some(m)) => (r, m),
        // No record, or no AB.META to match it against: nothing to accept.
        (None, _) => return false,
        (Some(_), None) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=confirm event=unmatched detail=\"no AB.META to match the record against\""
            );
            return false;
        }
    };

    let exp = confirm::Expectations {
        boot_slot: m.boot_slot(),
        ab_epoch: m.epoch,
        ab_seq: m.seq,
        boot_nonce: m.boot_nonce,
        security_version: manifest.security_version,
        slot_generation: manifest.slot_generation,
        kernel_digest: manifest.kernel_digest,
        required_milestone,
    };

    match confirm::matches(&rec, &exp) {
        Ok(()) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=confirm event=match slot={} ab_seq={} nonce=0x{:016x} security_version={} slot_generation={} milestone={}",
                slot_name(rec.slot),
                rec.ab_seq,
                rec.boot_nonce,
                rec.security_version,
                rec.slot_generation,
                rec.milestone
            );
            true
        }
        Err(e) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=confirm event={} variable={} expected={} slot={} ab_seq={} nonce=0x{:016x}",
                e.event(),
                match e {
                    confirm::Mismatch::OtherSlot => slot_name(rec.slot),
                    confirm::Mismatch::StaleEpoch => "ab_epoch",
                    confirm::Mismatch::StaleSeq => "ab_seq",
                    confirm::Mismatch::StaleNonce => "boot_nonce",
                    confirm::Mismatch::VersionMismatch => "security_version",
                    confirm::Mismatch::GenerationMismatch => "slot_generation",
                    confirm::Mismatch::DigestMismatch => "kernel_digest",
                    confirm::Mismatch::MilestoneMismatch => "milestone",
                },
                match e {
                    confirm::Mismatch::OtherSlot => slot_name(exp.boot_slot),
                    confirm::Mismatch::StaleEpoch => "AB.META.epoch",
                    confirm::Mismatch::StaleSeq => "AB.META.seq",
                    confirm::Mismatch::StaleNonce => "AB.META.boot_nonce",
                    confirm::Mismatch::VersionMismatch => "manifest.security_version",
                    confirm::Mismatch::GenerationMismatch => "manifest.slot_generation",
                    confirm::Mismatch::DigestMismatch => "manifest.kernel_digest",
                    confirm::Mismatch::MilestoneMismatch => "required_milestone",
                },
                slot_name(exp.boot_slot),
                exp.ab_seq,
                exp.boot_nonce
            );
            false
        }
    }
}

/// The variable's vendor GUID, built from the one definition in
/// `argus_security::confirm` so the two binaries cannot disagree.
pub fn confirm_guid() -> Guid {
    Guid::new(
        confirm::GUID.d1,
        confirm::GUID.d2,
        confirm::GUID.d3,
        confirm::GUID.d4,
    )
}

// ---------------------------------------------------------------------------
// Kernel, config and initrd digests
// ---------------------------------------------------------------------------

/// Compare the kernel's own bytes against the digest inside the signed manifest.
///
/// This is the load-bearing check of the whole slice: the manifest is the only
/// authoritative signature (§2), so the kernel is authenticated by being hashed
/// and compared against a field that the signature already covered.
pub fn verify_kernel(manifest: &Manifest, bytes: &[u8], ser: &mut Serial) -> Result<(), Refusal> {
    let refuse = |code: &'static str| Refusal {
        stage: "kernel-digest",
        code,
    };

    if manifest.kernel_len != bytes.len() as u64 {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=kernel-digest result=REFUSED code=E_KERNEL_LEN detail=\"manifest says {} bytes, loaded {}\"",
            manifest.kernel_len,
            bytes.len()
        );
        return Err(refuse("E_KERNEL_LEN"));
    }

    let digest = sha256::digest(bytes);
    if digest != manifest.kernel_digest {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=kernel-digest result=REFUSED code=E_KERNEL_DIGEST detail=\"loaded kernel does not match the signed digest\" computed={} signed={} bytes={}",
            Hex(&digest),
            Hex(&manifest.kernel_digest),
            bytes.len()
        );
        return Err(refuse("E_KERNEL_DIGEST"));
    }

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=kernel-digest result=MATCH sha256={} bytes={} source=signed_manifest",
        Hex(&digest),
        bytes.len()
    );
    {
        // First 16 hex characters are plenty for a human to compare against the
        // serial log; the full digest stays there.
        let mut hex = Line::new();
        let _ = write!(hex, "{}", Hex(&digest));
        let hex = hex.as_str();
        let short = if hex.len() >= 16 { &hex[..16] } else { hex };
        let mut detail = Line::new();
        let _ = write!(detail, "sha256 {}... {} bytes", short, bytes.len());
        screen::stage("kernel digest", detail.as_str());
    }
    Ok(())
}

/// Check the boot config against `config_digest`.
pub fn verify_config(
    bs: &BootServices,
    sfs: *mut SimpleFileSystem,
    manifest: &Manifest,
    ser: &mut Serial,
) -> Result<(), Refusal> {
    let refuse = |code: &'static str| Refusal {
        stage: "config",
        code,
    };

    let (buf, len) = match read_file(bs, sfs, CONFIG_PATH, MAX_SMALL_FILE) {
        Ok(v) => v,
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=config result=REFUSED code=E_CONFIG_DIGEST detail=\"cannot read the boot config\" path={} reason={}",
                CONFIG_PATH, reason
            );
            return Err(refuse("E_CONFIG_DIGEST"));
        }
    };
    // SAFETY: pool buffer of `len` initialised bytes.
    let bytes = unsafe { core::slice::from_raw_parts(buf, len) };

    if manifest.config_len != len as u64 {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=config result=REFUSED code=E_CONFIG_LEN detail=\"manifest says {} bytes, loaded {}\"",
            manifest.config_len, len
        );
        return Err(refuse("E_CONFIG_LEN"));
    }
    let digest = sha256::digest(bytes);
    if digest != manifest.config_digest {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=config result=REFUSED code=E_CONFIG_DIGEST detail=\"loaded config does not match the signed digest\" computed={} signed={}",
            Hex(&digest),
            Hex(&manifest.config_digest)
        );
        return Err(refuse("E_CONFIG_DIGEST"));
    }
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=config result=MATCH path={} sha256={} bytes={}",
        CONFIG_PATH,
        Hex(&digest),
        len
    );
    Ok(())
}

/// Check the initrd against `initrd_digest`. An all-zero digest means the
/// manifest says there is no initrd, and then the volume must not carry one.
pub fn verify_initrd(manifest: &Manifest, ptr: u64, len: u64, ser: &mut Serial) -> Result<(), Refusal> {
    let refuse = Refusal {
        stage: "initrd",
        code: "E_INITRD_DIGEST",
    };
    let none_in_manifest = manifest.initrd_digest == [0u8; 32];

    if none_in_manifest {
        if len == 0 {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=initrd-digest event=absent detail=\"manifest declares no initrd\""
            );
            return Ok(());
        }
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd-digest result=REFUSED code=E_INITRD_DIGEST detail=\"volume has an initrd the signed manifest does not cover\" len={}",
            len
        );
        return Err(refuse);
    }

    if len == 0 || ptr == 0 {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd-digest result=REFUSED code=E_INITRD_DIGEST detail=\"manifest covers an initrd that was not loaded\""
        );
        return Err(refuse);
    }

    // SAFETY: the loader placed the initrd in pages it allocated and read
    // `len` bytes into them; that range stays mapped until the kernel takes
    // over, which has not happened yet.
    let bytes = unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) };
    let digest = sha256::digest(bytes);
    if digest != manifest.initrd_digest {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd-digest result=REFUSED code=E_INITRD_DIGEST detail=\"loaded initrd does not match the signed digest\" computed={} signed={}",
            Hex(&digest),
            Hex(&manifest.initrd_digest)
        );
        return Err(refuse);
    }
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=initrd-digest result=MATCH sha256={} bytes={}",
        Hex(&digest),
        len
    );
    Ok(())
}

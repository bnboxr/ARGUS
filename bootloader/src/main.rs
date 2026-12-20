//! ARGUS UEFI loader — Phase I, milestone 1.
//!
//! What this program does, in order, and prints each step to COM1 as it goes:
//!
//! 1. bring up the serial port and print a version banner
//! 2. ask the firmware for the memory map and print all of it
//! 3. find the ACPI RSDP and the GOP framebuffer while boot services still exist
//! 4. read `\ARGUSKRN.ELF` from the volume this image was loaded from
//! 5. validate it (see `elf.rs`) — reject with a named code, or accept
//! 6. read `\INITRD.BIN`, allocate pages for it, and copy it there
//! 7. copy each `PT_LOAD` segment to its physical address, zero-filling the
//!    tail of each segment
//! 8. fill in `BootInfo`, then seal it (size + checksum)
//! 9. `ExitBootServices`
//! 10. jump to `e_entry` with a `*const BootInfo` in `RDI` (x86-64 SysV ABI)
//!
//! It never returns. On any failure it prints the reason and halts, so a
//! failed boot leaves a complete, readable trace on the wire.
//!
//! Since the owner's laptop has no serial port, every stage is also drawn on
//! screen as it happens (see `argus_shared::screen`): the header
//! `ARGUS v0.1 phase-I`, one line per stage, and a large centred refusal code
//! when the chain says no. Serial logging is unchanged and both outputs are
//! always written. This is diagnostic text, not the Boot Manager — no emblem,
//! no glass, no animation, no menu.
//!
//! Deliberately out of scope for this milestone: A/B slots, Secure Boot,
//! page-table setup (the kernel runs on the identity map UEFI already
//! established), and any interactive or graphical interface.

#![no_std]
#![no_main]

mod ab;
mod efi;
mod elf;
mod fat;
mod fwcfg;
mod security;
mod test_key;

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{addr_of, addr_of_mut, null_mut};

use argus_security::abmeta::{self, Step};
use argus_security::floor;
use argus_security::manifest::Manifest;
use argus_security::sha256;
use argus_shared::bootinfo::{
    self, BootInfo, DebugSerial, FramebufferInfo, LoaderReserved, MemoryRegion,
};
use argus_shared::bootmenu;
use argus_shared::ember;
use argus_shared::fbcon::Line;
use argus_shared::screen;
use argus_shared::serial::{Serial, COM1};

use efi::*;

/// Print one stage line on screen with a formatted detail, without allocating.
///
/// The screen is the secondary output and must never be able to break a boot:
/// every failure here is dropped on the floor, exactly like a failed serial
/// write. If there is no screen, `screen::stage` is a no-op.
macro_rules! on_screen {
    ($label:expr, $($arg:tt)*) => {{
        let mut detail = Line::new();
        let _ = write!(detail, $($arg)*);
        screen::stage($label, detail.as_str());
    }};
}

/// Version of this loader, printed in the banner and easy to grep.
///
/// 0.3.0 is the slice that verifies a signed manifest before it loads anything;
/// `security::LOADER_VERSION_NUM` is the same number in the form the manifest's
/// `min_loader_version` compares against.
const LOADER_VERSION: &str = "0.3.0";

/// Refuse to load a kernel bigger than this. The real kernel is well under a
/// megabyte; this bounds what a hostile filesystem can make us allocate.
const MAX_KERNEL_BYTES: usize = 16 * 1024 * 1024;

/// The milestone the kernel's confirmation record must name
/// (`spec/boot-confirm-v1.md` §3). M1: the kernel started, validated the
/// handoff and proved its own image. When Phase II brings the scheduler this
/// becomes 2 and `argus_security::confirm::MILESTONE_M2` arrives in the same
/// commit — the loader must never accept a milestone it does not require.
const REQUIRED_MILESTONE: u8 = argus_security::confirm::MILESTONE_M1;

/// The initrd image, if `build.sh` put one on the volume.
const INITRD_PATH: &str = "\\INITRD.BIN";

/// `BootInfo` lives in the loader's own image (static storage), so it stays
/// mapped and valid after `ExitBootServices`. Putting it in `AllocatePool`
/// memory would hand the kernel a pointer into pages the firmware just freed.
static mut BOOT_INFO: BootInfo = BootInfo::ZERO;

/// A private stack used only for the last few instructions before the jump,
/// so the loader does not depend on the firmware's stack surviving
/// `ExitBootServices`.
static mut JUMP_STACK: [u8; 8192] = [0; 8192];

/// Scratch buffer for the raw UEFI memory map. 64 KiB is far more than OVMF
/// or any laptop firmware produces (typically 4-16 KiB), and it is allocated
/// before boot services go away.
const MEMMAP_BUFFER_SIZE: usize = 64 * 1024;

/// Hard ceiling on the initrd, so a corrupt file header cannot make us ask the
/// firmware for a gigabyte of pages.
const MAX_INITRD_BYTES: usize = 16 * 1024 * 1024;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let mut ser = Serial::new(COM1);
    let _ = writeln!(ser, "[ARGUS-LOADER] stage=panic event=abort detail={}", info);
    halt()
}

/// Stop the CPU forever. Used for every failure path.
fn halt() -> ! {
    loop {
        // SAFETY: `hlt` is unprivileged-safe in ring 0 and is the only way to
        // idle this core without burning it. There is no interrupt handler
        // installed, so this is a genuine, permanent stop — which is exactly
        // what a failed boot should be: visible, not a reboot loop.
        unsafe { core::arch::asm!("cli; hlt", options(nomem, nostack)) };
    }
}

/// Print a refusal and stop. Every security failure ends here, so a refused
/// boot always leaves both a named code and a final `stage=handoff` line on the
/// wire, and `run.sh` can never mistake it for success.
///
/// The same code is drawn large and centred on screen and left there: the owner
/// has no serial port, and "the machine stopped" without a reason is exactly the
/// blind failure this milestone exists to end.
fn refuse(ser: &mut Serial, r: security::Refusal) -> ! {
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=handoff result=REFUSED reason=security_policy stage={} code={}",
        r.stage, r.code
    );
    screen::refusal(r.code);
    halt()
}

/// The regions the loader occupies, collected as we go and published to the
/// kernel in `BootInfo::loader_reserved`.
///
/// Without this the kernel has no way to tell "memory the firmware freed" from
/// "memory the loader is still living in", and would hand its own BootInfo page
/// to the first allocator that asked.
struct Reservations {
    items: [LoaderReserved; bootinfo::MAX_LOADER_RESERVED],
    count: usize,
    clamped: bool,
}

impl Reservations {
    const fn new() -> Self {
        Reservations {
            items: [LoaderReserved::ZERO; bootinfo::MAX_LOADER_RESERVED],
            count: 0,
            clamped: false,
        }
    }

    fn add(&mut self, start: usize, len: usize, kind: u32, ser: &mut Serial) {
        if len == 0 {
            return;
        }
        if self.count >= bootinfo::MAX_LOADER_RESERVED {
            self.clamped = true;
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=reserve event=clamped kind={} start=0x{:x} len=0x{:x}",
                bootinfo::reservation_kind::name(kind),
                start,
                len
            );
            return;
        }
        self.items[self.count] = LoaderReserved {
            start: start as u64,
            len: len as u64,
            kind,
            _reserved: 0,
        };
        self.count += 1;
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=reserve index={} kind={} start=0x{:x} len=0x{:x} end=0x{:x}",
            self.count - 1,
            bootinfo::reservation_kind::name(kind),
            start,
            len,
            start as u64 + len as u64
        );
    }

    /// Does `[start, start+len)` intersect anything the loader already owns?
    fn overlaps(&self, start: u64, len: u64) -> Option<u32> {
        let end = start.saturating_add(len);
        self.items[..self.count]
            .iter()
            .find(|r| start < r.start + r.len && r.start < end)
            .map(|r| r.kind)
    }
}

/// Entry point. The UEFI target links this as the PE32+ entry (`efi_main`).
#[no_mangle]
pub extern "efiapi" fn efi_main(image_handle: Handle, system_table: *mut SystemTable) -> Status {
    let mut ser = Serial::new(COM1);
    let serial_present = ser.init();
    let mut reserved = Reservations::new();

    // ---- stage: serial -------------------------------------------------
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=serial event=init port=0x{:x} baud=115200 uart_present={}",
        COM1,
        serial_present as u8
    );

    // ---- stage: banner -------------------------------------------------
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=banner event=start name=ARGUS loader=uefi-x86_64 version={} abi_version={}",
        LOADER_VERSION,
        bootinfo::ABI_VERSION
    );

    if system_table.is_null() {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=banner event=fail reason=null_system_table");
        halt();
    }

    // SAFETY: `system_table` is the pointer the firmware passed to `efi_main`;
    // it is non-null (checked above) and points at a valid EFI_SYSTEM_TABLE for
    // the whole lifetime of this application.
    let st = unsafe { &*system_table };
    if st.boot_services.is_null() {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=banner event=fail reason=null_boot_services");
        halt();
    }
    // SAFETY: same reasoning — `boot_services` is a firmware-owned table that
    // is valid until `ExitBootServices`, which we have not called yet.
    let bs = unsafe { &*st.boot_services };

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=banner event=system_table revision=0x{:x} config_entries={} boot_services=0x{:x}",
        st.hdr.revision,
        st.number_of_table_entries,
        st.boot_services as usize
    );

    // ---- firmware hygiene ----------------------------------------------
    // A pending watchdog timer would reboot us mid-handoff. Disable it.
    // SAFETY: `set_watchdog_timer(0,0,0,NULL)` is the documented "disable"
    // call; null is explicitly permitted for the optional description string.
    let wd = unsafe { (bs.set_watchdog_timer)(0, 0, 0, core::ptr::null()) };
    let _ = writeln!(ser, "[ARGUS-LOADER] stage=banner event=watchdog_disabled status=0x{:x}", wd);

    // ---- stage: memory map ---------------------------------------------
    let mut map_buf: *mut u8 = null_mut();
    // SAFETY: AllocatePool writes a fresh pointer into `map_buf`; EfiLoaderData
    // memory stays mapped for the loader's lifetime.
    let alloc = unsafe {
        (bs.allocate_pool)(
            efi::EFI_LOADER_DATA,
            MEMMAP_BUFFER_SIZE,
            &mut map_buf as *mut *mut u8,
        )
    };
    if is_error(alloc) || map_buf.is_null() {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=memmap event=fail reason=allocate_pool status=0x{:x}",
            alloc
        );
        halt();
    }
    reserved.add(
        map_buf as usize,
        MEMMAP_BUFFER_SIZE,
        bootinfo::reservation_kind::MEMMAP_BUFFER,
        &mut ser,
    );

    let mut map_size: usize = MEMMAP_BUFFER_SIZE;
    let mut map_key: usize = 0;
    let mut desc_size: usize = 0;
    let mut desc_version: u32 = 0;
    // SAFETY: `map_buf` points at `MEMMAP_BUFFER_SIZE` writable bytes, and the
    // four out-parameters are valid locals. The firmware writes at most
    // `map_size` bytes into the buffer and reports the real length back.
    let mm_status = unsafe {
        (bs.get_memory_map)(
            &mut map_size,
            map_buf as *mut MemoryDescriptor,
            &mut map_key,
            &mut desc_size,
            &mut desc_version,
        )
    };
    if is_error(mm_status) {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=memmap event=fail reason=get_memory_map status=0x{:x}",
            mm_status
        );
        halt();
    }

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=memmap event=received entries={} bytes={} descriptor_size={} descriptor_version=0x{:x} map_key=0x{:x}",
        map_size / desc_size,
        map_size,
        desc_size,
        desc_version,
        map_key
    );

    // Flatten into BootInfo's fixed-size form and print every entry.
    // SAFETY: `map_buf` holds `map_size` bytes of descriptors written by the
    // firmware above, each `desc_size` bytes apart, and we only read the first
    // 40 bytes of each (EFI_MEMORY_DESCRIPTOR is 40 bytes by specification and
    // `desc_size` is never smaller than that).
    let mut region_count = 0usize;
    let mut clamped = false;
    let mut usable_bytes = 0u64;
    let entry_count = map_size / desc_size;
    for i in 0..entry_count {
        // Stride by the firmware's own `desc_size`, not by
        // `size_of::<MemoryDescriptor>()`: UEFI explicitly allows the
        // descriptor to grow, and OVMF's is larger than the 40-byte minimum.
        // SAFETY: `i < entry_count == map_size / desc_size`, so
        // `map_buf + i*desc_size` is the start of a descriptor the firmware
        // just wrote, and at least `desc_size >= 40` bytes remain there.
        let d = unsafe { &*(map_buf.add(i * desc_size) as *const MemoryDescriptor) };
        let bytes = d.number_of_pages * 4096;
        let end = d.physical_start + bytes;
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=memmap entry={} type={} name={} start=0x{:x} pages={} end=0x{:x} attr=0x{:x}",
            i,
            d.region_type,
            bootinfo::memory_type::name(d.region_type),
            d.physical_start,
            d.number_of_pages,
            end,
            d.attribute
        );
        if bootinfo::memory_type::is_usable_for_kernel(d.region_type) {
            usable_bytes += bytes;
        }

        // SAFETY: `BOOT_INFO` is a static we own; no other reference to it
        // exists at this point, so taking a mutable reference here is sound.
        let bi = unsafe { &mut *addr_of_mut!(BOOT_INFO) };
        if region_count < bootinfo::MAX_MEMORY_REGIONS {
            bi.memory_regions[region_count] = MemoryRegion {
                region_type: d.region_type,
                _reserved: 0,
                phys_start: d.physical_start,
                phys_len: bytes,
                uefi_attribs: d.attribute,
            };
            region_count += 1;
        } else {
            clamped = true;
        }
    }

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=memmap event=summary entries={} copied={} usable_bytes=0x{:x} clamped={}",
        entry_count,
        region_count,
        usable_bytes,
        clamped as u8
    );

    // ---- stage: ACPI -----------------------------------------------------
    // The RSDP must be found now: it is a configuration table, and the whole
    // configuration table array is boot-services memory that disappears at
    // handoff. The kernel cannot re-discover it, which is why `rsdp_phys` is
    // in the ABI rather than left to the kernel to look up.
    let acpi = find_acpi(&st, &mut ser);

    // ---- stage: framebuffer ---------------------------------------------
    let fb = find_framebuffer(bs, image_handle, &mut ser);
    // The screen is attached by now (or it is not, and every call below is a
    // no-op). Paint the header before the first stage line.
    screen::header();

    // ---- stage: boot volume ---------------------------------------------
    // Everything from here on needs one thing: the volume this image was
    // booted from. If there is none, the manifest cannot be read, and a loader
    // that cannot read the manifest cannot authenticate the kernel — so this
    // fails closed rather than falling back to "boot anyway".
    let loaded_image = match get_loaded_image(bs, image_handle) {
        Some(li) => li,
        None => {
            let _ = writeln!(ser, "[ARGUS-LOADER] stage=volume event=absent reason=no_loaded_image_protocol");
            let _ = writeln!(ser, "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_MANIFEST_ABSENT detail=\"no volume to read the manifest from\"");
            let _ = writeln!(ser, "[ARGUS-LOADER] stage=handoff result=REFUSED reason=security_policy stage=manifest code=E_MANIFEST_ABSENT");
            screen::refusal("E_MANIFEST_ABSENT");
            halt();
        }
    };
    // SAFETY: the firmware just returned a valid EFI_LOADED_IMAGE_PROTOCOL for
    // our own image handle.
    let li = unsafe { &*loaded_image };
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=volume event=loaded_image base=0x{:x} size=0x{:x} device_handle=0x{:x}",
        li.image_base as usize, li.image_size, li.device_handle as usize
    );
    reserved.add(
        li.image_base as usize,
        li.image_size as usize,
        bootinfo::reservation_kind::LOADER_IMAGE,
        &mut ser,
    );
    reserved.add(
        addr_of!(BOOT_INFO) as usize,
        core::mem::size_of::<BootInfo>(),
        bootinfo::reservation_kind::BOOTINFO,
        &mut ser,
    );
    reserved.add(
        addr_of!(JUMP_STACK) as usize,
        core::mem::size_of::<[u8; 8192]>(),
        bootinfo::reservation_kind::JUMP_STACK,
        &mut ser,
    );

    let volume = match find_boot_volume(bs, li, &mut ser) {
        Some(v) => v,
        None => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=manifest result=REFUSED code=E_MANIFEST_ABSENT detail=\"no filesystem on the boot volume; the manifest cannot be read\""
            );
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=handoff result=REFUSED reason=security_policy stage=manifest code=E_MANIFEST_ABSENT"
            );
            screen::refusal("E_MANIFEST_ABSENT");
            halt();
        }
    };
    on_screen!("volume found", "ESP mounted, reading \\ARGUS\\AB.META");

    // ---- stage: key revocation list ---------------------------------------
    // Read before the metadata and the slot loop, because the list applies to
    // every path out of here — a slot, and the recovery path. Fail-open by
    // design (`spec/boot-key-revocation-v1.md` §4.4): absent or invalid means
    // no revocations, and `read_keyrev` says which. The loader never writes it.
    let revocations = security::read_keyrev(bs, volume, &mut ser);

    // ---- stage: A/B metadata ---------------------------------------------
    // Which slot this boot runs, and what has to be committed before handoff,
    // both come from here. No kernel byte is read until the metadata has passed
    // the read rules of §2.4: booting on guessed metadata is the failure the
    // format exists to prevent.
    let mut meta: Option<abmeta::ReadResult> = None;
    let mut boot_slot: u8;
    let mut action = AbAction::None;

    match ab::read(bs, volume, &mut ser) {
        ab::MetaRead::Absent => {
            // T1/T2. No metadata at all: bootstrap from the default slot, and
            // from nothing else. W0 is written below, after that slot has been
            // fully verified — a bootstrap commit for a slot that does not boot
            // would be a claim the loader cannot make.
            //
            // The slot is chosen by the format, not by what happens to be on
            // disk: "whichever slot still carries a manifest" is a downgrade
            // path, not a bootstrap. Delete slot A's manifest and the loader
            // would quietly hand over slot B — the exact deletion that §2 of
            // spec/boot-trust-model-v1.md answers with E_MANIFEST_ABSENT. So the
            // selected slot's manifest is verified below like any other, and a
            // missing one refuses there with that code.
            boot_slot = security::BOOT_SLOT;
            action = AbAction::Bootstrap;

            // Two probes, for the diagnosis only — neither one selects a slot.
            // They separate "FACTORY with nothing to bootstrap" (T2,
            // E_AB_ABSENT) from "the selected slot's manifest is gone"
            // (E_MANIFEST_ABSENT): two different refusals for the person looking
            // at the screen.
            let mut present = [false; 2];
            for (i, candidate) in [security::BOOT_SLOT, 1u8 - security::BOOT_SLOT]
                .into_iter()
                .enumerate()
            {
                present[i] = security::read_file(
                    bs,
                    volume,
                    security::manifest_path(candidate),
                    64 * 1024,
                )
                .is_ok();
            }

            if !present[0] && !present[1] {
                // T2: no metadata and no manifest anywhere. There is nothing to
                // bootstrap, and nothing to fall back to.
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=meta event=no_bootable_slot code=E_AB_ABSENT detail=\"no slot carries a manifest; nothing to bootstrap\""
                );
                let _ = writeln!(
                    ser,
                    "[ARGUS-LOADER] stage=handoff result=REFUSED reason=no_bootable_slot code=E_AB_ABSENT"
                );
                screen::refusal("E_AB_ABSENT");
                halt();
            }

            if !present[0] {
                // The selected slot has no manifest and the other one does. That
                // is the downgrade attempt, and the refusal is the answer:
                // verification below stops on E_MANIFEST_ABSENT for this slot
                // instead of booting the slot that still has a manifest.
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=slot event=absent slot={} path={} detail=\"the selected slot carries no manifest; the other slot is not a substitute\"",
                    security::slot_name(security::BOOT_SLOT),
                    security::manifest_path(security::BOOT_SLOT)
                );
            } else {
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=meta event=bootstrap_pending slot={} detail=\"no AB.META; this slot becomes STABLE if it verifies\"",
                    security::slot_name(security::BOOT_SLOT)
                );
            }
        }
        ab::MetaRead::Refused(e) => {
            // T12/T13: RECOVERY. Nothing is rewritten and no kernel is loaded —
            // recovery rebuilds the state from the signed manifests on disk
            // (§4.5), which is the only place a safe answer can come from.
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=state event=transition from=UNKNOWN to=RECOVERY trigger=metadata_refused code={}",
                e.code()
            );
            // The recovery path is subject to the same revocation list as a
            // slot (§6): an active K5 entry makes recovery unavailable here,
            // and the K1 authorisation stays the only way out.
            let recovery_floor = security::floor_for_recovery(bs, volume, &mut ser);
            if let Err(r) = security::enforce_recovery_key(&revocations, recovery_floor, &mut ser) {
                let _ = writeln!(
                    ser,
                    "[ARGUS-LOADER] stage=handoff result=REFUSED reason=recovery_key_revoked code={}",
                    r.code
                );
            }
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=handoff result=REFUSED reason=metadata_refused code={}",
                e.code()
            );
            screen::refusal(e.code());
            halt();
        }
        ab::MetaRead::Present(r) => {
            meta = Some(r);
            let m = r.meta;
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=meta event=state state={} default={} candidate={} attempts_used={} boot_nonce={} pending_floor={}",
                abmeta::state::name(m.state),
                security::slot_name(m.default_slot),
                if m.candidate_slot == abmeta::NO_SLOT {
                    "-"
                } else {
                    security::slot_name(m.candidate_slot)
                },
                m.attempts_used,
                m.boot_nonce,
                m.pending_floor
            );

            match m.state {
                abmeta::state::ROLLBACK => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=rollback event=confirmed detail=\"rollback already durable, the stable slot boots\" slot={}",
                        security::slot_name(m.default_slot)
                    );
                    boot_slot = m.default_slot;
                    action = AbAction::StableBoot(m.state);
                }
                abmeta::state::STABLE | abmeta::state::CANDIDATE_CONFIRMED => {
                    boot_slot = m.default_slot;
                    action = AbAction::StableBoot(m.state);
                }
                abmeta::state::CANDIDATE_READY => {
                    boot_slot = m.candidate_slot;
                    if m.attempts_used == 0 {
                        // The candidate has never been handed over, so the
                        // durable count is still zero: the attempt about to be
                        // counted is the first one.
                        let _ = writeln!(
                            ser,
                            "[ARGUS-AB] stage=attempt event=not_consumed slot={} attempts_used=0 of=3 detail=\"attempt increment not durable, no handoff occurred\"",
                            security::slot_name(m.candidate_slot)
                        );
                    }
                    action = AbAction::ConsumeAttempt;
                }
                abmeta::state::CANDIDATE_TRYING => {
                    if m.attempts_used >= abmeta::MAX_ATTEMPTS {
                        // T8. The third attempt was counted durably and no
                        // confirmation arrived: roll back rather than hand over
                        // a fourth time. Reached identically whether the last
                        // commit was torn or not — the media state is the same,
                        // and no in-progress marker exists to tell them apart.
                        let _ = writeln!(
                            ser,
                            "[ARGUS-AB] stage=rollback event=retry detail=\"previous commit torn, exhausting again\" attempts_used={} slot={}",
                            m.attempts_used,
                            security::slot_name(m.candidate_slot)
                        );
                        match rollback_commit(bs, volume, &r, &mut ser) {
                            Ok(_) => {}
                            Err(code) => {
                                let _ = writeln!(
                                    ser,
                                    "[ARGUS-LOADER] stage=handoff result=REFUSED reason=rollback_write_failed code={}",
                                    code
                                );
                                screen::refusal(code);
                                halt();
                            }
                        }
                        let _ = writeln!(
                            ser,
                            "[ARGUS-AB] stage=rollback event=exhausted slot={} attempts_used={} target={}",
                            security::slot_name(m.candidate_slot),
                            m.attempts_used,
                            security::slot_name(m.default_slot)
                        );
                        let _ = writeln!(
                            ser,
                            "[ARGUS-AB] stage=state event=transition from=CANDIDATE_TRYING to=ROLLBACK trigger=exhausted"
                        );
                        ab::mark(STEP_LOGGED | ab::STEP_W5);
                        boot_slot = m.default_slot;
                        action = AbAction::None;
                    } else {
                        boot_slot = m.candidate_slot;
                        action = AbAction::ConsumeAttempt;
                    }
                }
                _ => {
                    // A valid record in FACTORY or RECOVERY: not a state this
                    // loader boots from. Refuse rather than guess.
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=meta event=unbootable_state state={} code=E_AB_CORRUPT",
                        abmeta::state::name(m.state)
                    );
                    let _ = writeln!(
                        ser,
                        "[ARGUS-LOADER] stage=handoff result=REFUSED reason=metadata_state code=E_AB_CORRUPT"
                    );
                    screen::refusal("E_AB_CORRUPT");
                    halt();
                }
            }
        }
    }

    // ---- stage: the kernel-written confirmation --------------------------
    // `spec/boot-confirm-v1.md` §4: read `ArgusBootConfirm` after the metadata
    // and before the slot is verified. The loader only ever reads it — the
    // kernel is the only writer — and every outcome (absent, unreadable,
    // corrupt, no boot pending, found) has its own line, so the log cannot
    // claim the kernel failed to write when the read itself failed.
    let confirm_record = security::read_confirm(system_table, &mut ser);
    // The journal of a promotion that already happened. It is part of the
    // effective floor (`max(floor_file, pending_floor)`), never a prediction.
    let pending_floor = meta.map(|r| r.meta.pending_floor).unwrap_or(0);

    // ---- test hook: force one commit of the power-cut matrix --------------
    // Compiled only with `--cfg argus_test_ab_commit` (see tests/powercut-tests.sh)
    // and inert unless `\ARGUS\ABTEST.CFG` is on the ESP. It exists because the
    // triggers for W1 (a verified install) and W6 (a kernel confirmation) are
    // not implemented in this half; the *write* they perform is, and that is
    // what the matrix tests. Never part of a normal build.
    #[cfg(argus_test_ab_commit)]
    {
        if let Some(r) = meta {
            if let Some(step) = test_ab_step(bs, volume, &mut ser) {
                match test_ab_commit(bs, volume, &r, step, &mut ser) {
                    Ok(next) => {
                        meta = Some(next);
                        let m = next.meta;
                        boot_slot = m.boot_slot();
                        action = match m.state {
                            abmeta::state::CANDIDATE_READY | abmeta::state::CANDIDATE_TRYING => {
                                AbAction::ConsumeAttempt
                            }
                            _ => AbAction::StableBoot(m.state),
                        };
                    }
                    Err(code) => {
                        let _ = writeln!(
                            ser,
                            "[ARGUS-AB] stage=commit event=aborted step={} code={}",
                            step.name(),
                            code
                        );
                    }
                }
            }
        }
    }

    // ---- stage: slot verification ----------------------------------------
    // The chosen slot is verified end to end before anything is committed about
    // it: manifest signature, floor, config, kernel digest, ELF. A candidate
    // that fails here has not consumed an attempt (T11): it is removed and the
    // stable slot boots instead.
    let candidate_expected = meta.map(|r| r.meta.candidate_slot);
    let mut slot = boot_slot;
    let loaded = loop {
        // SAFETY: `BOOT_INFO` is a static we own; this borrow ends before the
        // mutable borrow taken when the structure is filled in below.
        let regions = unsafe { &(*addr_of!(BOOT_INFO)).memory_regions };
        match verify_and_load(
            bs,
            volume,
            slot,
            regions,
            (li.image_base as u64, li.image_size),
            pending_floor,
            &revocations,
            &mut reserved,
            &mut ser,
        ) {
            Ok(l) => break l,
            Err(code) => {
                let is_candidate = candidate_expected == Some(slot)
                    && meta.map(|r| r.meta.default_slot) != Some(slot);
                if is_candidate {
                    let r = meta.expect("candidate metadata is present");
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=slot event=invalid slot={} code=E_AB_SLOT_INVALID detail=\"candidate does not verify at boot; no attempt consumed\"",
                        security::slot_name(slot)
                    );
                    match rollback_commit(bs, volume, &r, &mut ser) {
                        Ok(_) => {}
                        Err(c) => {
                            let _ = writeln!(
                                ser,
                                "[ARGUS-LOADER] stage=handoff result=REFUSED reason=rollback_write_failed code={}",
                                c
                            );
                            screen::refusal(c);
                            halt();
                        }
                    }
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=state event=transition from=CANDIDATE_READY to=STABLE trigger=candidate_invalid code={}",
                        code
                    );
                    slot = r.meta.default_slot;
                    action = AbAction::None;
                    continue;
                }
                refuse(&mut ser, security::Refusal { stage: "slot", code });
            }
        }
    };

    let manifest = loaded.manifest;

    // The eight match tests of §4, in order, now that the signed manifest is
    // known: rules 5-7 compare against fields only the manifest carries, so
    // this is the earliest point at which all eight can be evaluated. A match
    // is what makes the transition commit below a *confirmed* one; a mismatch
    // is reported with its own event and nothing is accepted.
    let confirmed = security::match_confirm(
        confirm_record,
        meta.as_ref().map(|r| &r.meta),
        &manifest,
        REQUIRED_MILESTONE,
        &mut ser,
    );

    // ---- stage: the confirmation is consumed ------------------------------
    // §4: a match is not a log line. If the record the kernel wrote confirms
    // the candidate this boot is trying, §5's own table promotes it (T5, then
    // T6/W6) and the candidate's `security_version` is journalled in
    // `pending_floor`; if it arrives during a ROLLBACK, T9 is what leaves it.
    // Both decisions come from `abmeta::transition` — nothing here re-derives
    // the table. The write happens now, while boot services still exist, and
    // the boot then continues as the stable boot it has just become, which is
    // what arms this handoff's nonce (W9).
    let mut promoted_this_boot = false;
    if confirmed {
        match consume_confirm(bs, volume, meta, &manifest, &mut ser) {
            Ok(ConfirmOutcome::Ignored) => {}
            Ok(ConfirmOutcome::Promoted(next)) => {
                // W6 is on the medium, so the record the rest of this boot works
                // from is the promoted one. The slot already loaded is the slot
                // it now names as the default.
                action = AbAction::StableBoot(next.meta.state);
                meta = Some(next);
                promoted_this_boot = true;
            }
            Ok(ConfirmOutcome::LeftRollback(to)) => {
                // T9 writes nothing of its own: the record stays as it was read
                // and the stable-boot commit below is what writes `to`.
                action = AbAction::StableBoot(to);
            }
            Err(code) => {
                // §5: the promotion is the whole point of the handoff. If it
                // cannot be made durable, handing over would be a boot the
                // record does not account for. The confirmation is still on the
                // medium, so the next boot retries the same promotion.
                let _ = writeln!(
                    ser,
                    "[ARGUS-LOADER] stage=handoff result=REFUSED reason=promote_commit_failed code={}",
                    code
                );
                screen::refusal(code);
                halt();
            }
        }
    }

    // ---- stage: boot manager decision ------------------------------------
    // The menu is the decision about what this boot does, so it runs here —
    // after the slot was verified and its confirmation consumed, and *before*
    // `commit_ab_action`. Only the branch below that actually hands over calls
    // the commit: a choice that does not hand over can never leave an armed
    // `boot_nonce` or a counted attempt behind. The entries are built from the
    // verified slot and the A/B state just read; none of them names a path,
    // touches the floor, stores a preference, or re-offers a failed candidate.
    let mut entries: [MenuEntry; MENU_MAX_ENTRIES] =
        core::array::from_fn(|_| MenuEntry { kind: EntryKind::StartArgus, label: Line::new() });
    let entry_count = build_entries(meta.as_ref(), manifest.slot, &mut entries);
    let decision = boot_menu_decision(
        bs,
        &st,
        image_handle,
        fb,
        &entries[..entry_count],
        &mut ser,
    );
    // The menu's picture (or the log console it handed back to) is on screen:
    // the loader's own stage lines must not be drawn across it.
    let menu_painted = decision.painted;

    let loader_range = (li.image_base as u64, li.image_size);
    let kernel_buf = loaded.kernel_buf;
    let kernel_len = loaded.kernel_len;
    let image = loaded.image;
    // SAFETY: `kernel_buf` holds `kernel_len` initialised bytes read from the
    // slot's kernel file; the slice covers exactly that range.
    let file = unsafe { core::slice::from_raw_parts(kernel_buf, kernel_len) };

    // ---- stage: metadata commit ------------------------------------------
    // Everything that had to be true before a commit is true now: the slot has
    // been verified, the confirmation consumed, and the entry chosen. The
    // commit is made inside the branch that hands over to the kernel and
    // nowhere else, so the rule holds: an attempt is counted iff the handoff
    // happens. Writes happen here, while boot services still exist.
    let armed = match decision.kind {
        EntryKind::StartArgus => {
            commit_ab_action(bs, volume, meta, action, &manifest, confirmed, &mut ser)
        }
        EntryKind::BootLogConsole => {
            // The log console entry is the same verified boot with the console
            // left on screen; it hands over, so it commits like the default.
            commit_ab_action(bs, volume, meta, action, &manifest, confirmed, &mut ser)
        }
    };

    // ---- stage: pending floor --------------------------------------------
    // §8: the promotion wrote `pending_floor` before the floor was raised, so a
    // power cut between them loses nothing — the next boot raises the floor
    // from the journal. W7 (the floor file) then W8 (clearing the journal).
    //
    // The boot that promotes is the boot that *writes* the journal, so it does
    // not consume it: W7 and W8 are the next boot's work, which keeps the two
    // writes separately observable and separately survivable. What this boot
    // reports is still the effective floor, `max(floor_file, pending_floor)`.
    let floor_now = if promoted_this_boot {
        let journalled = meta.map(|r| r.meta.pending_floor).unwrap_or(0);
        loaded.boot_state.floor.floor.max(journalled)
    } else {
        floor_pending_step(
            bs,
            volume,
            meta,
            loaded.boot_state.floor.floor,
            &mut ser,
        )
    };

    // ---- stage: initrd ---------------------------------------------------
    // Loaded before the kernel segments are copied, so the page allocator can
    // be checked against the kernel's target range while nothing is written
    // yet. A mis-placed initrd is a load failure, never a silent overwrite.
    let initrd = load_initrd(bs, volume, &image, loader_range, &reserved, &mut ser);

    // The initrd is covered by the same signed manifest as the kernel, so a
    // swapped initrd is refused rather than handed to the kernel.
    if let Err(r) = security::verify_initrd(&manifest, initrd.phys, initrd.len, &mut ser) {
        refuse(&mut ser, r);
    }

    // ---- stage: load segments -------------------------------------------
    for i in 0..image.segment_count {
        let seg = image.segments[i];
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=elf-load segment={} paddr=0x{:x} vaddr=0x{:x} file_offset=0x{:x} filesz=0x{:x} memsz=0x{:x} flags=0x{:x}",
            i, seg.paddr, seg.vaddr, image.file_offsets[i], seg.filesz, seg.memsz, seg.flags
        );
    }

    copy_segments(file, &image, &mut ser);

    // `image_sha256`: SHA-256 over the segments as they now sit in memory —
    // `filesz` bytes each, in program-header order. The kernel recomputes
    // exactly this at M1, which is the only real proof that the code executing
    // is the code the manifest covered. Hashing the file instead would prove
    // nothing about the copy.
    let mut hasher = sha256::Sha256::new();
    let mut hashed_bytes = 0u64;
    for i in 0..image.segment_count {
        let seg = image.segments[i];
        if seg.filesz == 0 {
            continue;
        }
        // SAFETY: the loader copied `filesz` bytes to `seg.paddr` a moment ago,
        // from a file it has already authenticated, into pages the firmware
        // marked usable; the range is mapped and owned by us.
        let bytes =
            unsafe { core::slice::from_raw_parts(seg.paddr as *const u8, seg.filesz as usize) };
        hasher.update(bytes);
        hashed_bytes += seg.filesz;
    }
    let image_sha256 = hasher.finalize();
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo event=image_hashed segments={} bytes={} sha256={} source=copied_memory",
        image.segment_count,
        hashed_bytes,
        security::Hex(&image_sha256)
    );

    // ---- stage: BootInfo ------------------------------------------------
    let kernel_phys_start = image.segments[..image.segment_count]
        .iter()
        .map(|s| s.paddr)
        .min()
        .unwrap_or(0);
    let kernel_phys_end = image.segments[..image.segment_count]
        .iter()
        .map(|s| s.end())
        .max()
        .unwrap_or(0);

    // SAFETY: `BOOT_INFO` is a static we own and nothing else holds a
    // reference to it.
    let bi = unsafe { &mut *addr_of_mut!(BOOT_INFO) };
    bi.magic = bootinfo::BOOTINFO_MAGIC;
    bi.abi_version = bootinfo::ABI_VERSION;
    bi.boot_tsc = read_tsc();
    bi.kernel_entry = image.entry;
    bi.kernel_image_bytes = image.image_bytes;
    bi.segment_count = image.segment_count as u32;
    bi.kernel_phnum = image.phnum;
    bi.segments = image.segments;
    bi.memory_region_count = region_count as u32;
    bi.memory_region_capacity = bootinfo::MAX_MEMORY_REGIONS as u32;
    bi.map_desc_size = desc_size as u32;
    bi.map_desc_version = desc_version;
    bi.map_key = map_key as u64;
    bi.rsdp_phys = acpi.phys;
    bi.rsdp_checksum = acpi.checksum;
    bi.acpi_present = acpi.present;
    bi.rsdp_revision = acpi.revision;
    bi.framebuffer = fb;
    bi.initrd_phys = initrd.phys;
    bi.initrd_len = initrd.len;
    bi.kernel_phys_start = kernel_phys_start;
    bi.kernel_phys_len = kernel_phys_end - kernel_phys_start;
    bi.loader_reserved_count = reserved.count as u32;
    bi.loader_reserved_capacity = bootinfo::MAX_LOADER_RESERVED as u32;
    bi.loader_reserved = reserved.items;
    bi.boot_slot = manifest.slot as u32;
    bi.boot_reason = bootinfo::boot_reason::COLD_BOOT;
    bi.debug_serial = DebugSerial {
        base_port: COM1,
        present: serial_present as u8,
        _reserved: 0,
        baud: 115200,
    };
    bi.system_table = system_table as u64;

    // The confirmation the kernel must write, and the digest that proves it is
    // running the image the loader verified. `expected` is 1 only when a nonce
    // was armed durably in this handoff's commit: without that there is nothing
    // for the kernel to echo, and it must write nothing.
    bi.confirm = bootinfo::BootConfirm::ZERO;
    if let Some(a) = armed {
        let epoch = meta.map(|r| r.meta.epoch).unwrap_or(1);
        bi.confirm = bootinfo::BootConfirm {
            fmt: 1,
            expected: 1,
            slot: manifest.slot,
            milestone: REQUIRED_MILESTONE,
            _reserved: 0,
            boot_nonce: a.nonce,
            ab_seq: a.seq,
            ab_epoch: epoch,
            security_version: manifest.security_version,
            slot_generation: manifest.slot_generation,
            kernel_digest: manifest.kernel_digest,
            image_sha256,
        };
    }
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=confirm expected={} fmt={} slot={} milestone={} ab_seq={} ab_epoch={} security_version={} slot_generation={} nonce=0x{:016x}",
        bi.confirm.expected,
        bi.confirm.fmt,
        security::slot_name(bi.confirm.slot),
        bi.confirm.milestone,
        bi.confirm.ab_seq,
        bi.confirm.ab_epoch,
        bi.confirm.security_version,
        bi.confirm.slot_generation,
        bi.confirm.boot_nonce
    );

    let mut flags = 0u32;
    if clamped {
        flags |= bootinfo::FLAG_MEMMAP_CLAMPED;
    }
    if reserved.clamped {
        flags |= bootinfo::FLAG_LOADER_RESERVED_CLAMPED;
    }
    if fb.phys != 0 && fb.width != 0 {
        flags |= bootinfo::FLAG_FRAMEBUFFER_PRESENT;
    }
    if acpi.present != 0 {
        flags |= bootinfo::FLAG_ACPI_PRESENT;
    }
    if initrd.len != 0 {
        flags |= bootinfo::FLAG_INITRD_PRESENT;
    }
    bi.flags = flags;

    // The structure is *not* sealed yet: `map_key` is only final after
    // `ExitBootServices` succeeds, and sealing twice would mean the checksum
    // the kernel verifies is not the one computed over the fields it read.
    // One seal, immediately before the jump.

    // Print the fields the kernel will read, so the two traces can be compared
    // line for line.
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=memory_map count={} capacity={} desc_size={} map_key=0x{:x}",
        bi.memory_region_count, bi.memory_region_capacity, bi.map_desc_size, bi.map_key
    );
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=acpi present={} rsdp=0x{:x} revision={} checksum=0x{:02x}",
        bi.acpi_present, bi.rsdp_phys, bi.rsdp_revision, bi.rsdp_checksum
    );
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=framebuffer phys=0x{:x} width={} height={} stride={} format={} size=0x{:x}",
        bi.framebuffer.phys,
        bi.framebuffer.width,
        bi.framebuffer.height,
        bi.framebuffer.stride,
        bootinfo::pixel_format::name(bi.framebuffer.pixel_format),
        bi.framebuffer.size_bytes
    );
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=initrd phys=0x{:x} len=0x{:x}",
        bi.initrd_phys, bi.initrd_len
    );
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=kernel_phys start=0x{:x} len=0x{:x} phnum={}",
        bi.kernel_phys_start, bi.kernel_phys_len, bi.kernel_phnum
    );
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=loader_reserved count={}",
        bi.loader_reserved_count
    );
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=boot_slot value={} boot_reason={}",
        bi.boot_slot,
        bootinfo::boot_reason::name(bi.boot_reason)
    );
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo field=debug_serial port=0x{:x} baud={} present={}",
        bi.debug_serial.base_port, bi.debug_serial.baud, bi.debug_serial.present
    );

    // ---- stage: floor and confirmation ----------------------------------
    // Writes must happen while boot services still exist, and must happen after
    // every check has passed: a refused boot changes nothing on disk.
    security::commit_boot_state(&loaded.boot_state, floor_now, &mut ser);

    // ---- stage: exit boot services --------------------------------------
    let exit_status = exit_boot_services(bs, image_handle, &mut map_key, &mut ser);
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=exit-boot-services result={} status=0x{:x} map_key=0x{:x}",
        if exit_status == EFI_SUCCESS { "EFI_SUCCESS" } else { "FAILED" },
        exit_status,
        map_key
    );
    if exit_status != EFI_SUCCESS {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=handoff result=REFUSED reason=exit_boot_services_failed");
        screen::refusal("E_EXIT_BOOT_SERVICES");
        halt();
    }
    // With the boot menu on screen, the two log lines below are serial only:
    // they would otherwise be drawn across the menu the owner is looking at.
    if !menu_painted {
        on_screen!(
            "ExitBootServices",
            "firmware released, map key 0x{:x}",
            map_key
        );
    }

    // The map key that actually worked is the one the kernel needs to reason
    // about the map it was handed, so record it before sealing.
    bi.map_key = map_key as u64;

    // The single seal. Every field above is final from here on, because the
    // checksum covers all of them.
    bi.seal();
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootinfo event=sealed address=0x{:x} magic=0x{:x} abi_version={} abi_size={} checksum=0x{:08x} flags=0x{:x}",
        addr_of!(BOOT_INFO) as usize,
        bi.magic,
        bi.abi_version,
        bi.abi_size,
        bi.checksum,
        bi.flags
    );

    // Test hook: `tests/bootinfo-checksum.sh` builds the loader with
    // `--cfg argus_test_corrupt_bootinfo` and this flips a flag bit *after*
    // sealing, which is exactly the silent-corruption case the kernel's
    // checksum check exists for. Never compiled into a normal build.
    #[cfg(argus_test_corrupt_bootinfo)]
    {
        bi.flags |= bootinfo::FLAG_TEST_CORRUPTED;
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=bootinfo event=test_corruption injected=1 field=flags bit=15 checksum_now_stale=1"
        );
    }

    // ---- stage: handoff --------------------------------------------------
    // Nothing below this line may call a boot service: they are gone.
    let bootinfo_ptr: *const BootInfo = addr_of!(BOOT_INFO);
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=handoff event=jump entry=0x{:x} bootinfo=0x{:x} abi=sysv-x86_64 arg0=rdi checksum=0x{:08x}",
        image.entry, bootinfo_ptr as usize, bi.checksum
    );
    // The last thing the loader draws. The kernel draws its own banner below
    // this line, so the screen ends up showing both halves of the handoff.
    // With the boot menu on screen, this line is serial only, for the same
    // reason as the ExitBootServices line above.
    if !menu_painted {
        on_screen!(
            "handoff",
            "jumped to kernel at 0x{:x}, BootInfo 0x{:x}",
            image.entry,
            bootinfo_ptr as usize
        );
    }

    // SAFETY: the entry point was validated to lie inside an executable
    // PT_LOAD segment that we just copied, in memory the firmware marked
    // usable, with no overlap against this loader. `bootinfo_ptr` points at a
    // static that outlives this function. This never returns by construction.
    unsafe { jump_to_kernel(bootinfo_ptr, image.entry) }
}

/// Hand control to the kernel. Never returns.
///
/// # Safety
///
/// `entry` must be a validated executable address inside a segment that has
/// already been copied into memory, and `bootinfo` must point at a live
/// `BootInfo` that remains mapped for the kernel's lifetime.
unsafe fn jump_to_kernel(bootinfo: *const BootInfo, entry: u64) -> ! {
    let stack_top = addr_of_mut!(JUMP_STACK) as usize + 8192;
    // SAFETY: we are about to stop being a UEFI application. Switching RSP to
    // our own static stack means the following instructions do not rely on
    // firmware-owned memory. `rdi` is the x86-64 SysV first argument register,
    // which is where the kernel's `_start` expects the BootInfo pointer.
    // `options(noreturn)` is correct: the target never returns to this frame.
    unsafe {
        core::arch::asm!(
            "mov rsp, {stack}",
            "mov rdi, {bi}",
            "jmp {entry}",
            stack = in(reg) stack_top,
            bi = in(reg) bootinfo as usize,
            entry = in(reg) entry,
            options(noreturn)
        );
    }
}

fn read_tsc() -> u64 {
    // SAFETY: `rdtsc` reads a monotonically increasing cycle counter. It has
    // no memory side effects and cannot fault in ring 0.
    unsafe { core::arch::x86_64::_rdtsc() }
}

// ---------------------------------------------------------------------------
// ACPI
// ---------------------------------------------------------------------------

struct AcpiInfo {
    phys: u64,
    checksum: u8,
    present: u8,
    revision: u8,
}

/// Find the ACPI RSDP in the system table's configuration table array.
///
/// ACPI 2.0+ is preferred (36-byte RSDP, XSDT); the 1.0 entry is the fallback.
/// The checksum is computed here and stored, so the kernel can prove the table
/// it was handed is the one the firmware published without trusting us.
fn find_acpi(st: &SystemTable, ser: &mut Serial) -> AcpiInfo {
    let none = AcpiInfo {
        phys: 0,
        checksum: 0,
        present: 0,
        revision: 0,
    };

    if st.configuration_table.is_null() || st.number_of_table_entries == 0 {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=acpi event=absent reason=no_configuration_table");
        return none;
    }

    // Two passes: the first takes ACPI 2.0+, the second accepts 1.0.
    for (pass, want) in [(1u8, ACPI_20_TABLE_GUID), (2u8, ACPI_TABLE_GUID)] {
        for i in 0..st.number_of_table_entries {
            // SAFETY: the firmware reported `number_of_table_entries` entries
            // at `configuration_table`; every index below that count is a valid
            // EFI_CONFIGURATION_TABLE.
            let entry = unsafe { &*(st.configuration_table as *const ConfigurationTable).add(i) };
            if entry.vendor_guid != want || entry.vendor_table.is_null() {
                continue;
            }
            let phys = entry.vendor_table as u64;
            // SAFETY: the configuration table points at an RSDP the firmware
            // published; it is at least 20 bytes and lives in memory that is
            // mapped until ExitBootServices, which we have not called.
            let bytes = unsafe { core::slice::from_raw_parts(entry.vendor_table as *const u8, 36) };
            if &bytes[0..8] != b"RSD PTR " {
                let _ = writeln!(
                    ser,
                    "[ARGUS-LOADER] stage=acpi event=bad_signature pass={} phys=0x{:x}",
                    pass, phys
                );
                continue;
            }
            let revision = bytes[15];
            let len = if revision >= 2 { 36 } else { 20 };
            let sum = bytes[..len].iter().fold(0u8, |a, b| a.wrapping_add(*b));
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=acpi event=found pass={} phys=0x{:x} revision={} length={} checksum_sum=0x{:02x} valid={}",
                pass,
                phys,
                revision,
                len,
                sum,
                (sum == 0) as u8
            );
            if sum != 0 {
                // A bad checksum is a finding, not something to paper over:
                // report the table but refuse to mark ACPI as present.
                return AcpiInfo {
                    phys,
                    checksum: sum,
                    present: 0,
                    revision,
                };
            }
            return AcpiInfo {
                phys,
                checksum: sum,
                present: 1,
                revision,
            };
        }
    }

    let _ = writeln!(ser, "[ARGUS-LOADER] stage=acpi event=absent reason=no_rsdp_in_configuration_table");
    none
}

// ---------------------------------------------------------------------------
// Framebuffer
// ---------------------------------------------------------------------------

/// Resolutions the screen prefers, best first.
///
/// 1920x1080 is what the owner's laptop panel is and what the boot output is
/// laid out for; the rest are honest fallbacks for firmware that offers less.
/// Anything not on this list is still usable — see `choose_mode`, which falls
/// back to the largest mode the firmware does offer, 640x480 included.
const PREFERRED_MODES: [(u32, u32); 5] = [
    (1920, 1080),
    (1280, 720),
    (1024, 768),
    (800, 600),
    (640, 480),
];

/// Read the current GOP mode, choose a resolution, and set it.
///
/// With `-display none` there is still a VGA device, so OVMF normally has a
/// GOP; if it does not, the fields stay zero and the flag stays clear. A missing
/// GOP must never stop a boot — the serial console is the diagnostic channel
/// (Phase I §9: "Pornirea fără interfață grafică rămâne posibilă").
///
/// Mode selection is deliberate rather than "whatever the firmware left": the
/// firmware's default is often 800x600, which wastes a 1080p panel and makes the
/// boot text hard to read from a sofa. QueryMode is called for every mode,
/// which is also the only way to log what the machine actually offers — useful
/// when the same image is tried on the owner's hardware.
fn find_framebuffer(bs: &BootServices, image_handle: Handle, ser: &mut Serial) -> FramebufferInfo {
    let mut count = 0usize;
    let mut buf: *mut Handle = null_mut();
    // SAFETY: `locate_handle_buffer` allocates the array with pool memory and
    // reports its length in `count`; we free it below with the matching
    // `free_pool`.
    let s = unsafe {
        (bs.locate_handle_buffer)(
            EFI_LOCATE_BY_PROTOCOL,
            &GRAPHICS_OUTPUT_PROTOCOL,
            null_mut(),
            &mut count,
            &mut buf,
        )
    };
    if is_error(s) || buf.is_null() || count == 0 {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=gop event=absent status=0x{:x} handles={}",
            s, count
        );
        return FramebufferInfo::ZERO;
    }

    let mut proto: *mut c_void = null_mut();
    // SAFETY: `buf[0]` is a handle the firmware just returned; `handle_protocol`
    // either writes a valid protocol pointer into `proto` or returns an error.
    let hs = unsafe {
        (bs.handle_protocol)(*buf, &GRAPHICS_OUTPUT_PROTOCOL, &mut proto as *mut *mut c_void)
    };
    // SAFETY: `buf` came from `locate_handle_buffer` and is ours to free.
    unsafe { (bs.free_pool)(buf as *mut u8) };
    if is_error(hs) || proto.is_null() {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=gop event=absent reason=handle_protocol status=0x{:x}",
            hs
        );
        return FramebufferInfo::ZERO;
    }

    // SAFETY: `proto` is a live EFI_GRAPHICS_OUTPUT_PROTOCOL; `Mode` and its
    // `Info` are firmware-owned and valid until ExitBootServices.
    let gop = unsafe { &*(proto as *const GraphicsOutput) };
    if gop.mode.is_null() {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=gop event=absent reason=null_mode");
        return FramebufferInfo::ZERO;
    }
    // SAFETY: as above — `mode` is non-null and firmware-owned.
    let mode = unsafe { &*gop.mode };
    if mode.info.is_null() || mode.size_of_info < core::mem::size_of::<GopModeInfo>() {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=gop event=absent reason=no_mode_info size={}",
            mode.size_of_info
        );
        return FramebufferInfo::ZERO;
    }
    // SAFETY: `info` points at a GopModeInfo the firmware filled in, and we just
    // checked that at least that many bytes are there.
    let info = unsafe { &*mode.info };

    // The mode the firmware left us in, before anything is changed.
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=gop event=present mode={} max_mode={} base=0x{:x} size=0x{:x} resolution={}x{} stride={} format={}",
        mode.mode,
        mode.max_mode,
        mode.framebuffer_base,
        mode.framebuffer_size,
        info.horizontal_resolution,
        info.vertical_resolution,
        info.pixels_per_scan_line,
        bootinfo::pixel_format::name(info.pixel_format)
    );

    // ---- enumerate -------------------------------------------------------
    // Every mode is queried and logged. This is how "prefer 1920x1080 if it is
    // offered" is answered with a measurement instead of an assumption, and the
    // log then says which modes this machine has.
    let mut best_preferred: Option<(usize, u32, u32, usize)> = None; // (rank, w, h, index)
    let mut largest: Option<(u32, u32, u32, u32)> = None; // (area, index, w, h)
    let mut hint_mode: Option<(u32, u32, u32)> = None; // (index, w, h)
    // The modes this firmware actually offers, kept so that a hint it cannot
    // satisfy can be answered with a list instead of a shrug.
    let mut offered: [(u32, u32); 16] = [(0, 0); 16];
    let mut offered_count = 0usize;

    // Precedence: `\ARGUS\SCREEN.CFG` on the ESP wins, then the hypervisor's
    // `fw_cfg` hint, then the preference list below. Both hints can only pick a
    // mode the firmware offers; neither is required for a boot.
    let hint = match read_screen_cfg(bs, image_handle, ser) {
        Some(h) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=gop event=hint source=esp_file path={} requested={}x{}",
                fwcfg::SCREEN_CFG_PATH, h.width, h.height
            );
            Some(h)
        }
        None => fwcfg::screen_hint().map(|h| {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=gop event=hint source=fw_cfg requested={}x{}",
                h.width, h.height
            );
            h
        }),
    };
    for index in 0..mode.max_mode {
        let mut size: usize = 0;
        let mut ptr: *mut GopModeInfo = null_mut();
        // SAFETY: `gop` is live, `index < max_mode`, and the out-parameters are
        // valid locals. On success the firmware allocates the info block.
        let qs = unsafe { (gop.query_mode)(proto, index, &mut size, &mut ptr) };
        if is_error(qs) || ptr.is_null() {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=gop event=mode-query index={} result=FAILED status=0x{:x}",
                index, qs
            );
            continue;
        }
        // SAFETY: the firmware just returned a valid mode-info block of at least
        // `size` bytes at `ptr`.
        let mi = unsafe { &*ptr };
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=gop event=mode-query index={} resolution={}x{} stride={} format={}",
            index,
            mi.horizontal_resolution,
            mi.vertical_resolution,
            mi.pixels_per_scan_line,
            bootinfo::pixel_format::name(mi.pixel_format)
        );
        let (w, h) = (mi.horizontal_resolution, mi.vertical_resolution);
        // A mode we cannot draw into is not a candidate. BltOnly has no linear
        // framebuffer at all, and BitMask needs per-channel masks that
        // `FramebufferInfo` does not carry (see `fbcon`).
        let drawable = mi.pixel_format == bootinfo::pixel_format::RED_GREEN_BLUE_RESERVED_8BIT
            || mi.pixel_format == bootinfo::pixel_format::BLUE_GREEN_RED_RESERVED_8BIT;
        if drawable && mi.pixels_per_scan_line >= w {
            if offered_count < offered.len() {
                offered[offered_count] = (w, h);
                offered_count += 1;
            }
            if let Some(hint) = &hint {
                if hint_mode.is_none() && w == hint.width && h == hint.height {
                    hint_mode = Some((index, w, h));
                }
            }
            if let Some(rank) = PREFERRED_MODES.iter().position(|&(pw, ph)| pw == w && ph == h) {
                if best_preferred.map_or(true, |b| rank < b.0) {
                    best_preferred = Some((rank, w, h, index as usize));
                }
            }
            if largest.map_or(true, |l| w * h > l.0) {
                largest = Some((w * h, index, w, h));
            }
        }
        // SAFETY: `ptr` was allocated by QueryMode with the firmware's pool
        // allocator; the caller owns it and frees it exactly once.
        unsafe { (bs.free_pool)(ptr as *mut u8) };
    }

    // ---- choose ----------------------------------------------------------
    // An explicit request — `\ARGUS\SCREEN.CFG` on the ESP, or the hypervisor's
    // `-fw_cfg name=opt/argus/screen,string=640x480` — wins if the firmware
    // really offers that mode. A request it cannot satisfy is logged with the
    // modes it *does* offer, and the boot continues on the normal preference
    // order: a display hint must never be able to stop a boot.
    if let Some(h) = &hint {
        if hint_mode.is_none() {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=gop event=hint result=UNAVAILABLE requested={}x{} offered_modes={} detail=\"the firmware does not offer that mode; falling back to the preference order\"",
                h.width, h.height, offered_count
            );
            for &(w, h) in offered[..offered_count].iter() {
                let _ = writeln!(ser, "[ARGUS-LOADER] stage=gop event=offered resolution={}x{}", w, h);
            }
        }
    }
    let chosen = match (hint_mode, best_preferred, largest) {
        (Some((index, w, h)), _, _) => Some((index, w, h, true, 9)),
        (None, Some((rank, w, h, index)), _) => Some((index as u32, w, h, true, rank)),
        (None, None, Some((_, index, w, h))) => Some((index, w, h, false, 0)),
        (None, None, None) => None,
    };

    let Some((index, want_w, want_h, preferred, rank)) = chosen else {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=gop event=no-drawable-mode modes={} detail=\"every mode was BltOnly, BitMask, or had stride < width\"",
            mode.max_mode
        );
        return FramebufferInfo::ZERO;
    };

    // ---- set -------------------------------------------------------------
    if index != mode.mode {
        // SAFETY: `gop` is live and `index` came from a successful QueryMode.
        let ss = unsafe { (gop.set_mode)(proto, index) };
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=gop event=mode-set index={} resolution={}x{} preferred={} rank={} status=0x{:x} result={}",
            index,
            want_w,
            want_h,
            preferred as u8,
            rank,
            ss,
            if is_error(ss) { "FAILED" } else { "OK" }
        );
        if is_error(ss) {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=gop event=mode-set result=KEEPING_CURRENT index={} detail=\"SetMode refused; drawing into the mode the firmware left\"",
                mode.mode
            );
        }
    } else {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=gop event=mode-set index={} resolution={}x{} preferred={} rank={} result=ALREADY_CURRENT",
            index, want_w, want_h, preferred as u8, rank
        );
    }

    // Re-read `Mode` after SetMode: the base address and size are allowed to
    // change with the mode, and the info block is rewritten in place.
    // SAFETY: `gop.mode` is firmware-owned and non-null (checked above).
    let mode = unsafe { &*gop.mode };
    if mode.info.is_null() || mode.size_of_info < core::mem::size_of::<GopModeInfo>() {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=gop event=absent reason=no_mode_info_after_set size={}",
            mode.size_of_info
        );
        return FramebufferInfo::ZERO;
    }
    // SAFETY: as above — the info block the firmware just rewrote.
    let info = unsafe { &*mode.info };

    let fb = FramebufferInfo {
        phys: mode.framebuffer_base,
        width: info.horizontal_resolution,
        height: info.vertical_resolution,
        stride: info.pixels_per_scan_line,
        pixel_format: info.pixel_format,
        size_bytes: mode.framebuffer_size as u64,
    };

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=gop event=selected mode={} base=0x{:x} resolution={}x{} stride={} format={} bytes_per_row={} size=0x{:x}",
        mode.mode,
        fb.phys,
        fb.width,
        fb.height,
        fb.stride,
        bootinfo::pixel_format::name(fb.pixel_format),
        fb.stride as u64 * 4,
        fb.size_bytes
    );

    // ---- attach the on-screen console ------------------------------------
    match screen::attach(fb) {
        Ok(()) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=screen result=READY width={} height={} stride={}",
                fb.width, fb.height, fb.stride
            );
        }
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=screen result=ABSENT reason={} width={} height={} stride={} format={}",
                reason.reason(),
                fb.width,
                fb.height,
                fb.stride,
                bootinfo::pixel_format::name(fb.pixel_format)
            );
        }
    }

    fb
}

// ---------------------------------------------------------------------------
// Screen configuration
// ---------------------------------------------------------------------------

/// Read `\ARGUS\SCREEN.CFG` from the ESP: one line, `WxH`, e.g. `640x480`.
///
/// An absent file, an unreadable volume or a malformed line all return `None`
/// and are logged; none of them can stop a boot. The volume is resolved quietly
/// through the loaded image's device handle — the first route `find_boot_volume`
/// takes — so this does not add volume-stage noise to the log.
///
/// Nothing security-relevant depends on this file: it can only choose a display
/// mode out of the ones the firmware already offers, and the serial log records
/// what was asked for and what was used.
fn read_screen_cfg(
    bs: &BootServices,
    image_handle: Handle,
    ser: &mut Serial,
) -> Option<fwcfg::ModeHint> {
    let Some(li_ptr) = get_loaded_image(bs, image_handle) else {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=screen-cfg event=absent reason=no_loaded_image"
        );
        return None;
    };
    // SAFETY: the firmware just returned a live EFI_LOADED_IMAGE_PROTOCOL for
    // our own image handle.
    let li = unsafe { &*li_ptr };
    let Some(sfs) = probe_sfs(bs, li.device_handle) else {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=screen-cfg event=absent reason=no_filesystem"
        );
        return None;
    };
    let (buf, len) = match security::read_file(bs, sfs, fwcfg::SCREEN_CFG_PATH, 32) {
        Ok(v) => v,
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=screen-cfg event=absent path={} reason={}",
                fwcfg::SCREEN_CFG_PATH,
                reason
            );
            return None;
        }
    };
    // SAFETY: `read_file` returned a pool buffer holding exactly `len`
    // initialised bytes, valid until ExitBootServices.
    let bytes = unsafe { core::slice::from_raw_parts(buf, len) };
    match fwcfg::parse_mode(bytes) {
        Some(h) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=screen-cfg event=present path={} bytes={} requested={}x{}",
                fwcfg::SCREEN_CFG_PATH,
                len,
                h.width,
                h.height
            );
            Some(h)
        }
        None => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=screen-cfg event=absent path={} reason=bad_format bytes={}",
                fwcfg::SCREEN_CFG_PATH,
                len
            );
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Boot manager: entries, keyboard, countdown (the EMBER menu)
// ---------------------------------------------------------------------------

/// The word that draws no menu at all, leaving the plain boot log console —
/// the diagnostic path, kept so a screen can never be the only way to see a
/// boot.
const LOG_WORD: &str = "log";

/// The word that used to select the retired teal screen. The file is still
/// read so a boot that carries it is not misread, and it no longer changes the
/// screen: that screen's rows and hints were literals for things the loader
/// never did (owner's decision, 2026-12-20: only entries that work are shown).
const RETIRED_TEAL_WORD: &str = "oxr";

/// How long the menu waits with no key before it launches the default entry.
/// The countdown on screen is the remaining time of the very timer event that
/// ends in that launch.
const MENU_TIMEOUT_MS: u64 = 2_000;

/// One UEFI timer tick: the period of the periodic event the countdown is
/// driven by, in milliseconds and in the 100 ns units `SetTimer` takes.
const MENU_TICK_MS: u64 = 50;
const MENU_TICK_100NS: u64 = MENU_TICK_MS * 10_000;

/// The most entries this slice can build.
const MENU_MAX_ENTRIES: usize = 4;

/// The compiled kinds of boot-manager entries.
///
/// A kind is code the loader has; an entry is a kind plus a label built at
/// runtime from what the loader knows at this boot (the slot it verified, the
/// A/B state read from AB.META). A button without code is not an entry.
#[derive(Clone, Copy, PartialEq)]
enum EntryKind {
    /// Launch the verified slot: the automatic path. Every entry names a
    /// slot; none names a path, and none bypasses `verify_and_load`.
    StartArgus,
    /// Leave the boot log console on screen and continue the same boot — the
    /// existing `log` path, drawn again from the console's own history.
    BootLogConsole,
}

impl EntryKind {
    const fn name(self) -> &'static str {
        match self {
            EntryKind::StartArgus => "start-argus",
            EntryKind::BootLogConsole => "log-console",
        }
    }
}

/// One entry the menu offers: a compiled kind and the label built for it.
struct MenuEntry {
    kind: EntryKind,
    label: Line,
}

/// The A/B state word shown in the entry label, read from AB.META — never a
/// literal. `factory` is the state when there is no record yet.
fn state_word(meta: Option<&abmeta::ReadResult>) -> &'static str {
    match meta {
        None => "factory",
        Some(r) => match r.meta.state {
            abmeta::state::STABLE | abmeta::state::CANDIDATE_CONFIRMED => "stable",
            abmeta::state::CANDIDATE_READY | abmeta::state::CANDIDATE_TRYING => "candidate",
            abmeta::state::ROLLBACK => "ROLLBACK",
            abmeta::state::FACTORY => "factory",
            abmeta::state::RECOVERY => "recovery",
            _ => "unknown",
        },
    }
}

/// Build the entry list from what the loader actually verified this boot.
///
/// Only entries that work exist: the slot launch, labelled from the verified
/// slot and the AB.META state, and the boot log console.
fn build_entries(
    meta: Option<&abmeta::ReadResult>,
    slot: u8,
    entries: &mut [MenuEntry; MENU_MAX_ENTRIES],
) -> usize {
    let mut count = 0;

    let mut label = Line::new();
    let _ = write!(
        label,
        "Start ARGUS - slot {}, {}",
        security::slot_name(slot),
        state_word(meta)
    );
    entries[count] = MenuEntry { kind: EntryKind::StartArgus, label };
    count += 1;

    let mut label = Line::new();
    let _ = write!(label, "Boot log console");
    entries[count] = MenuEntry { kind: EntryKind::BootLogConsole, label };
    count += 1;

    count
}

/// What the menu decided: which entry to run and how it was chosen.
#[derive(Clone, Copy)]
struct Decision {
    kind: EntryKind,
    /// `key`, `timeout`, `config` (`log` in BOOTMENU.CFG) or `no_menu`.
    via: &'static str,
    /// The entry's index in the list; `-1` when no menu was shown.
    index: i32,
    /// The menu left its picture on screen: the loader's own stage lines would
    /// be drawn across it, so they stay on serial only.
    painted: bool,
}

/// Which screen `\ARGUS\BOOTMENU.CFG` asks for.
#[derive(Clone, Copy, PartialEq)]
enum MenuChoice {
    /// The EMBER menu with the entries the loader built — the default.
    Ember,
    /// No menu: the boot log console only, asked for with `log`.
    Log,
}

impl MenuChoice {
    const fn name(self) -> &'static str {
        match self {
            MenuChoice::Ember => "ember",
            MenuChoice::Log => "log",
        }
    }
}

/// The screen to draw, and whether the ESP's file asked for it.
struct MenuRequest {
    choice: MenuChoice,
    /// `default` when no file decided it, `config` when the file did.
    source: &'static str,
}

impl MenuRequest {
    const fn default_ember() -> Self {
        MenuRequest { choice: MenuChoice::Ember, source: "default" }
    }
}

/// Whole seconds shown for `ms` of real remaining time: rounded up, so the
/// display never reaches 0 while the launch is still one tick away.
fn secs_of(ms: u64) -> u32 {
    ((ms + 999) / 1000) as u32
}

/// The key's name for the serial log.
fn key_name(key: InputKey) -> &'static str {
    if key.scan_code == SCAN_UP {
        "up"
    } else if key.scan_code == SCAN_DOWN {
        "down"
    } else if key.unicode_char == 0x0D || key.unicode_char == 0x0A {
        "enter"
    } else {
        "other"
    }
}

/// Run the boot manager: paint the menu, read the keyboard, run the countdown,
/// and say which entry was chosen and how.
///
/// The countdown is a UEFI periodic timer event (`SetTimer`, `WaitForEvent`):
/// every tick takes exactly one [`MENU_TICK_MS`] off the remaining time, the
/// number on screen is derived from that remaining time, and its expiry is
/// what launches the default entry. The keyboard is polled with
/// `ReadKeyStroke`; any key stops the countdown, the arrows move the
/// selection, and Enter activates the selected entry.
///
/// This function reads no security state and writes none: an entry names a
/// slot, and everything an entry launches goes through the same verified
/// functions the automatic path already ran.
fn boot_menu_decision(
    bs: &BootServices,
    st: &SystemTable,
    image_handle: Handle,
    fb: FramebufferInfo,
    entries: &[MenuEntry],
    ser: &mut Serial,
) -> Decision {
    let default_index = 0usize;
    let request = bootmenu_choice(bs, image_handle, ser);
    if request.choice == MenuChoice::Log {
        // The diagnostic path: no menu at all, the boot log console stays.
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=bootmenu event=skipped path={} reason=log_requested theme=log source={}",
            bootmenu::CFG_PATH, request.source
        );
        let decision = Decision {
            kind: EntryKind::BootLogConsole,
            via: "config",
            index: -1,
            painted: false,
        };
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=bootmenu event=entry name={} via=config path={} source={}",
            decision.kind.name(),
            bootmenu::CFG_PATH,
            request.source
        );
        return decision;
    }

    let mut labels: [&str; MENU_MAX_ENTRIES] = [""; MENU_MAX_ENTRIES];
    for (i, entry) in entries.iter().enumerate() {
        labels[i] = entry.label.as_str();
    }
    let mut state = ember::MenuState {
        labels: &labels[..entries.len()],
        selected: default_index,
        countdown: ember::Countdown::Running(secs_of(MENU_TIMEOUT_MS)),
    };

    match ember::paint(fb, &state) {
        Ok(()) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=bootmenu event=painted path={} canvas={}x{} atlas={} theme={} source={} entries={} selected={} countdown_ms={}",
                bootmenu::CFG_PATH,
                fb.width,
                fb.height,
                "host-generated",
                request.choice.name(),
                request.source,
                entries.len(),
                state.selected,
                MENU_TIMEOUT_MS
            );
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=bootmenu event=countdown secs={} remaining_ms={}",
                secs_of(MENU_TIMEOUT_MS),
                MENU_TIMEOUT_MS
            );
        }
        Err(skip) => {
            // No menu could be painted: the log console is on screen and the
            // default entry launches, exactly as a boot without a menu would.
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=bootmenu event=skipped path={} reason={} theme={} source={}",
                bootmenu::CFG_PATH,
                skip.reason(),
                request.choice.name(),
                request.source
            );
            let decision = Decision {
                kind: entries[default_index].kind,
                via: "no_menu",
                index: default_index as i32,
                painted: false,
            };
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=bootmenu event=entry name={} via=no_menu selected={}",
                decision.kind.name(),
                default_index
            );
            return decision;
        }
    }

    // ---- the countdown's timer: one periodic UEFI event ------------------
    let mut timer: Event = 0;
    let created = unsafe {
        (bs.create_event)(
            EVT_TIMER,
            TPL_APPLICATION,
            None,
            core::ptr::null_mut(),
            &mut timer as *mut Event,
        )
    };
    let mut timer_ok = !is_error(created) && timer != 0;
    if timer_ok {
        let armed = unsafe { (bs.set_timer)(timer, TIMER_PERIODIC, MENU_TICK_100NS) };
        if is_error(armed) {
            timer_ok = false;
        }
    }
    if !timer_ok {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=bootmenu event=timer result=unavailable status=0x{:x} fallback=stall",
            created
        );
    }

    let con_in = st.con_in;
    if con_in.is_null() {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=bootmenu event=keyboard result=absent detail=\"no simple text input; the countdown alone decides\""
        );
    }

    let mut remaining_ms = MENU_TIMEOUT_MS;
    let mut shown_secs = secs_of(remaining_ms);
    let mut stopped = false;

    let decision = 'wait: loop {
        // 1. Every key the firmware has queued, one ReadKeyStroke at a time.
        //    A key stops the countdown for good; the arrows move the selection
        //    and Enter activates what is selected.
        if !con_in.is_null() {
            loop {
                let mut key = InputKey::default();
                // SAFETY: `con_in` is the firmware's EFI_SIMPLE_TEXT_INPUT_PROTOCOL
                // for ConIn, live until ExitBootServices (not called yet), and
                // `key` is a valid out-parameter for one EFI_INPUT_KEY.
                let status = unsafe { ((*con_in).read_key_stroke)(con_in, &mut key) };
                if is_error(status) {
                    // EFI_NOT_READY: nothing more queued.
                    break;
                }
                stopped = true;
                state.countdown = ember::Countdown::Stopped;
                let name = key_name(key);
                match name {
                    "up" | "down" => {
                        let previous = state.selected;
                        if name == "up" {
                            state.selected = if previous == 0 {
                                entries.len() - 1
                            } else {
                                previous - 1
                            };
                        } else {
                            state.selected = if previous + 1 >= entries.len() {
                                0
                            } else {
                                previous + 1
                            };
                        }
                        let _ = writeln!(
                            ser,
                            "[ARGUS-LOADER] stage=bootmenu event=key key={} scan=0x{:02x} unicode=0x{:04x} action=select previous={} selected={} countdown=stopped remaining_ms={}",
                            name, key.scan_code, key.unicode_char, previous, state.selected, remaining_ms
                        );
                        let _ = ember::update(fb, &state);
                    }
                    "enter" => {
                        let entry = &entries[state.selected];
                        let _ = writeln!(
                            ser,
                            "[ARGUS-LOADER] stage=bootmenu event=key key=enter scan=0x{:02x} unicode=0x{:04x} action=activate selected={} entry={} countdown=stopped remaining_ms={}",
                            key.scan_code, key.unicode_char, state.selected, entry.kind.name(), remaining_ms
                        );
                        break 'wait Decision {
                            kind: entry.kind,
                            via: "key",
                            index: state.selected as i32,
                            painted: true,
                        };
                    }
                    _ => {
                        let _ = writeln!(
                            ser,
                            "[ARGUS-LOADER] stage=bootmenu event=key key={} scan=0x{:02x} unicode=0x{:04x} action=stop selected={} countdown=stopped remaining_ms={}",
                            name, key.scan_code, key.unicode_char, state.selected, remaining_ms
                        );
                        let _ = ember::update(fb, &state);
                    }
                }
            }
        }

        // 2. The countdown: only while no key has stopped it. Each UEFI timer
        //    tick takes one tick off the remaining time.
        if !stopped {
            if timer_ok {
                let events = [timer];
                let mut index = 0usize;
                // SAFETY: `events` holds one live event; the firmware writes
                // the index of the signalled event into `index`.
                let waited = unsafe {
                    (bs.wait_for_event)(1, events.as_ptr(), &mut index as *mut usize)
                };
                if is_error(waited) {
                    // SAFETY: boot services are live; a stall only spends time.
                    let _ = unsafe { (bs.stall)(MENU_TICK_MS as usize * 1000) };
                }
            } else {
                // SAFETY: as above — the documented fallback when no event
                // timer can be created.
                let _ = unsafe { (bs.stall)(MENU_TICK_MS as usize * 1000) };
            }
            remaining_ms = remaining_ms.saturating_sub(MENU_TICK_MS);
            if remaining_ms == 0 {
                let entry = &entries[default_index];
                let _ = writeln!(
                    ser,
                    "[ARGUS-LOADER] stage=bootmenu event=hold result=timeout hold_ms={} action=launch_default entry={} selected={}",
                    MENU_TIMEOUT_MS,
                    entry.kind.name(),
                    default_index
                );
                break 'wait Decision {
                    kind: entry.kind,
                    via: "timeout",
                    index: default_index as i32,
                    painted: true,
                };
            }
            let secs = secs_of(remaining_ms);
            if secs != shown_secs {
                shown_secs = secs;
                state.countdown = ember::Countdown::Running(secs);
                let _ = ember::update(fb, &state);
                let _ = writeln!(
                    ser,
                    "[ARGUS-LOADER] stage=bootmenu event=countdown secs={} remaining_ms={}",
                    secs, remaining_ms
                );
            }
        } else {
            // The countdown is stopped: nothing here is timed any more and the
            // screen waits for the next key. Poll briefly rather than spin.
            // SAFETY: boot services are live; a stall only spends time.
            let _ = unsafe { (bs.stall)(10_000) };
        }
    };

    // The timer event is ours and boot services are still live: close it.
    if timer_ok {
        let _ = unsafe { (bs.close_event)(timer) };
    }

    // The boot log console entry gives the screen back to the log: redrawn
    // from the console's own history, exactly as the `log` path leaves it, and
    // the loader's later stage lines continue on it.
    let mut decision = decision;
    if decision.kind == EntryKind::BootLogConsole && decision.painted {
        screen::console_again();
        decision.painted = false;
    }
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=bootmenu event=entry name={} via={} selected={}",
        decision.kind.name(),
        decision.via,
        decision.index
    );
    decision
}

/// Which screen `\ARGUS\BOOTMENU.CFG` asks for — the EMBER menu when the file
/// is absent, unreadable or says none of the known words.
///
/// The file is read into a pool buffer and given straight back; only the words
/// are taken out of it. `log` wins over anything else if a file somehow
/// carries both, because the diagnostic path must never be the one that gets
/// overridden. `oxr` used to select the retired teal screen; it is accepted
/// and changes nothing now.
fn bootmenu_choice(
    bs: &BootServices,
    image_handle: Handle,
    ser: &mut Serial,
) -> MenuRequest {
    let Some(li_ptr) = get_loaded_image(bs, image_handle) else {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=bootmenu event=default reason=no_loaded_image theme=ember source=default"
        );
        return MenuRequest::default_ember();
    };
    // SAFETY: the firmware just returned a live EFI_LOADED_IMAGE_PROTOCOL for
    // our own image handle.
    let li = unsafe { &*li_ptr };
    let Some(sfs) = probe_sfs(bs, li.device_handle) else {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=bootmenu event=default reason=no_filesystem theme=ember source=default"
        );
        return MenuRequest::default_ember();
    };
    match security::read_file(bs, sfs, bootmenu::CFG_PATH, 32) {
        Ok((buf, len)) => {
            let mut choice = MenuChoice::Ember;
            let mut retired = false;
            if !buf.is_null() && len > 0 {
                // SAFETY: `read_file` returned a pool buffer holding `len`
                // initialised bytes, and nothing else has touched it.
                let bytes = unsafe { core::slice::from_raw_parts(buf, len) };
                if contains_word(bytes, LOG_WORD.as_bytes()) {
                    choice = MenuChoice::Log;
                } else if contains_word(bytes, RETIRED_TEAL_WORD.as_bytes()) {
                    retired = true;
                }
            }
            // Give the pool buffer back rather than holding it until
            // ExitBootServices.
            if !buf.is_null() {
                // SAFETY: `read_file` returned a buffer from `allocate_pool`,
                // and it is freed exactly once here.
                let _ = unsafe { (bs.free_pool)(buf) };
            }
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=bootmenu event=present path={} bytes={} theme={} source=config oxr_retired={}",
                bootmenu::CFG_PATH,
                len,
                choice.name(),
                retired as u8
            );
            MenuRequest { choice, source: "config" }
        }
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=bootmenu event=default path={} reason={} theme=ember source=default",
                bootmenu::CFG_PATH,
                reason
            );
            MenuRequest::default_ember()
        }
    }
}

/// Does `bytes` contain `word`, ignoring ASCII case?
fn contains_word(bytes: &[u8], word: &[u8]) -> bool {
    if word.is_empty() || bytes.len() < word.len() {
        return false;
    }
    bytes
        .windows(word.len())
        .any(|window| window.iter().zip(word).all(|(a, b)| a.to_ascii_lowercase() == *b))
}

// ---------------------------------------------------------------------------
// Initrd
// ---------------------------------------------------------------------------

struct Initrd {
    phys: u64,
    len: u64,
}

/// Read `INITRD.BIN` off the boot volume and place it in freshly allocated
/// pages, or report that there is none.
///
/// The pages are allocated *before* the kernel segments are copied so the
/// overlap check can run against the kernel's final target range while that
/// range is still untouched memory. If the firmware hands back pages that
/// would collide with the kernel, the initrd is refused rather than silently
/// corrupting the kernel image.
fn load_initrd(
    bs: &BootServices,
    volume: *mut SimpleFileSystem,
    image: &elf::KernelImage,
    loader_range: (u64, u64),
    reserved: &Reservations,
    ser: &mut Serial,
) -> Initrd {
    let absent = Initrd { phys: 0, len: 0 };

    let mut root: *mut File = null_mut();
    // SAFETY: `volume` is a protocol pointer the firmware returned and that we
    // already used successfully to read the kernel.
    let s = unsafe { ((*volume).open_volume)(volume, &mut root as *mut *mut File) };
    if is_error(s) || root.is_null() {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=initrd event=absent reason=open_volume_failed");
        return absent;
    }

    let mut wide = [0u16; 64];
    let mut n = 0usize;
    for unit in INITRD_PATH.encode_utf16() {
        if n + 1 >= wide.len() {
            let _ = writeln!(ser, "[ARGUS-LOADER] stage=initrd event=absent reason=path_too_long");
            return absent;
        }
        wide[n] = unit;
        n += 1;
    }
    wide[n] = 0;

    let mut file: *mut File = null_mut();
    // SAFETY: `root` is live, `wide` is a NUL-terminated UCS-2 path, and mode 0
    // with attributes 0 is the documented read-only open.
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
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd event=absent reason=not_on_volume path={}",
            INITRD_PATH
        );
        return absent;
    }

    // --- size ---
    let mut info_size: usize = 0;
    // SAFETY: documented two-call idiom; a null buffer returns the size.
    let s = unsafe { ((*file).get_info)(file, &FILE_INFO_GUID, &mut info_size, null_mut()) };
    if s != EFI_BUFFER_TOO_SMALL && is_error(s) {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=initrd event=absent reason=get_info_failed");
        return absent;
    }
    let mut info_buf: *mut u8 = null_mut();
    // SAFETY: allocating `info_size` bytes for the firmware to fill.
    let s = unsafe {
        (bs.allocate_pool)(efi::EFI_LOADER_DATA, info_size, &mut info_buf as *mut *mut u8)
    };
    if is_error(s) || info_buf.is_null() {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=initrd event=absent reason=allocate_info_buffer_failed");
        return absent;
    }
    // SAFETY: `info_buf` has `info_size` writable bytes.
    let s = unsafe { ((*file).get_info)(file, &FILE_INFO_GUID, &mut info_size, info_buf) };
    if is_error(s) {
        let _ = writeln!(ser, "[ARGUS-LOADER] stage=initrd event=absent reason=get_info_failed");
        return absent;
    }
    // SAFETY: EFI_FILE_INFO is at least 16 bytes and we checked the size.
    let file_size = unsafe { core::ptr::read_unaligned((info_buf as *const u64).add(1)) } as usize;
    // SAFETY: `info_buf` came from `allocate_pool`; we own it.
    unsafe { (bs.free_pool)(info_buf) };

    if file_size == 0 || file_size > MAX_INITRD_BYTES {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd event=absent reason=implausible_size bytes={}",
            file_size
        );
        return absent;
    }

    // --- pages ---
    let pages = file_size.div_ceil(4096);
    let mut phys: PhysAddr = 0;
    // SAFETY: `allocate_pages` writes the chosen address into `phys` and
    // returns an error status instead of failing silently.
    let s = unsafe {
        (bs.allocate_pages)(
            EFI_ALLOCATE_ANY_PAGES,
            efi::EFI_LOADER_DATA,
            pages,
            &mut phys as *mut PhysAddr,
        )
    };
    if is_error(s) || phys == 0 {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd event=absent reason=allocate_pages_failed status=0x{:x}",
            s
        );
        return absent;
    }

    let span = (pages * 4096) as u64;
    let end = phys + span;

    // --- the overlap check that makes this safe ---
    let kernel_hit = image.segments[..image.segment_count]
        .iter()
        .find(|seg| phys < seg.end() && seg.paddr < end);
    if let Some(seg) = kernel_hit {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd event=REFUSED reason=overlaps_kernel phys=0x{:x} len=0x{:x} segment_paddr=0x{:x}",
            phys, span, seg.paddr
        );
        // SAFETY: these are the pages we just allocated, and we are giving
        // them straight back.
        unsafe { (bs.free_pages)(phys, pages) };
        return absent;
    }
    if phys < loader_range.0 + loader_range.1 && loader_range.0 < end {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd event=REFUSED reason=overlaps_loader phys=0x{:x} len=0x{:x}",
            phys, span
        );
        // SAFETY: as above.
        unsafe { (bs.free_pages)(phys, pages) };
        return absent;
    }
    if let Some(kind) = reserved.overlaps(phys, span) {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd event=REFUSED reason=overlaps_reserved kind={} phys=0x{:x}",
            bootinfo::reservation_kind::name(kind),
            phys
        );
        // SAFETY: as above.
        unsafe { (bs.free_pages)(phys, pages) };
        return absent;
    }

    // --- read straight into the destination pages ---
    let mut to_read = file_size;
    // SAFETY: the pages are ours, `to_read` never exceeds `file_size` which is
    // the size we allocated rounded up, and the firmware writes at most that.
    let s = unsafe { ((*file).read)(file, &mut to_read as *mut usize, phys as *mut u8) };
    if is_error(s) || to_read != file_size {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=initrd event=absent reason=read_failed status=0x{:x} got={} want={}",
            s, to_read, file_size
        );
        // SAFETY: as above.
        unsafe { (bs.free_pages)(phys, pages) };
        return absent;
    }
    // SAFETY: `file` is a live protocol pointer we opened above.
    unsafe { ((*file).close)(file) };

    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=initrd event=loaded path={} phys=0x{:x} len=0x{:x} pages={}",
        INITRD_PATH, phys, file_size, pages
    );
    Initrd {
        phys,
        len: file_size as u64,
    }
}

// ---------------------------------------------------------------------------
// Kernel loading
// ---------------------------------------------------------------------------

/// Copy the validated segments into place.
fn copy_segments(file: &[u8], image: &elf::KernelImage, ser: &mut Serial) {
    for i in 0..image.segment_count {
        let seg = image.segments[i];
        let offset = image.file_offsets[i];

        // SAFETY: `validate` established that the source range
        // [offset, offset+filesz) lies inside `file`, that the destination
        // range [paddr, paddr+memsz) lies inside a usable firmware region, and
        // that the destination does not overlap the loader's own image. Both
        // ranges are therefore valid, and they cannot overlap each other
        // because the file buffer is pool memory, distinct from the kernel's
        // link-time region.
        unsafe {
            let dst = seg.paddr as *mut u8;
            if seg.filesz > 0 {
                core::ptr::copy_nonoverlapping(
                    file.as_ptr().add(offset as usize),
                    dst,
                    seg.filesz as usize,
                );
            }
            let tail = (seg.memsz - seg.filesz) as usize;
            if tail > 0 {
                core::ptr::write_bytes(dst.add(seg.filesz as usize), 0, tail);
            }
        }
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=elf-load segment={} result=COPIED dst=0x{:x} from_file=0x{:x} zero_filled=0x{:x}",
            i,
            seg.paddr,
            offset,
            seg.memsz - seg.filesz
        );
    }
}

/// `ExitBootServices`, retried with a fresh map key when the firmware says the
/// map changed underneath us (the normal case on real hardware, where timers
/// and DMA descriptors are still being retired).
fn exit_boot_services(
    bs: &BootServices,
    image_handle: Handle,
    map_key: &mut usize,
    ser: &mut Serial,
) -> Status {
    for attempt in 1..=4 {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=exit-boot-services event=attempt n={} map_key=0x{:x}",
            attempt, *map_key
        );
        // SAFETY: `image_handle` is our own handle and `map_key` is the key
        // returned by the most recent GetMemoryMap.
        let status = unsafe { (bs.exit_boot_services)(image_handle, *map_key) };
        if status == EFI_SUCCESS {
            return status;
        }
        // The map changed. Re-read it to get a current key. Note we do NOT
        // re-copy it into BootInfo: the kernel is already loaded, and the
        // first map is the one that described the memory we used.
        let mut size: usize = MEMMAP_BUFFER_SIZE;
        let mut buf: *mut u8 = null_mut();
        // SAFETY: as above — fresh buffer, valid out-parameters.
        unsafe {
            if is_error((bs.allocate_pool)(efi::EFI_LOADER_DATA, size, &mut buf)) {
                return status;
            }
            let mut desc_size = 0usize;
            let mut version = 0u32;
            let s = (bs.get_memory_map)(
                &mut size,
                buf as *mut MemoryDescriptor,
                map_key,
                &mut desc_size,
                &mut version,
            );
            if is_error(s) {
                return status;
            }
        }
    }
    // Fall through with the last error status.
    0x8000_0000_0000_0002 // EFI_INVALID_PARAMETER
}

/// Fetch `EFI_LOADED_IMAGE_PROTOCOL` for our own image handle.
fn get_loaded_image(bs: &BootServices, image_handle: Handle) -> Option<*mut LoadedImage> {
    let mut ptr: *mut c_void = null_mut();
    // SAFETY: `handle_protocol` writes a protocol pointer into `ptr` when it
    // succeeds; the GUID is a valid static describing the protocol we want.
    let status = unsafe {
        (bs.handle_protocol)(image_handle, &LOADED_IMAGE_PROTOCOL, &mut ptr as *mut *mut c_void)
    };
    if is_error(status) || ptr.is_null() {
        None
    } else {
        Some(ptr as *mut LoadedImage)
    }
}

/// Ask one handle whether it publishes a filesystem.
fn probe_sfs(bs: &BootServices, handle: Handle) -> Option<*mut SimpleFileSystem> {
    let mut p: *mut c_void = null_mut();
    // SAFETY: `handle` is a firmware handle; `handle_protocol` either writes a
    // valid protocol pointer into `p` or returns an error, and both are
    // checked before `p` is used.
    let s = unsafe {
        (bs.handle_protocol)(handle, &SIMPLE_FILE_SYSTEM_PROTOCOL, &mut p as *mut *mut c_void)
    };
    if is_error(s) || p.is_null() {
        None
    } else {
        Some(p as *mut SimpleFileSystem)
    }
}

/// Find the filesystem this loader was booted from.
///
/// Route order, most specific first, each logged so a failure names the route
/// that failed:
///
/// 1. `LoadedImage->DeviceHandle` + `OpenProtocol(SimpleFileSystem)` — the
///    canonical route from the UEFI specification, and the one OVMF takes.
/// 2. `LocateDevicePath` on `LoadedImage->FilePath` — some firmware resolves the
///    volume only this way.
/// 3. Every `SimpleFileSystem` handle in the system — the last resort, and the
///    only route that can pick the *wrong* volume, which is why it is last.
///
/// This used to also carry a hand-written block-level FAT reader as a fourth
/// route, for firmware that exposes no filesystem. That route is gone: slice 2a
/// must read and verify `\ARGUS\ARGUS.MF` before it loads anything, and a boot
/// with no filesystem cannot produce a manifest. Failing closed is the only
/// honest answer; `fat.rs` stays in the tree for the boot manager work.
fn find_boot_volume(
    bs: &BootServices,
    li: &LoadedImage,
    ser: &mut Serial,
) -> Option<*mut SimpleFileSystem> {
    // --- route 1 -----------------------------------------------------------
    let via_handle = probe_sfs(bs, li.device_handle);
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=volume event=probe route=loaded_image_device_handle handle=0x{:x} found={}",
        li.device_handle as usize,
        via_handle.is_some() as u8
    );
    if let Some(v) = via_handle {
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=volume event=found route=loaded_image_device_handle"
        );
        return Some(v);
    }

    // --- route 2 -----------------------------------------------------------
    if !li.file_path.is_null() {
        let mut dp: *mut c_void = li.file_path;
        let mut dev: Handle = null_mut();
        // SAFETY: `dp` is the firmware-owned device path of our own image;
        // `locate_device_path` only reads it and writes the matched handle.
        let s = unsafe { (bs.locate_device_path)(&SIMPLE_FILE_SYSTEM_PROTOCOL, &mut dp, &mut dev) };
        let found = if !is_error(s) && !dev.is_null() {
            probe_sfs(bs, dev)
        } else {
            None
        };
        let _ = writeln!(
            ser,
            "[ARGUS-LOADER] stage=volume event=probe route=locate_device_path status=0x{:x} found={}",
            s,
            found.is_some() as u8
        );
        if let Some(v) = found {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=volume event=found route=locate_device_path"
            );
            return Some(v);
        }
    }

    // --- route 3 -----------------------------------------------------------
    let mut count = 0usize;
    let mut buf: *mut Handle = null_mut();
    // SAFETY: `locate_handle_buffer` allocates the handle array with pool
    // memory and reports its length in `count`; we free it below.
    let s = unsafe {
        (bs.locate_handle_buffer)(
            EFI_LOCATE_BY_PROTOCOL,
            &SIMPLE_FILE_SYSTEM_PROTOCOL,
            null_mut(),
            &mut count,
            &mut buf,
        )
    };
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=volume event=probe route=locate_handle_buffer status=0x{:x} handles={}",
        s, count
    );
    if !is_error(s) && !buf.is_null() {
        for i in 0..count {
            // SAFETY: the firmware returned `count` handles in `buf`, so every
            // index below `count` is a valid, initialised `Handle`.
            let h = unsafe { *buf.add(i) };
            if let Some(v) = probe_sfs(bs, h) {
                // SAFETY: `buf` came from `locate_handle_buffer`.
                unsafe { (bs.free_pool)(buf as *mut u8) };
                let _ = writeln!(
                    ser,
                    "[ARGUS-LOADER] stage=volume event=found route=locate_handle_buffer index={}",
                    i
                );
                return Some(v);
            }
        }
        // SAFETY: `buf` was allocated by `locate_handle_buffer` from pool
        // memory; the caller owns it and must free it exactly once.
        unsafe { (bs.free_pool)(buf as *mut u8) };
    }

    let _ = writeln!(ser, "[ARGUS-LOADER] stage=volume event=absent routes_tried=3");
    None
}

// ---------------------------------------------------------------------------
// A/B slots: the pieces the boot flow above is built from
// ---------------------------------------------------------------------------

/// What the metadata says has to be committed once the slot has verified.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AbAction {
    /// Nothing to write.
    None,
    /// First boot: write W0 and make this slot STABLE.
    Bootstrap,
    /// Count an attempt (W2/W3/W4) and hand over the candidate.
    ConsumeAttempt,
    /// A stable boot: W9 — `seq+1` and a fresh handoff nonce, so the kernel
    /// always has something to confirm. The `u8` is the state the commit
    /// writes: the record's own state for T16, and `STABLE` for T9, the one
    /// transition that leaves a state instead of staying in it.
    StableBoot(u8),
}

/// The nonce this handoff armed, and the `seq` of the commit that carries it.
///
/// `None` means nothing was armed — the write failed, or the state had no
/// handoff to account for — and then `BootInfo.confirm.expected` is 0 and the
/// kernel writes no record (`spec/boot-confirm-v1.md` §3 step 2, §5 "Dacă W9
/// eșuează").
#[derive(Clone, Copy)]
struct Armed {
    seq: u64,
    nonce: u64,
}

/// A slot that has passed every check, with the kernel already in memory.
struct Loaded {
    manifest: Manifest,
    kernel_buf: *mut u8,
    kernel_len: usize,
    image: elf::KernelImage,
    boot_state: security::BootState,
}

/// Verify one slot end to end and load its kernel.
///
/// This is the same chain as before slice 3 — manifest, floor, config, kernel
/// digest, ELF — with the slot as a parameter instead of a constant. On failure
/// it returns the refusal code and leaves the decision to the caller, which is
/// what lets a broken candidate fall back to the stable slot instead of
/// stopping the machine.
fn verify_and_load(
    bs: &BootServices,
    volume: *mut SimpleFileSystem,
    slot: u8,
    regions: &[MemoryRegion],
    loader_range: (u64, u64),
    pending_floor: u64,
    revocations: &argus_security::keyrev::RevocationSet,
    reserved: &mut Reservations,
    ser: &mut Serial,
) -> Result<Loaded, &'static str> {
    let manifest = match security::enforce_manifest(bs, volume, slot, ser) {
        Ok(m) => m,
        Err(r) => return Err(r.code),
    };

    let boot_state = match security::enforce_rollback(bs, volume, &manifest, pending_floor, ser) {
        Ok(s) => s,
        Err(r) => return Err(r.code),
    };

    // Between the floor check and the kernel read (§6): a manifest signed with
    // a key revoked at this floor is refused before a byte of the kernel is
    // read. No partial application: an invalid list never reaches here.
    if let Err(r) = security::enforce_keyrev(&manifest, "slot", &boot_state, revocations, ser) {
        return Err(r.code);
    }

    if let Err(r) = security::verify_config(bs, volume, &manifest, ser) {
        return Err(r.code);
    }

    let path = security::kernel_path(slot);
    let (kernel_buf, kernel_len) = match security::read_file(bs, volume, path, MAX_KERNEL_BYTES) {
        Ok(v) => v,
        Err(reason) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=kernel-read result=REFUSED code=E_KERNEL_UNREADABLE detail=\"cannot read the kernel\" path={} reason={}",
                path, reason
            );
            return Err("E_KERNEL_UNREADABLE");
        }
    };
    let _ = writeln!(
        ser,
        "[ARGUS-LOADER] stage=kernel-read event=ok path={} bytes={} buffer=0x{:x}",
        path, kernel_len, kernel_buf as usize
    );
    reserved.add(
        kernel_buf as usize,
        kernel_len,
        bootinfo::reservation_kind::KERNEL_FILE_BUFFER,
        ser,
    );

    // SAFETY: `kernel_buf` holds `kernel_len` initialised bytes read from the
    // file above; building a slice over exactly that range is sound.
    let file = unsafe { core::slice::from_raw_parts(kernel_buf, kernel_len) };

    if let Err(r) = security::verify_kernel(&manifest, file, ser) {
        return Err(r.code);
    }

    let image = match elf::validate(file, regions, loader_range) {
        Ok(img) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=elf-validate result=ACCEPT entry=0x{:x} segments={} phnum={} image_bytes={}",
                img.entry, img.segment_count, img.phnum, img.image_bytes
            );
            on_screen!(
                "ELF validation",
                "{} PT_LOAD segments, entry 0x{:x}",
                img.segment_count,
                img.entry
            );
            img
        }
        Err(e) => {
            let _ = writeln!(
                ser,
                "[ARGUS-LOADER] stage=elf-validate result=REJECT code={} detail=\"{}\"",
                e.code(),
                e.detail()
            );
            return Err(e.code());
        }
    };

    Ok(Loaded {
        manifest,
        kernel_buf,
        kernel_len,
        image,
        boot_state,
    })
}

/// Perform the metadata commit the state machine asked for.
///
/// Every write here is the six-step commit of §4.2, and every one of them is
/// announced on port `0xF4` first, which is what the power-cut matrix cuts at.
fn commit_ab_action(
    bs: &BootServices,
    volume: *mut SimpleFileSystem,
    meta: Option<abmeta::ReadResult>,
    action: AbAction,
    manifest: &Manifest,
    confirmed: bool,
    ser: &mut Serial,
) -> Option<Armed> {
    // §2: a fresh nonce at every handoff. Uniqueness comes from `seq_next`;
    // `rdtsc` is there because after T15 `epoch` returns to 1, so a nonce
    // deterministic in `(epoch, seq)` would repeat across the machine's lives
    // and an old confirmation could match. Bit 63 is the one-bit "the previous
    // boot did not confirm" counter `E_AB_STABLE_FAILING` needs.
    let arm = |epoch: u64, seq_next: u64, prev_unconfirmed: bool| Armed {
        seq: seq_next,
        nonce: argus_security::confirm::boot_nonce(
            epoch,
            seq_next,
            read_tsc(),
            prev_unconfirmed,
        ),
    };

    match action {
        AbAction::None => None,
        AbAction::Bootstrap => {
            let mut rec = ab::bootstrap_record(
                manifest.slot,
                manifest.security_version,
                manifest.slot_generation,
                manifest.manifest_version,
                manifest.kernel_digest,
            );
            // A bootstrap is a handoff like any other: it arms the nonce the
            // kernel's confirmation will echo, so the very next boot has
            // something to match.
            let armed = arm(rec.epoch, rec.seq, false);
            rec.boot_nonce = armed.nonce;
            match ab::bootstrap(bs, volume, &rec, ser) {
                Ok(()) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=state event=transition from=FACTORY to=STABLE trigger=bootstrap slot={} seq={}",
                        security::slot_name(manifest.slot),
                        rec.seq
                    );
                    ab::mark(STEP_LOGGED | ab::STEP_W0_A);
                    Some(armed)
                }
                Err(code) => {
                    // The slot itself is verified, so the boot continues; what
                    // is lost is only the record of it, and the next boot
                    // bootstraps again from the same signed manifests.
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=meta event=bootstrap_failed code={} detail=\"booting the verified slot anyway; the next boot will bootstrap again\"",
                        code
                    );
                    None
                }
            }
        }
        AbAction::ConsumeAttempt => {
            let r = match meta {
                Some(r) => r,
                None => return None,
            };
            let attempt = match abmeta::next_attempt(&r.meta) {
                Ok(a) => a,
                Err(code) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=attempt event=refused code={} state={}",
                        code,
                        abmeta::state::name(r.meta.state)
                    );
                    return None;
                }
            };
            let mut next = r.meta;
            next.seq = r.meta.seq.wrapping_add(1);
            // Fresh per boot, written durably in the same commit that counts
            // the attempt, and the value a kernel confirmation has to echo.
            let armed = arm(
                next.epoch,
                next.seq,
                r.meta.boot_nonce != 0 && !confirmed,
            );
            next.boot_nonce = armed.nonce;
            next.attempts_used = attempt;
            next.state = abmeta::state::CANDIDATE_TRYING;
            let step = match attempt {
                1 => Step::W2,
                2 => Step::W3,
                _ => Step::W4,
            };
            match ab::commit(bs, volume, &r, &next, step, ser) {
                Ok(_) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=attempt event=consumed slot={} attempts_used={} of={} nonce={:016x}",
                        security::slot_name(next.candidate_slot),
                        next.attempts_used,
                        abmeta::MAX_ATTEMPTS,
                        next.boot_nonce
                    );
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=state event=transition from={} to=CANDIDATE_TRYING trigger=attempt step={} seq={}",
                        abmeta::state::name(r.meta.state),
                        step.name(),
                        next.seq
                    );
                    ab::mark(STEP_LOGGED | ab::marker_for(step));
                    Some(armed)
                }
                Err(code) => {
                    // §6.2: an attempt is counted if and only if the handoff
                    // happened. The commit did not land, so the count did not
                    // move — and handing over now would be a boot nobody
                    // counted. Stop instead.
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=attempt event=not_counted code={} detail=\"the attempt could not be written durably, so the candidate is not handed over\"",
                        code
                    );
                    let _ = writeln!(
                        ser,
                        "[ARGUS-LOADER] stage=handoff result=REFUSED reason=attempt_commit_failed code={}",
                        code
                    );
                    screen::refusal(code);
                    halt();
                }
            }
        }
        AbAction::StableBoot(to) => {
            // T16 (W9): `seq+1` and a fresh nonce, every stable boot. This is
            // the write that gives the kernel something to confirm, and the
            // commit that makes the *previous* confirmation stale — which is
            // why accepting one never needs a second write to consume it.
            //
            // Bit 63 records whether the previous boot's nonce was confirmed by
            // a kernel this time. A power cut between W9 and the handoff leaves
            // an unconsumed nonce, which is one honest non-confirmation; that
            // is why `E_AB_STABLE_FAILING` asks for two in a row.
            let r = match meta {
                Some(r) => r,
                None => return None,
            };
            let mut next = r.meta;
            next.seq = r.meta.seq.wrapping_add(1);
            // T16 keeps the state; T9 is the one transition that leaves it, and
            // `abmeta::transition` is what decided `to`. Nothing else may move
            // the state here.
            next.state = to;
            let armed = arm(
                next.epoch,
                next.seq,
                r.meta.boot_nonce != 0 && !confirmed,
            );
            next.boot_nonce = armed.nonce;
            match ab::commit(bs, volume, &r, &next, Step::W9, ser) {
                Ok(_) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=state event=transition from={} to={} trigger=stable_boot step=W9 seq={} nonce=0x{:016x} prev_confirmed={}",
                        abmeta::state::name(r.meta.state),
                        abmeta::state::name(next.state),
                        next.seq,
                        next.boot_nonce,
                        confirmed as u8
                    );
                    ab::mark(STEP_LOGGED | ab::STEP_W9);
                    Some(armed)
                }
                Err(code) => {
                    // §5: the boot continues. Refusing a verified image because
                    // a metadata write failed would be worse than the missing
                    // record; the next boot sees an old nonce with no match and
                    // counts one non-confirmation, honestly.
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=confirm event=nonce_not_armed code={} detail=\"the boot continues; the kernel is told to write nothing\"",
                        code
                    );
                    None
                }
            }
        }
    }
}

/// T8/T11: the candidate is removed and the record moves to ROLLBACK.
fn rollback_commit(
    bs: &BootServices,
    volume: *mut SimpleFileSystem,
    r: &abmeta::ReadResult,
    ser: &mut Serial,
) -> Result<abmeta::ReadResult, &'static str> {
    let mut next = r.meta;
    next.seq = r.meta.seq.wrapping_add(1);
    next.state = abmeta::state::ROLLBACK;
    if next.candidate_slot != abmeta::NO_SLOT && next.candidate_slot < 2 {
        next.slots[next.candidate_slot as usize] = abmeta::SlotEntry::ZERO;
    }
    next.candidate_slot = abmeta::NO_SLOT;
    next.attempts_used = 0;
    next.boot_nonce = 0;
    ab::commit(bs, volume, r, &next, Step::W5, ser)
}

/// What a matched confirmation did to the record.
enum ConfirmOutcome {
    /// The state had nothing to promote. The match is a fact about the last
    /// handoff, not a transition.
    Ignored,
    /// T5 + T6: the candidate is the default slot now and its
    /// `security_version` is journalled in `pending_floor`. W6 is on the medium.
    Promoted(abmeta::ReadResult),
    /// T9: the record leaves ROLLBACK. §5 gives that transition no write of its
    /// own, so the state is carried out and the stable-boot commit that follows
    /// is what makes it durable.
    LeftRollback(u8),
}

/// Consume a matched confirmation: promote the candidate (T5, T6/W6) or leave a
/// rollback (T9).
///
/// `confirmed` comes from `security::match_confirm`, which has already compared
/// all eight fields; this only decides what the match *means* to the state
/// machine, and every state and step it uses comes from `abmeta::transition`.
fn consume_confirm(
    bs: &BootServices,
    volume: *mut SimpleFileSystem,
    meta: Option<abmeta::ReadResult>,
    manifest: &Manifest,
    ser: &mut Serial,
) -> Result<ConfirmOutcome, &'static str> {
    let r = match meta {
        Some(r) => r,
        None => return Ok(ConfirmOutcome::Ignored),
    };
    match r.meta.state {
        abmeta::state::CANDIDATE_TRYING | abmeta::state::CANDIDATE_CONFIRMED => {
            // The match is evidence for the slot it was written about and no
            // other. `match_confirm` compared it against the manifest of the
            // slot this boot loaded, so a different candidate here would be a
            // record that says two things at once: refuse to act on it.
            if r.meta.candidate_slot != manifest.slot {
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=promote event=refused code=E_AB_STATE detail=\"the confirmation is for slot {}, the candidate is slot {}\"",
                    security::slot_name(manifest.slot),
                    security::slot_name(r.meta.candidate_slot)
                );
                return Ok(ConfirmOutcome::Ignored);
            }
            let (next, step) = promote_record(&r)?;
            let committed = ab::commit(bs, volume, &r, &next, step, ser)?;
            log_promote(ser, &r, &next);
            ab::mark(STEP_LOGGED | ab::STEP_W6);
            Ok(ConfirmOutcome::Promoted(committed))
        }
        abmeta::state::ROLLBACK => {
            // T9: the rollback boot's own kernel confirmed the stable slot, so
            // the rollback is over. It is decided in RAM here — §5 gives T9
            // `step: None` — and the W9 commit below writes the state.
            let t = abmeta::transition(r.meta.state, abmeta::Trigger::RollbackConfirm)?;
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=state event=transition from=ROLLBACK to={} trigger=confirm step=W9 detail=\"the stable slot confirmed; the stable-boot commit writes it\"",
                abmeta::state::name(t.to)
            );
            Ok(ConfirmOutcome::LeftRollback(t.to))
        }
        _ => Ok(ConfirmOutcome::Ignored),
    }
}

/// T5 then T6 applied to a record: the one copy of the promotion.
///
/// The state and the write step both come from `abmeta::transition`, so §5's
/// table has exactly one copy and a promotion cannot be invented by a caller.
fn promote_record(r: &abmeta::ReadResult) -> Result<(abmeta::Meta, abmeta::Step), &'static str> {
    let c = r.meta.candidate_slot;
    if c == abmeta::NO_SLOT || c >= 2 {
        return Err("E_AB_STATE");
    }
    // T5 is decided in RAM and writes nothing; T6 is the durable one.
    let mut from = r.meta.state;
    if from == abmeta::state::CANDIDATE_TRYING {
        from = abmeta::transition(from, abmeta::Trigger::ConfirmMatch)?.to;
    }
    let t = abmeta::transition(from, abmeta::Trigger::ConfirmMatch)?;
    let step = t.step.ok_or("E_AB_STATE")?;

    let mut next = r.meta;
    next.seq = r.meta.seq.wrapping_add(1);
    next.state = t.to;
    next.slots[c as usize].state = abmeta::slot_state::STABLE;
    next.default_slot = c;
    next.last_good_slot = c;
    next.candidate_slot = abmeta::NO_SLOT;
    next.attempts_used = 0;
    next.boot_nonce = 0;
    // §8: the journal. The floor file is raised from this on the next boot, so
    // a power cut between the promotion and the raise loses nothing, and the
    // boot in between already enforces it (`max(floor_file, pending_floor)`).
    next.pending_floor = r.meta.slots[c as usize].security_version;
    Ok((next, step))
}

/// The one `stage=promote event=ok` line, whichever path promoted.
fn log_promote(ser: &mut Serial, r: &abmeta::ReadResult, next: &abmeta::Meta) {
    let _ = writeln!(
        ser,
        "[ARGUS-AB] stage=promote event=ok from={} to={} security_version={} pending_floor={} seq={}",
        security::slot_name(r.meta.default_slot),
        security::slot_name(next.default_slot),
        next.slots[next.default_slot as usize].security_version,
        next.pending_floor,
        next.seq
    );
}

/// §8: raise the floor from `pending_floor`, then clear the journal (W7, W8).
///
/// The promotion wrote `pending_floor` *before* touching the floor, so this is
/// the step that makes a power cut between the two recoverable: the next boot
/// finds the journal entry and raises the floor from it.
fn floor_pending_step(
    bs: &BootServices,
    volume: *mut SimpleFileSystem,
    meta: Option<abmeta::ReadResult>,
    floor_now: u64,
    ser: &mut Serial,
) -> u64 {
    let r = match meta {
        Some(r) => r,
        None => return floor_now,
    };
    let pending = r.meta.pending_floor;
    if pending == 0 {
        return floor_now;
    }

    // What shape is the floor file in? A cut between its two copies is
    // visible here, and it is worth a line of its own.
    //
    // Copy numbering, here and in `tests/ab-meta.py`: copy 1 is offset 0,
    // copy 2 is offset `COPY_STRIDE` (0x800). `write_two_copy_marked` writes
    // copy 2 first and flushes it, so a cut at the W7a marker leaves copy 2
    // new and copy 1 still at its previous value.
    let mut floor_now = floor_now;
    // Which copy the floor being raised *from* came out of: the valid one with
    // the highest sequence, exactly the choice `floor::parse_floor_file` makes.
    // 0 means no copy was readable - the file is absent, nothing to raise from.
    let mut source_copy = 0u8;
    if let Ok((buf, len)) = security::read_file(bs, volume, security::FLOOR_PATH, 64 * 1024) {
        // SAFETY: pool buffer of `len` initialised bytes.
        let bytes = unsafe { core::slice::from_raw_parts(buf, len) };
        if bytes.len() >= floor::COPY_STRIDE * 2 {
            let c1 = floor::parse_floor_copy(&bytes[..floor::COPY_STRIDE]);
            let c2 = floor::parse_floor_copy(&bytes[floor::COPY_STRIDE..floor::COPY_STRIDE * 2]);
            // The copy the reader would take, for the `event=raised` line below.
            source_copy = match (c1, c2) {
                (Some(a), Some(b)) => {
                    if b.seq > a.seq {
                        2
                    } else {
                        1
                    }
                }
                (Some(_), None) => 1,
                (None, Some(_)) => 2,
                (None, None) => 0,
            };
            match (c1, c2) {
                (Some(a), Some(b)) if a.floor != b.floor => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=floor event=pending retry=1 detail=\"floor copy 2 written, copy 1 not\" copy1={} copy2={}",
                        a.floor, b.floor
                    );
                }
                (Some(a), None) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=floor event=pending retry=1 detail=\"floor copy 2 torn, copy 1 used\" copy1={}",
                        a.floor
                    );
                }
                (None, Some(b)) => {
                    let _ = writeln!(
                        ser,
                        "[ARGUS-AB] stage=floor event=pending retry=1 detail=\"floor copy 1 torn, copy 2 used\" copy2={}",
                        b.floor
                    );
                }
                _ => {}
            }
        }
    }

    if pending > floor_now {
        let raised = floor::FloorRecord {
            seq: r.meta.seq as u32,
            floor: pending,
        };
        let bytes = floor::encode_floor_file(&raised);
        match security::write_two_copy_marked(
            bs,
            volume,
            security::FLOOR_PATH,
            &bytes,
            ab::STEP_W7A,
            ab::STEP_W7B,
        ) {
            Ok(()) => {
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=floor event=raised from={} to={} trigger=pending_floor copy={}",
                    floor_now, pending, source_copy
                );
                floor_now = pending;
            }
            Err(reason) => {
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=floor event=write_failed from={} to={} reason={} detail=\"pending_floor stays set, the next boot retries\"",
                    floor_now, pending, reason
                );
                return floor_now;
            }
        }
    } else {
        // The journal says the floor was already raised, but the file may hold
        // one copy raised and one stale (a cut between the two copies at W7a).
        // Clearing pending now would drop the redundancy: if the raised copy
        // later tears, `select` falls back to the stale floor and a downgrade
        // is allowed with nothing in the journal. Rewrite both copies with the
        // floor the journal already enforces before the journal entry goes.
        let settled = floor::FloorRecord {
            seq: r.meta.seq as u32,
            floor: floor_now,
        };
        let bytes = floor::encode_floor_file(&settled);
        match security::write_two_copy_file(bs, volume, security::FLOOR_PATH, &bytes) {
            Ok(()) => {
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=floor event=already_raised floor={} pending={} detail=\"clearing pending\"",
                    floor_now, pending
                );
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=floor event=settled floor={} copies=2 seq={}",
                    floor_now, settled.seq
                );
            }
            Err(reason) => {
                let _ = writeln!(
                    ser,
                    "[ARGUS-AB] stage=floor event=write_failed from={} to={} reason={} detail=\"pending_floor stays set, the next boot retries\"",
                    floor_now, floor_now, reason
                );
                return floor_now;
            }
        }
    }

    // W8: the journal entry can go only now that the floor is durable.
    let mut next = r.meta;
    next.seq = r.meta.seq.wrapping_add(1);
    next.pending_floor = 0;
    match ab::commit(bs, volume, &r, &next, Step::W8, ser) {
        Ok(_) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=floor event=pending_cleared seq={} floor={}",
                next.seq, floor_now
            );
            ab::mark(STEP_LOGGED | ab::STEP_W8);
        }
        Err(code) => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=floor event=pending_clear_failed code={} detail=\"pending_floor stays set, the next boot retries\"",
                code
            );
        }
    }
    floor_now
}

// ---------------------------------------------------------------------------
// Test hook for the power-cut matrix (`--cfg argus_test_ab_commit`)
// ---------------------------------------------------------------------------
//
// The triggers for W1 (a verified install) and W6 (a kernel confirmation) are
// not implemented in this half of slice 3. Their *writes* are, and the matrix
// is about the writes: a power cut at each one must leave the metadata
// readable. So a test build can be told to perform one of those commits, from
// `\ARGUS\ABTEST.CFG` on the ESP. The hook is compiled out of every normal
// build and is inert when the file is absent, which is how the *next* boot of
// each matrix row runs the same binary with no hook at all.

/// Marker meaning "this step's commit is durable and its line is on the wire".
/// A harness that cuts here has proven the commit, not interrupted it.
const STEP_LOGGED: u8 = 0x60;

/// `\ARGUS\ABTEST.CFG`, read only by the hook build.
#[cfg(argus_test_ab_commit)]
const ABTEST_PATH: &str = "\\ARGUS\\ABTEST.CFG";

/// Which step the harness asked for, if any.
#[cfg(argus_test_ab_commit)]
fn test_ab_step(
    bs: &BootServices,
    volume: *mut SimpleFileSystem,
    ser: &mut Serial,
) -> Option<Step> {
    let (buf, len) = security::read_file(bs, volume, ABTEST_PATH, 4096).ok()?;
    // SAFETY: pool buffer of `len` initialised bytes.
    let bytes = unsafe { core::slice::from_raw_parts(buf, len) };
    let text = core::str::from_utf8(bytes).unwrap_or("");
    if text.contains("retry") {
        let _ = writeln!(
            ser,
            "[ARGUS-AB] stage=promote event=retry detail=\"promotion re-derived from the state on media, re-committing\""
        );
    }
    let step = if text.contains("W1") {
        Step::W1
    } else if text.contains("W6") {
        Step::W6
    } else if text.contains("W8") {
        Step::W8
    } else {
        return None;
    };
    let _ = writeln!(
        ser,
        "[ARGUS-AB] stage=hook event=armed step={} path={} detail=\"TEST BUILD: forcing one commit\"",
        step.name(),
        ABTEST_PATH
    );
    Some(step)
}

/// Perform the forced commit and return the record as it now stands.
#[cfg(argus_test_ab_commit)]
fn test_ab_commit(
    bs: &BootServices,
    volume: *mut SimpleFileSystem,
    r: &abmeta::ReadResult,
    step: Step,
    ser: &mut Serial,
) -> Result<abmeta::ReadResult, &'static str> {
    let mut next = r.meta;
    match step {
        Step::W1 => {
            // T3/W1: the inactive slot becomes the candidate.
            let inactive = if r.meta.default_slot == 0 { 1 } else { 0 };
            next.seq = r.meta.seq.wrapping_add(1);
            next.state = abmeta::state::CANDIDATE_READY;
            next.candidate_slot = inactive;
            next.attempts_used = 0;
            next.boot_nonce = 0;
            next.slots[inactive as usize] = abmeta::SlotEntry::filled(
                inactive,
                abmeta::slot_state::CANDIDATE,
                r.meta.slots[inactive as usize].security_version.max(1),
                r.meta.slots[inactive as usize].slot_generation,
                r.meta.slots[inactive as usize].manifest_version,
                r.meta.slots[inactive as usize].kernel_digest,
            );
        }
        Step::W6 => {
            // T5/T6: promotion of the candidate. The hook only decides *when*
            // the commit happens; the record it writes is the one the real
            // confirmation path writes, from the same function.
            let (promoted, _step) = promote_record(r)?;
            next = promoted;
        }
        Step::W8 => {
            // W8: clear the pending floor after the floor is durable.
            next.seq = r.meta.seq.wrapping_add(1);
            next.pending_floor = 0;
        }
        _ => return Err("E_AB_STATE"),
    }
    let committed = ab::commit(bs, volume, r, &next, step, ser)?;
    match step {
        Step::W6 => {
            log_promote(ser, r, &next);
            ab::mark(STEP_LOGGED | ab::STEP_W6);
        }
        Step::W1 => {
            let _ = writeln!(
                ser,
                "[ARGUS-AB] stage=install event=candidate slot={} state={} attempts_used={} seq={}",
                security::slot_name(next.candidate_slot),
                abmeta::state::name(next.state),
                next.attempts_used,
                next.seq
            );
            ab::mark(STEP_LOGGED | ab::STEP_W1);
        }
        _ => {}
    }
    Ok(committed)
}

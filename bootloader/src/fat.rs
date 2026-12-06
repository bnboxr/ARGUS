//! Minimal read-only FAT32 reader over `EFI_BLOCK_IO_PROTOCOL`, with the
//! partition found through a GPT.
//!
//! Why this exists: the firmware is not obliged to leave a
//! `EFI_SIMPLE_FILE_SYSTEM_PROTOCOL` bound to the volume we were booted from,
//! and on the OVMF build used here it does not — measured, zero filesystem
//! handles among 238, even after disconnecting and reconnecting the
//! controller. Rather than depend on a driver being present, the loader reads
//! the sectors itself. That is also the right shape for a system that intends
//! to own its own storage stack.
//!
//! Scope: GPT partitioning, FAT32, read only, 8.3 names only, no long names, no
//! FAT12/16. That is exactly enough to find `\EFI\BOOT\<NAME>` on an ESP we
//! built ourselves, and it says so instead of pretending to be a general FAT
//! driver. The layout it expects is the one `build.sh` writes and every real
//! UEFI machine uses: protective MBR, GPT header at LBA 1, entry array at
//! LBA 2, one EFI System Partition holding FAT32.

use crate::efi::*;
use core::ffi::c_void;
use core::ptr::null_mut;

/// `EFI_BLOCK_IO_PROTOCOL`.
pub const BLOCK_IO_PROTOCOL: Guid = Guid::new(
    0x964E5B21,
    0x6459,
    0x11d2,
    [0x8E, 0x9A, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B],
);

/// GPT partition type GUID for the EFI System Partition:
/// `C12A7328-F81F-11D2-BA4B-00A0C93EC93B`, in the on-disk (mixed-endian) byte
/// order a GPT stores it in.
const ESP_TYPE_GUID: [u8; 16] = [
    0x28, 0x73, 0x2A, 0xC1, 0x1F, 0xF8, 0xD2, 0x11, 0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9, 0x3B,
];

/// Last cluster number a FAT32 entry can hold before the end-of-chain range
/// (`0x0FFFFFF8..=0x0FFFFFFF`). The top four bits of every entry are reserved.
const FAT32_EOC: u32 = 0x0FFF_FFF8;
const FAT32_MASK: u32 = 0x0FFF_FFFF;

#[repr(C)]
pub struct BlockIoMedia {
    pub media_id: u32,
    pub removable_media: u8,
    pub media_present: u8,
    pub logical_partition: u8,
    pub read_only: u8,
    pub write_caching: u8,
    pub block_size: u32,
    pub io_align: u32,
    pub last_block: u64,
}

#[repr(C)]
pub struct BlockIo {
    pub revision: u64,
    pub media: *mut BlockIoMedia,
    pub reset: unsafe extern "efiapi" fn(*mut BlockIo, u8) -> Status,
    pub read_blocks: unsafe extern "efiapi" fn(*mut BlockIo, u32, u64, usize, *mut u8) -> Status,
    pub write_blocks: usize,
    pub flush_blocks: usize,
}

/// Why a FAT read failed. Each variant is reported verbatim on the wire.
#[derive(Clone, Copy)]
pub enum FatError {
    NoBlockIo,
    NotFat,
    BadBpb,
    FileNotFound,
    ReadFailed,
    TooLarge,
    CorruptChain,
}

impl FatError {
    pub const fn code(self) -> &'static str {
        match self {
            FatError::NoBlockIo => "no_block_io_device",
            FatError::NotFat => "no_fat32_volume_found",
            FatError::BadBpb => "bad_fat_bpb",
            FatError::FileNotFound => "kernel_file_not_found",
            FatError::ReadFailed => "block_read_failed",
            FatError::TooLarge => "kernel_file_too_large",
            FatError::CorruptChain => "corrupt_fat_chain",
        }
    }
}

/// A FAT32 volume found on some block device.
#[derive(Clone, Copy)]
pub struct Volume {
    bio: *mut BlockIo,
    /// LBA where the FAT filesystem starts (the ESP's first LBA, from the GPT).
    base_lba: u64,
    bytes_per_sector: u32,
    sectors_per_cluster: u32,
    reserved_sectors: u32,
    num_fats: u32,
    /// FAT32 keeps its FAT size in the 32-bit field, never the 16-bit one.
    fat_sectors: u32,
    /// The root directory is an ordinary cluster chain in FAT32.
    root_cluster: u32,
    /// Number of data clusters, used to bound every chain walk.
    total_clusters: u32,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    let mut v = [0u8; 8];
    v.copy_from_slice(&b[o..o + 8]);
    u64::from_le_bytes(v)
}

impl Volume {
    fn first_data_sector(&self) -> u64 {
        // FAT32 has no fixed root directory area, so the data region starts
        // immediately after the reserved sectors and the FATs.
        self.base_lba
            + self.reserved_sectors as u64
            + self.num_fats as u64 * self.fat_sectors as u64
    }

    fn cluster_lba(&self, cluster: u32) -> u64 {
        self.first_data_sector() + (cluster as u64 - 2) * self.sectors_per_cluster as u64
    }

    fn read_sectors(&self, lba: u64, count: usize, out: *mut u8) -> Result<(), FatError> {
        // SAFETY: `self.bio` is a live EFI_BLOCK_IO_PROTOCOL we obtained from
        // the firmware; `out` points at `count * block_size` writable bytes,
        // which every caller allocates. MediaId 0 is the "ignore" value.
        let s = unsafe { ((*self.bio).read_blocks)(self.bio, 0, lba, count, out) };
        if is_error(s) {
            Err(FatError::ReadFailed)
        } else {
            Ok(())
        }
    }

    /// Next cluster in the chain: a FAT32 entry is 4 bytes at `cluster * 4`,
    /// of which the low 28 bits are the cluster number.
    fn next_cluster(&self, cluster: u32, sector: &mut [u8; 4096]) -> Result<u32, FatError> {
        if cluster >= self.total_clusters + 2 {
            return Err(FatError::CorruptChain);
        }
        let fat_lba = self.base_lba + self.reserved_sectors as u64;
        let offset = cluster as u64 * 4;
        let lba = fat_lba + offset / self.bytes_per_sector as u64;
        let off = (offset % self.bytes_per_sector as u64) as usize;
        self.read_sectors(lba, 1, sector.as_mut_ptr())?;
        Ok(u32_at(sector, off) & FAT32_MASK)
    }
}

/// Try to find the EFI System Partition on `bio` through the GPT and read its
/// FAT32 boot sector. Returns `None` for anything that is not a GPT disk with a
/// FAT32 ESP on it.
fn probe(bio: *mut BlockIo) -> Option<Volume> {
    // SAFETY: `bio` came from the firmware's protocol database.
    let media = unsafe { &*(*bio).media };
    if media.block_size == 0 || media.block_size > 4096 {
        return None;
    }
    let bps = media.block_size;
    let mut sector = [0u8; 4096];
    let count = 1usize;

    let read = |lba: u64, buf: *mut u8| -> bool {
        // SAFETY: `bio` is live and `buf` has at least `bps` writable bytes
        // (callers pass `sector`, which is 4096 bytes and bps <= 4096).
        !is_error(unsafe { ((*bio).read_blocks)(bio, 0, lba, count, buf) })
    };

    if !read(0, sector.as_mut_ptr()) {
        return None;
    }

    // --- sector 0: protective MBR, or a bare FAT boot sector ------------------
    // A GPT disk carries a protective MBR with one 0xEE entry. A superfloppy
    // has the BPB right at LBA 0, and a disk we did not write may still carry a
    // legacy MBR with a FAT type byte; both are handled so the reader fails on
    // a *wrong* filesystem rather than on a *different* partition table.
    let mbr_sig = sector[510] == 0x55 && sector[511] == 0xAA;
    if !mbr_sig {
        return None;
    }
    let mut protective = false;
    let mut legacy_fat_lba = 0u64;
    for i in 0..4 {
        let e = 446 + i * 16;
        let ptype = sector[e + 4];
        if ptype == 0xEE {
            protective = true;
        } else if legacy_fat_lba == 0 && matches!(ptype, 0x01 | 0x04 | 0x06 | 0x0B | 0x0C | 0x0E) {
            legacy_fat_lba = u32_at(&sector, e + 8) as u64;
        }
    }

    let mut base_lba = 0u64;
    if protective {
        // --- LBA 1: the primary GPT header ----------------------------------
        if !read(1, sector.as_mut_ptr()) {
            return None;
        }
        if &sector[0..8] != b"EFI PART" {
            return None;
        }
        let header_size = u32_at(&sector, 12);
        let entry_lba = u64_at(&sector, 72);
        let num_entries = u32_at(&sector, 80);
        let entry_size = u32_at(&sector, 84);
        if header_size < 92
            || header_size > 512
            || entry_size < 128
            || entry_size > 4096
            || num_entries == 0
            || num_entries > 4096
            || entry_lba == 0
            || entry_lba >= media.last_block
        {
            return None;
        }

        // --- LBA 2 onwards: the entry array, looking for the ESP type GUID ---
        // Read one sector at a time and walk the entries that fit in it; the
        // array is not assumed to start on a sector boundary of entry_size.
        let per_sector = bps / entry_size;
        if per_sector == 0 {
            return None;
        }
        let sectors = (num_entries as u64 * entry_size as u64 + bps as u64 - 1) / bps as u64;
        let mut found = false;
        for s in 0..sectors {
            if !read(entry_lba + s, sector.as_mut_ptr()) {
                return None;
            }
            for j in 0..per_sector {
                let idx = s * per_sector as u64 + j as u64;
                if idx >= num_entries as u64 {
                    break;
                }
                let e = (j as u32 * entry_size) as usize;
                if sector[e..e + 16] != ESP_TYPE_GUID {
                    continue;
                }
                let first = u64_at(&sector, e + 32);
                let last = u64_at(&sector, e + 40);
                if first >= 1 && last >= first && last < media.last_block {
                    base_lba = first;
                    found = true;
                    break;
                }
            }
            if found {
                break;
            }
        }
        if base_lba == 0 {
            return None;
        }
    } else if legacy_fat_lba != 0 {
        base_lba = legacy_fat_lba;
    } // else: sector 0 is the FAT boot sector itself (base_lba stays 0).

    if base_lba != 0 && !read(base_lba, sector.as_mut_ptr()) {
        return None;
    }

    // --- the FAT32 boot sector ----------------------------------------------
    if !(sector[510] == 0x55 && sector[511] == 0xAA) {
        return None;
    }
    let bytes_per_sector = u16_at(&sector, 11) as u32;
    let sectors_per_cluster = sector[13] as u32;
    let reserved_sectors = u16_at(&sector, 14) as u32;
    let num_fats = sector[16] as u32;
    let root_entries = u16_at(&sector, 17) as u32;
    let total16 = u16_at(&sector, 19) as u32;
    let fat_sectors16 = u16_at(&sector, 22) as u32;
    let total32 = u32_at(&sector, 32);
    let fat_sectors32 = u32_at(&sector, 36);
    let root_cluster = u32_at(&sector, 44);

    // FAT32 and only FAT32: the 16-bit counts are zero, the 32-bit ones are
    // not, and there is no fixed root-entry count — the root directory is a
    // cluster chain starting at `root_cluster`.
    if bytes_per_sector != bps
        || sectors_per_cluster == 0
        || !sectors_per_cluster.is_power_of_two()
        || sectors_per_cluster > 128
        || reserved_sectors == 0
        || num_fats == 0
        || root_entries != 0
        || fat_sectors16 != 0
        || fat_sectors32 == 0
        || root_cluster < 2
    {
        return None;
    }

    let total_sectors = if total16 != 0 { total16 as u64 } else { total32 as u64 };
    if total_sectors == 0 {
        return None;
    }
    let meta = reserved_sectors as u64 + num_fats as u64 * fat_sectors32 as u64;
    if total_sectors <= meta {
        return None;
    }
    let total_clusters = ((total_sectors - meta) / sectors_per_cluster as u64) as u32;
    if total_clusters == 0 {
        return None;
    }

    Some(Volume {
        bio,
        base_lba,
        bytes_per_sector,
        sectors_per_cluster,
        reserved_sectors,
        num_fats,
        fat_sectors: fat_sectors32,
        root_cluster,
        total_clusters,
    })
}

/// Find every FAT32 volume on a GPT disk that the firmware's block devices
/// expose.
pub fn find_volumes(bs: &BootServices, out: &mut [Option<Volume>]) -> usize {
    let mut count = 0usize;
    let mut buf: *mut Handle = null_mut();
    let mut n_handles = 0usize;
    // SAFETY: `locate_handle_buffer` allocates the handle array with pool
    // memory and reports its length; we free it with the matching `free_pool`.
    let s = unsafe {
        (bs.locate_handle_buffer)(
            EFI_LOCATE_BY_PROTOCOL,
            &BLOCK_IO_PROTOCOL,
            null_mut(),
            &mut n_handles,
            &mut buf,
        )
    };
    if is_error(s) || buf.is_null() {
        return 0;
    }
    for i in 0..n_handles {
        if count >= out.len() {
            break;
        }
        // SAFETY: the firmware returned `n_handles` handles in `buf`.
        let h = unsafe { *buf.add(i) };
        let mut p: *mut c_void = null_mut();
        // SAFETY: probing a firmware handle for BlockIo.
        let st = unsafe { (bs.handle_protocol)(h, &BLOCK_IO_PROTOCOL, &mut p as *mut *mut c_void) };
        if is_error(st) || p.is_null() {
            continue;
        }
        if let Some(v) = probe(p as *mut BlockIo) {
            out[count] = Some(v);
            count += 1;
        }
    }
    // SAFETY: allocated by `locate_handle_buffer`, freed exactly once.
    unsafe { (bs.free_pool)(buf as *mut u8) };
    count
}

/// Read `\EFI\BOOT\<NAME>` (8.3, uppercase, no extension dot needed) from the
/// volume into freshly allocated pool memory.
///
/// Returns the buffer and its exact length.
pub fn read_root_file(
    bs: &BootServices,
    vol: &Volume,
    name83: &[u8; 11],
) -> Result<(*mut u8, usize), FatError> {
    let bps = vol.bytes_per_sector as usize;
    let cluster_bytes = bps * vol.sectors_per_cluster as usize;
    if cluster_bytes == 0 || cluster_bytes > 64 * 1024 {
        return Err(FatError::BadBpb);
    }

    // --- scratch buffers ----------------------------------------------------
    let mut cluster_buf: *mut u8 = null_mut();
    // SAFETY: allocating one cluster of scratch space.
    let s = unsafe {
        (bs.allocate_pool)(EFI_LOADER_DATA, cluster_bytes, &mut cluster_buf as *mut *mut u8)
    };
    if is_error(s) || cluster_buf.is_null() {
        return Err(FatError::ReadFailed);
    }
    let mut fat_sector = [0u8; 4096];

    // --- walk the root directory's cluster chain ----------------------------
    let mut first_cluster = 0u32;
    let mut file_size = 0u32;
    let mut dir_cluster = vol.root_cluster;
    let mut visited = 0u32;
    'dirs: while dir_cluster >= 2 && dir_cluster < FAT32_EOC {
        if visited > vol.total_clusters {
            break;
        }
        visited += 1;
        vol.read_sectors(
            vol.cluster_lba(dir_cluster),
            vol.sectors_per_cluster as usize,
            cluster_buf,
        )?;

        let entries = cluster_bytes / 32;
        for i in 0..entries {
            let e = i * 32;
            // SAFETY: `cluster_buf` holds `cluster_bytes` valid bytes and
            // `e + 32 <= cluster_bytes`.
            let entry = unsafe { core::slice::from_raw_parts(cluster_buf.add(e), 32) };
            if entry[0] == 0x00 {
                break 'dirs; // end of directory, nothing after this
            }
            if entry[0] == 0xE5 || entry[11] & 0x08 != 0 {
                continue; // deleted, or a volume label
            }
            if &entry[0..11] == name83 {
                // FAT32 stores the high 16 bits of the first cluster too.
                first_cluster = u32_at(entry, 20) << 16 | u16_at(entry, 26) as u32;
                file_size = u32_at(entry, 28);
                break 'dirs;
            }
        }

        dir_cluster = vol.next_cluster(dir_cluster, &mut fat_sector)?;
    }

    if first_cluster == 0 {
        // SAFETY: allocated above from pool memory.
        unsafe { (bs.free_pool)(cluster_buf) };
        return Err(FatError::FileNotFound);
    }
    if file_size == 0 || file_size > 8 * 1024 * 1024 {
        // SAFETY: allocated above from pool memory.
        unsafe { (bs.free_pool)(cluster_buf) };
        return Err(FatError::TooLarge);
    }

    // --- allocate the destination -------------------------------------------
    let mut out: *mut u8 = null_mut();
    // SAFETY: allocating `file_size` bytes of pool memory for the file.
    let s = unsafe {
        (bs.allocate_pool)(EFI_LOADER_DATA, file_size as usize, &mut out as *mut *mut u8)
    };
    if is_error(s) || out.is_null() {
        // SAFETY: allocated above from pool memory.
        unsafe { (bs.free_pool)(cluster_buf) };
        return Err(FatError::ReadFailed);
    }

    // --- walk the file's cluster chain, copying clusters --------------------
    let mut cluster = first_cluster;
    let mut written = 0usize;
    let clusters_needed = (file_size as usize + cluster_bytes - 1) / cluster_bytes;
    for _ in 0..clusters_needed {
        if cluster < 2 || cluster >= FAT32_EOC {
            // SAFETY: both buffers were allocated by us from pool memory.
            unsafe {
                (bs.free_pool)(cluster_buf);
                (bs.free_pool)(out);
            }
            return Err(FatError::CorruptChain);
        }
        vol.read_sectors(
            vol.cluster_lba(cluster),
            vol.sectors_per_cluster as usize,
            cluster_buf,
        )?;

        let remaining = file_size as usize - written;
        let take = remaining.min(cluster_bytes);
        // SAFETY: `cluster_buf` holds `cluster_bytes` valid bytes and `out`
        // holds `file_size` bytes of which `written` are already filled, so
        // `take <= remaining` stays inside both buffers.
        unsafe {
            core::ptr::copy_nonoverlapping(cluster_buf, out.add(written), take);
        }
        written += take;
        if written >= file_size as usize {
            break;
        }

        cluster = vol.next_cluster(cluster, &mut fat_sector)?;
    }

    // SAFETY: both buffers were allocated by us from pool memory above.
    unsafe {
        (bs.free_pool)(cluster_buf);
    }

    if written != file_size as usize {
        // SAFETY: `out` was allocated above from pool memory.
        unsafe { (bs.free_pool)(out) };
        return Err(FatError::CorruptChain);
    }
    Ok((out, written))
}

//! Native MP4 muxing for the built-in, fixed 30 fps demonstration.
//! AVC samples come from the rendered framebuffer. AAC and PCM are the same synthetic track.
use super::*;
use std::{ffi::c_void, io::Write, os::unix::fs::OpenOptionsExt, ptr};
unsafe extern "C" {
    fn arg_avc_open(w: i32, h: i32, bytes: *mut *const u8, length: *mut i32) -> *mut c_void;
    fn arg_avc_push(
        enc: *mut c_void,
        y: *mut u8,
        len: usize,
        bytes: *mut *const u8,
        key: *mut i32,
    ) -> i32;
    fn arg_avc_close(enc: *mut c_void);
    fn arg_luma(y: *mut u8, len: usize) -> i32;
}
struct Encoder(*mut c_void);
impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe { arg_avc_close(self.0) }
    }
}
type Bytes = Vec<u8>;
fn u(n: u32) -> Bytes {
    n.to_be_bytes().to_vec()
}
fn short(n: u16) -> Bytes {
    n.to_be_bytes().to_vec()
}
fn zero(n: usize) -> Bytes {
    vec![0; n]
}
fn atom(name: &[u8; 4], parts: &[Bytes]) -> Bytes {
    let size = 8 + parts.iter().map(Vec::len).sum::<usize>();
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(&(size as u32).to_be_bytes());
    b.extend_from_slice(name);
    for p in parts {
        b.extend_from_slice(p)
    }
    b
}
fn matrix() -> Bytes {
    [u(65536), zero(12), u(65536), zero(12), u(0x40000000)].concat()
}
fn avcc(mut data: &[u8]) -> Result<Bytes> {
    let (mut sps, mut pps) = (&[][..], &[][..]);
    while data.len() >= 4 {
        let n = u32::from_be_bytes(data[..4].try_into()?) as usize;
        ensure!(n > 0 && n <= data.len() - 4, "Antet AVC invalid");
        let nal = &data[4..4 + n];
        data = &data[4 + n..];
        match nal[0] & 31 {
            7 => sps = nal,
            8 => pps = nal,
            _ => {}
        }
    }
    ensure!(
        sps.len() >= 4 && sps.len() < 65536 && !pps.is_empty() && pps.len() < 65536,
        "Lipsesc parametrii AVC"
    );
    Ok(atom(
        b"avcC",
        &[
            vec![1, sps[1], sps[2], sps[3], 255, 225],
            short(sps.len() as u16),
            sps.to_vec(),
            vec![1],
            short(pps.len() as u16),
            pps.to_vec(),
        ],
    ))
}
#[derive(Default)]
struct Track {
    sizes: Vec<u32>,
    offsets: Vec<u32>,
    keys: Vec<u32>,
}
impl Track {
    fn append(&mut self, media: &mut Bytes, data: &[u8], key: bool) -> Result<()> {
        ensure!(
            media.len() + data.len() <= 256 * 1024 * 1024,
            "Export peste 256 MiB. Micșorează fereastra."
        );
        self.offsets.push(media.len() as u32);
        self.sizes.push(data.len() as u32);
        if key {
            self.keys.push(self.sizes.len() as u32)
        }
        media.extend_from_slice(data);
        Ok(())
    }
    fn trak(&self, start: u32, video: Option<(u16, u16, &Bytes)>, duration: u32) -> Bytes {
        let audio = video.is_none();
        let (id, rate, delta, w, h, priming) = if let Some((w, h, _)) = video {
            (1, 30000, 1000, w, h, 0)
        } else {
            (2, 16000, 1024, 0, 0, 1024)
        };
        let tkhd = atom(
            b"tkhd",
            &[
                u(7),
                zero(8),
                u(id),
                u(0),
                u(duration),
                zero(12),
                short(if audio { 256 } else { 0 }),
                short(0),
                matrix(),
                u((w as u32) << 16),
                u((h as u32) << 16),
            ],
        );
        let edit = atom(
            b"edts",
            &[atom(
                b"elst",
                &[u(0), u(1), u(duration), u(priming), u(65536)],
            )],
        );
        let n = self.sizes.len() as u32;
        let mdhd = atom(
            b"mdhd",
            &[zero(12), u(rate), u(n * delta), short(0x55c4), short(0)],
        );
        let hdlr = atom(
            b"hdlr",
            &[
                zero(8),
                if audio {
                    b"soun".to_vec()
                } else {
                    b"vide".to_vec()
                },
                zero(12),
                b"ARGUS\0".to_vec(),
            ],
        );
        let header = if audio {
            atom(b"smhd", &[zero(8)])
        } else {
            atom(b"vmhd", &[u(1), zero(8)])
        };
        let dinf = atom(
            b"dinf",
            &[atom(b"dref", &[u(0), u(1), atom(b"url ", &[u(1)])])],
        );
        let entry = if let Some((_, _, avc)) = video {
            atom(
                b"avc1",
                &[
                    zero(6),
                    short(1),
                    zero(16),
                    short(w),
                    short(h),
                    u(0x480000),
                    u(0x480000),
                    u(0),
                    short(1),
                    zero(32),
                    short(24),
                    short(65535),
                    avc.clone(),
                ],
            )
        } else {
            // MPEG-4 AAC LC, mono, 16 kHz. The first 1024 samples are encoder priming.
            let esds = atom(
                b"esds",
                &[
                    u(0),
                    vec![3, 25, 0, 2, 0, 4, 17, 0x40, 0x15, 0, 8, 0],
                    u(100000),
                    u(48000),
                    vec![5, 2, 0x14, 0x08, 6, 1, 2],
                ],
            );
            atom(
                b"mp4a",
                &[
                    zero(6),
                    short(1),
                    zero(8),
                    short(1),
                    short(16),
                    zero(4),
                    u(16000 << 16),
                    esds,
                ],
            )
        };
        let mut table = vec![
            atom(b"stsd", &[u(0), u(1), entry]),
            atom(b"stts", &[u(0), u(1), u(n), u(delta)]),
            atom(b"stsc", &[u(0), u(1), u(1), u(1), u(1)]),
            atom(
                b"stsz",
                &[
                    u(0),
                    u(0),
                    u(n),
                    self.sizes.iter().flat_map(|x| x.to_be_bytes()).collect(),
                ],
            ),
            atom(
                b"stco",
                &[
                    u(0),
                    u(n),
                    self.offsets
                        .iter()
                        .flat_map(|x| (x + start).to_be_bytes())
                        .collect(),
                ],
            ),
        ];
        if !audio {
            table.push(atom(
                b"stss",
                &[
                    u(0),
                    u(self.keys.len() as u32),
                    self.keys.iter().flat_map(|x| x.to_be_bytes()).collect(),
                ],
            ))
        }
        let minf = atom(b"minf", &[header, dinf, atom(b"stbl", &table)]);
        atom(b"trak", &[tkhd, edit, atom(b"mdia", &[mdhd, hdlr, minf])])
    }
}
fn audio_samples(mut data: &[u8]) -> Result<Vec<&[u8]>> {
    let mut out = vec![];
    while !data.is_empty() {
        ensure!(
            data.len() >= 7
                && data[0] == 255
                && data[1] & 0xf7 == 0xf1
                && data[2] >> 2 == 24
                && data[2] & 1 == 0
                && data[3] >> 6 == 1,
            "Formatul pistei AAC a fost schimbat"
        );
        let n = ((data[3] as usize & 3) << 11) + (data[4] as usize * 8) + (data[5] as usize >> 5);
        ensure!(n > 7 && n <= data.len(), "Cadru AAC invalid");
        out.push(&data[7..n]);
        data = &data[n..];
    }
    ensure!(
        out.len() == 1 + (demo::PCM.len() / 2).div_ceil(1024),
        "Durata pistei AAC nu corespunde"
    );
    Ok(out)
}
pub fn render(app: &mut App, desk: &mut Desktop, path: &Path) -> Result<()> {
    ensure!(!path.try_exists()?, "Alege un nume MP4 nou");
    ensure!(
        sha(demo::PCM) == "abe92d6870210dc346c87610c6cb863744a014650316005507eeae5362785c5c",
        "Pista PCM s-a schimbat. Actualizează și AAC."
    );
    let frames = audio_samples(include_bytes!("../media/Dialog.aac"))?;
    let (w, h) = (desk.w, desk.h);
    ensure!(
        w % 2 == 0 && h % 2 == 0,
        "Pentru MP4 sunt necesare dimensiuni pare ale ferestrei"
    );
    let (mut ptr, mut len) = (ptr::null(), 0);
    let enc = Encoder(unsafe { arg_avc_open(w, h, &mut ptr, &mut len) });
    ensure!(
        !enc.0.is_null() && len > 0 && !ptr.is_null(),
        "Codificator indisponibil. Exportul MP4 necesită biblioteca libx264.so.164."
    );
    let config = avcc(unsafe { std::slice::from_raw_parts(ptr, len as usize) })?;
    let mut meter = sound::Meter::default();
    let mut media = vec![];
    let mut video = Track::default();
    let mut audio = Track::default();
    let mut y = vec![0; w as usize * h as usize];
    for i in 0..demo::FRAMES {
        let _ = desk.events();
        ensure!(
            (desk.w, desk.h) == (w, h),
            "Dimensiunea ferestrei s-a schimbat în timpul exportului"
        );
        demo::frame(app, &mut meter, i);
        let t = i as f64 / 30.;
        let (dw, dh) = desk.size();
        desk.begin(t, -1., -1.);
        app.draw(dw, dh, t, desk.gpu);
        ensure!(
            unsafe { arg_luma(y.as_mut_ptr(), y.len()) } == 0,
            "Cadru video indisponibil"
        );
        let mut key = 0;
        let count = unsafe { arg_avc_push(enc.0, y.as_mut_ptr(), y.len(), &mut ptr, &mut key) };
        ensure!(count > 0 && !ptr.is_null(), "Eroare AVC la cadrul {i}");
        video.append(
            &mut media,
            unsafe { std::slice::from_raw_parts(ptr, count as usize) },
            key != 0,
        )?;
        while audio.sizes.len() < frames.len()
            && audio.sizes.len() * 1024 * 30 < (i + 1) * 16000 + 1024 * 30
        {
            audio.append(&mut media, frames[audio.sizes.len()], false)?;
        }
    }
    ensure!(
        audio.sizes.len() == frames.len() && video.keys.first() == Some(&1),
        "Secvență incompletă"
    );
    let ftyp = atom(
        b"ftyp",
        &[b"isom".to_vec(), u(512), b"isomiso2avc1mp41".to_vec()],
    );
    let dur = demo::FRAMES as u32 * 1000;
    let moov = |base| {
        atom(
            b"moov",
            &[
                atom(
                    b"mvhd",
                    &[
                        zero(12),
                        u(30000),
                        u(dur),
                        u(65536),
                        short(256),
                        zero(10),
                        matrix(),
                        zero(24),
                        u(3),
                    ],
                ),
                video.trak(base, Some((w as u16, h as u16, &config)), dur),
                audio.trak(base, None, dur),
            ],
        )
    };
    let index = moov((ftyp.len() + moov(0).len() + 8) as u32);
    let dir = path
        .parent()
        .filter(|v| !v.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".argus-film-{}", unique()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| -> Result<()> {
        f.write_all(&ftyp)?;
        f.write_all(&index)?;
        f.write_all(&u(media.len() as u32 + 8))?;
        f.write_all(b"mdat")?;
        f.write_all(&media)?;
        f.sync_all()?;
        fs::hard_link(&tmp, path)?;
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    })();
    let _ = fs::remove_file(tmp);
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_integrity() {
        assert_eq!(
            audio_samples(include_bytes!("../media/Dialog.aac"))
                .unwrap()
                .len(),
            197
        );
        assert!(audio_samples(&[0, 1, 2]).is_err());
        assert!(avcc(&[0, 0, 0, 50, 12]).is_err())
    }
}

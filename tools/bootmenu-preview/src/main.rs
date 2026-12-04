//! Draw a boot manager screen into host memory and write it out as a PPM.
//!
//! This is the same `paint` the loader calls, run on the build host against a
//! plain 1920x1080 buffer instead of firmware memory, so the layout can be
//! looked at without booting QEMU. It is a development tool: the proof that the
//! screen works in a boot is `tests/bootmenu.sh`, which photographs the real
//! framebuffer.
//!
//!     cargo run -p bootmenu-preview --release -- out.ppm [ember|teal]
//!
//! The argument matches the screen the loader draws: `ember` is the default
//! (no `\ARGUS\BOOTMENU.CFG` needed, the ARGUS OS V30 REV22 screen), and `teal`
//! is the measured interface the file asks for with `oxr`.

use std::io::Write;

use argus_shared::bootinfo::{pixel_format, FramebufferInfo};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "bootmenu.ppm".to_string());
    let theme = args.next().unwrap_or_else(|| "ember".to_string());
    let width = 1920u32;
    let height = 1080u32;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let fb = FramebufferInfo {
        phys: pixels.as_mut_ptr() as u64,
        width,
        height,
        stride: width,
        pixel_format: pixel_format::RED_GREEN_BLUE_RESERVED_8BIT,
        size_bytes: pixels.len() as u64,
    };

    let started = std::time::Instant::now();
    let painted = if theme == "ember" {
        argus_shared::ember::paint(fb)
    } else {
        argus_shared::bootmenu::paint(fb)
    };
    let paint_us = started.elapsed().as_micros();
    match painted {
        Ok(()) => eprintln!(
            "painted {}x{} theme={} paint_us={}",
            width, height, theme, paint_us
        ),
        Err(skip) => {
            eprintln!("skipped: {}", skip.reason());
            std::process::exit(1);
        }
    }

    // The surface wrote RGBx8; a PPM wants packed RGB.
    let mut out = Vec::with_capacity((width * height * 3) as usize);
    out.extend_from_slice(format!("P6\n{} {}\n255\n", width, height).as_bytes());
    for chunk in pixels.chunks(4) {
        out.extend_from_slice(&chunk[..3]);
    }
    let mut file = std::fs::File::create(&path).expect("create");
    file.write_all(&out).expect("write");
    eprintln!("wrote {}", path);
}

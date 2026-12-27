mod native_engine;
use std::{env, path::PathBuf, process::Command};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    assert_eq!(env::var("CARGO_CFG_TARGET_ARCH").unwrap(), "x86_64");
    assert_eq!(env::var("CARGO_CFG_TARGET_OS").unwrap(), "linux");
    for dep in ["engine", "cpp", "native_engine.rs", "build.rs"] {
        println!("cargo:rerun-if-changed={dep}");
    }
    for name in ["ARGUS_ENGINE_LIB", "ARGUS_VULKAN", "ARGUS_GLSLC", "ARGUS_VULKAN_INCLUDE"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let lib = if let Some(dir) = env::var_os("ARGUS_ENGINE_LIB") {
        PathBuf::from(dir)
    } else {
        let dir = out.join("llama");
        native_engine::build(&dir);
        dir
    };
    assert!(lib.join("libargusllama.a").is_file());
    let card = lib.join("vulkan").is_file();
    if !card {
        println!("cargo:warning=ARGUS se compilează numai pentru procesor. Pentru plăci video instalează glslc, libvulkan-dev și spirv-headers.");
    }
    for (name, src) in [
        ("canvas", "cpp/canvas.cpp"),
        ("render_liquid", "cpp/render/liquid.cpp"),
        ("render_studio", "cpp/render/studio.cpp"),
        ("render_routes", "cpp/render/routes.cpp"),
        ("render_surface", "cpp/render/surface.cpp"),
        ("render_shapes", "cpp/render/shapes.cpp"),
        ("render_panels", "cpp/render/panels.cpp"),
        ("render_text", "cpp/render/text.cpp"),
        ("render_pixels", "cpp/render/pixels.cpp"),
        ("render_avatar", "cpp/render/avatar.cpp"),
        ("render_pdf", "cpp/render/pdf.cpp"),
        ("avc", "cpp/avc.cpp"),
        ("limits", "cpp/limits.cpp"),
        ("kernels", "cpp/kernels.cpp"),
        ("inference", "cpp/inference.cpp"),
        ("embed", "cpp/embed.cpp"),
        ("gpu", "cpp/gpu.cpp"),
        ("forge", "cpp/forge.cpp"),
        ("lora", "cpp/lora.cpp"),
        ("speech", "cpp/speech.cpp"),
        ("whisper", "engine/stt/whisper.cpp"),
        ("whisper-ane", "engine/stt/aneforge/whisper-aneforge.cpp"),
    ] {
        let obj = out.join(format!("{name}.o"));
        assert!(Command::new("g++")
            .args([
                "-std=c++17",
                "-fPIC",
                "-O2",
                "-Iengine/include",
                "-Iengine/stt",
                "-Iengine/ort",
                "-DWHISPER_VERSION=\"1.9.5\"",
                "-Iengine/ggml/include",
                "-Iengine/src",
                "-Iengine/ggml/src",
                "-c"
            ])
            .args(card.then_some("-DARGUS_VULKAN"))
            .arg(src)
            .arg("-o")
            .arg(&obj)
            .status()
            .unwrap()
            .success());
        assert!(Command::new("ar")
            .arg("rcs")
            .arg(out.join("libclient.a"))
            .arg(&obj)
            .status()
            .unwrap()
            .success());
    }
    for p in [&out, &lib] {
        println!("cargo:rustc-link-search=native={}", p.display())
    }
    for l in ["static=client", "static=argusllama", "stdc++", "m", "dl"] {
        println!("cargo:rustc-link-lib={l}")
    }
    for library in [
        "libcairo.so.2",
        "libX11.so.6",
        "libGL.so.1",
        "libasound.so.2",
    ] {
        println!("cargo:rustc-link-arg=-Wl,-l:{library}");
    }
}

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};
/// Name and compiler flags. The order and the names match cpp/kernels.cpp.
const VARIANTS: [(&str, &[&str]); 4] = [
    ("base", &["-msse4.2", "-mpopcnt"]),
    ("avx2", &["-march=x86-64-v3"]),
    ("vnni", &["-march=x86-64-v3", "-mavxvnni"]),
    (
        "avx512",
        &["-march=x86-64-v4", "-mavx512vnni", "-mavx512vbmi"],
    ),
];
pub fn build(out: &Path) {
    fs::create_dir_all(out).unwrap();
    let mut list = Vec::new();
    let mut models = Vec::new();
    let mut latest = std::time::UNIX_EPOCH;
    for dir in [
        "src",
        "include",
        "src/models",
        "ggml/src",
        "ggml/include",
        "ggml/src/ggml-cpu",
        "ggml/src/ggml-cpu/tiled",
        "ggml/src/ggml-cpu/amx",
        "ggml/src/ggml-cpu/arch/x86",
    ] {
        for f in fs::read_dir(Path::new("engine").join(dir)).unwrap() {
            let p = f.unwrap().path();
            if !p.is_file() {
                continue;
            }
            if dir == "src/models" && p.ends_with("models.h") {
                latest = latest.max(p.metadata().unwrap().modified().unwrap());
                continue;
            }
            if matches!(p.extension().and_then(|v| v.to_str()), Some("c" | "cpp")) {
                if dir == "src/models" {
                    models.push(p.canonicalize().unwrap());
                } else if !p.ends_with("cpu-feats.cpp") {
                    list.push(p)
                }
            } else {
                latest = latest.max(p.metadata().unwrap().modified().unwrap())
            }
        }
    }
    models.sort();
    for (i, batch) in models.chunks(14).enumerate() {
        let src = out.join(format!("models{i}.cpp"));
        let includes = batch
            .iter()
            .map(|p| format!("#include {:?}\n", p))
            .collect::<String>();
        if fs::read_to_string(&src).unwrap_or_default() != includes
            || batch.iter().any(|p| {
                p.metadata().unwrap().modified().unwrap()
                    > src.metadata().unwrap().modified().unwrap()
            })
        {
            fs::write(&src, includes).unwrap();
        }
        list.push(src);
    }
    list.sort();
    // The kernels are compiled once per instruction set. The dispatcher picks
    // one at run time, so a single executable is fast on new CPUs and still
    // starts on old ones.
    let inputs = list
        .into_iter()
        .flat_map(|p| {
            let name = p.to_string_lossy().replace('/', "_");
            if p.starts_with("engine/ggml/src/ggml-cpu") {
                VARIANTS
                    .iter()
                    .map(|v| (p.clone(), out.join(format!("{name}.{}.o", v.0)), Some(v)))
                    .collect::<Vec<_>>()
            } else {
                vec![(p, out.join(format!("{name}.o")), None)]
            }
        })
        .collect::<Vec<_>>();
    let queue = Mutex::new(inputs.iter());
    let limit = std::env::var("ARGUS_BUILD_JOBS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .or_else(|| {
            std::env::var("NUM_JOBS")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .map(|n| n.min(4))
        })
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map_or(1, |v| v.get().saturating_sub(1).clamp(1, 4))
        })
        .clamp(1, 12);
    std::thread::scope(|scope| {
        for _ in 0..limit {
            scope.spawn(|| loop {
                let Some((p, obj, variant)) = queue.lock().unwrap().next() else {
                    break;
                };
                let t = obj
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                if t >= latest && t >= p.metadata().unwrap().modified().unwrap() {
                    continue;
                }
                let cpp = p.extension().unwrap() == "cpp";
                let mut cc = Command::new(if cpp { "g++" } else { "gcc" });
                cc.args([
                    "-c",
                    "-DNDEBUG",
                    "-D_GNU_SOURCE",
                    "-DGGML_USE_CPU",
                    "-DGGML_USE_CPU_REPACK",
                    "-fPIC",
                    "-pthread",
                    "-ffunction-sections",
                    "-fdata-sections",
                    "-w",
                    "-Iengine/include",
                    "-Iengine/src",
                    "-Iengine/ggml/include",
                    "-Iengine/ggml/src",
                    "-Iengine/ggml/src/ggml-cpu",
                ]);
                cc.arg(if cpp { "-std=c++17" } else { "-std=c11" }).arg(
                    if variant.is_some() {
                        "-O3"
                    } else if p.starts_with("engine/ggml") {
                        "-O2"
                    } else {
                        "-O1"
                    },
                );
                if let Some(v) = variant {
                    cc.args(v.1);
                }
                eprintln!("CC {} {}", p.display(), variant.map_or("", |v| v.0));
                assert!(
                    cc.arg(p).arg("-o").arg(obj).status().unwrap().success(),
                    "Compilation failed {}",
                    p.display()
                );
            });
        }
    });
    let card = vulkan(out, limit);
    let mut objects = inputs
        .iter()
        .filter(|i| i.2.is_none())
        .map(|i| i.1.clone())
        .collect::<Vec<_>>();
    for v in &VARIANTS {
        // One relocatable object per variant. Everything except its entry point
        // becomes local, including inline functions, so code for a newer CPU
        // can never replace the portable copy at the final link.
        let whole = out.join(format!("kernels-{}.o", v.0));
        run(Command::new("ld")
            .args(["-r", "--force-group-allocation", "-o"])
            .arg(&whole)
            .args(
                inputs
                    .iter()
                    .filter(|i| i.2.is_some_and(|x| x.0 == v.0))
                    .map(|i| &i.1),
            ));
        run(Command::new("objcopy")
            .arg("--keep-global-symbol=ggml_backend_cpu_reg")
            .arg(&whole));
        run(Command::new("objcopy")
            .arg(format!(
                "--redefine-sym=ggml_backend_cpu_reg=ggml_backend_cpu_reg_{}",
                v.0
            ))
            .arg(&whole));
        objects.push(whole);
    }
    // The marker tells build.rs that the video card part is inside.
    if card.is_empty() {
        let _ = fs::remove_file(out.join("vulkan"));
    } else {
        fs::write(out.join("vulkan"), "").unwrap();
    }
    objects.extend(card);
    let lib = out.join("libargusllama.a");
    let _ = fs::remove_file(&lib);
    run(Command::new("ar").arg("rcs").arg(lib).args(objects));
}
/// The part for video cards. It needs glslc and the Vulkan and SPIR-V headers.
/// Without them ARGUS is built only for the processor. `ARGUS_VULKAN=0` leaves
/// it out and `ARGUS_VULKAN=1` makes a missing tool an error.
fn vulkan(out: &Path, limit: usize) -> Vec<PathBuf> {
    let wish = std::env::var("ARGUS_VULKAN").unwrap_or_default();
    let glslc = std::env::var("ARGUS_GLSLC").unwrap_or_else(|_| "glslc".into());
    let tool = Command::new(&glslc).arg("--version").output().map(|o| o.stdout).unwrap_or_default();
    let include = std::env::var("ARGUS_VULKAN_INCLUDE").unwrap_or_else(|_| "/usr/include".into());
    let ready = !tool.is_empty() && ["vulkan/vulkan.hpp", "spirv/unified1/spirv.hpp"].iter().all(|h| Path::new(&include).join(h).is_file());
    assert!(ready || wish != "1", "Lipsesc glslc, libvulkan-dev sau spirv-headers");
    if !ready || wish == "0" {
        return vec![];
    }
    let src = Path::new("engine/ggml/src/ggml-vulkan").canonicalize().unwrap();
    let shaders = src.join("vulkan-shaders");
    let mut sources = fs::read_dir(&shaders).unwrap().map(|f| f.unwrap().path()).filter(|p| p.is_file()).collect::<Vec<_>>();
    let mut code = fs::read_dir(&src).unwrap().map(|f| f.unwrap().path()).filter(|p| p.is_file()).collect::<Vec<_>>();
    // Another compiler or another source gives another folder.
    let latest = sources.iter().chain(&code).map(|p| p.metadata().unwrap().modified().unwrap()).max().unwrap();
    let mark = format!("{}\n{latest:?}", String::from_utf8_lossy(&tool));
    let dir = out.join("shaders");
    if fs::read_to_string(dir.join("mark")).is_ok_and(|m| m != mark) {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(dir.join("spv")).unwrap();
    let mut flags = vec![];
    for (test, name) in [
        ("coopmat", "COOPMAT"),
        ("coopmat2", "COOPMAT2"),
        ("coopmat2_decode_vector", "COOPMAT2_DECODE_VECTOR"),
        ("integer_dot", "INTEGER_DOT"),
        ("bfloat16", "BFLOAT16"),
        ("float_e2m1", "FLOAT_E2M1"),
        ("float_e4m3", "FLOAT_E4M3"),
    ] {
        let o = Command::new(&glslc)
            .args(["-o", "/dev/null", "-fshader-stage=compute", "--target-env=vulkan1.3"])
            .arg(shaders.join(format!("feature-tests/{test}.comp")))
            .output()
            .unwrap();
        if o.status.success() {
            flags.push(format!("-DGGML_VULKAN_{name}_GLSLC_SUPPORT"));
        }
    }
    let maker = dir.join("gen");
    let header = dir.join("ggml-vulkan-shaders.hpp");
    if !header.is_file() {
        run(Command::new("g++").args(["-std=c++17", "-O2", "-pthread"]).args(&flags).arg(shaders.join("vulkan-shaders-gen.cpp")).arg("-o").arg(&maker));
        run(Command::new(&maker).arg("--output-dir").arg(dir.join("spv")).arg("--target-hpp").arg(&header));
    }
    sources.retain(|p| p.extension().is_some_and(|e| e == "comp"));
    code.retain(|p| p.extension().is_some_and(|e| e == "cpp"));
    sources.sort();
    code.sort();
    let all = sources.into_iter().chain(code).collect::<Vec<_>>();
    let object = |p: &Path| dir.join(format!("{}.o", p.file_name().unwrap().to_string_lossy()));
    let queue = Mutex::new(all.iter());
    std::thread::scope(|scope| {
        for _ in 0..limit {
            scope.spawn(|| loop {
                let Some(p) = queue.lock().unwrap().next() else {
                    break;
                };
                let obj = object(p);
                if obj.is_file() {
                    continue;
                }
                let part = obj.with_extension("part");
                let shader = p.extension().unwrap() == "comp";
                let text = if shader { obj.with_extension("cpp") } else { p.clone() };
                if shader {
                    run(Command::new(&maker)
                        .args(["--glslc", &glslc, "--source"])
                        .arg(p)
                        .arg("--output-dir")
                        .arg(dir.join("spv"))
                        .arg("--target-hpp")
                        .arg(&header)
                        .arg("--target-cpp")
                        .arg(&text));
                }
                run(Command::new("g++")
                    .args(["-std=c++17", if shader { "-O0" } else { "-O2" }, "-DNDEBUG", "-fPIC", "-w", "-ffunction-sections", "-fdata-sections", "-c"])
                    .args(&flags)
                    .args(["-Iengine/ggml/include", "-Iengine/ggml/src", "-I"])
                    .arg(&dir)
                    .arg("-I")
                    .arg(&include)
                    .arg(&text)
                    .arg("-o")
                    .arg(&part));
                fs::rename(part, obj).unwrap();
                if shader {
                    let _ = fs::remove_file(text);
                }
            });
        }
    });
    let _ = fs::remove_dir_all(dir.join("spv"));
    fs::create_dir_all(dir.join("spv")).unwrap();
    fs::write(dir.join("mark"), mark).unwrap();
    all.iter().map(|p| object(p)).collect()
}
fn run(cmd: &mut Command) {
    assert!(cmd.status().unwrap().success(), "{cmd:?}");
}
#[allow(dead_code)]
fn main() {
    build(&PathBuf::from(std::env::args_os().nth(1).unwrap()))
}

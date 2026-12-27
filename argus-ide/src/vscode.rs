//! Tasks and launch configurations that a project already keeps in .vscode.
//! They are data until the owner picks one from the list.
use super::*;
use serde_json::{json, Value as V};
/// Fills the variables that have a meaning without VS Code.
struct Place<'a> {
    root: &'a Path,
    file: &'a str,
}
impl Place<'_> {
    fn fill(&self, s: &str) -> Result<String> {
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find("${") {
            out.push_str(&rest[..i]);
            let end = rest[i..].find('}').context("Variabilă neîncheiată")? + i;
            let name = &rest[i + 2..end];
            let file = Path::new(self.file);
            let text = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
            out.push_str(&match name {
                "workspaceFolder" | "workspaceRoot" | "cwd" => self.root.display().to_string(),
                "workspaceFolderBasename" => text(self.root.file_name()),
                "file" => self.root.join(file).display().to_string(),
                "relativeFile" => self.file.to_owned(),
                "fileBasename" => text(file.file_name()),
                "fileBasenameNoExtension" => text(file.file_stem()),
                "fileExtname" => file.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy())),
                "fileDirname" => self.root.join(file).parent().unwrap_or(self.root).display().to_string(),
                "relativeFileDirname" => file.parent().map_or(String::new(), |p| p.display().to_string()),
                "pathSeparator" => "/".into(),
                "userHome" => std::env::var("HOME").unwrap_or_default(),
                _ => match name.strip_prefix("env:") {
                    Some(n) => std::env::var(n).unwrap_or_default(),
                    None => bail!("ARGUS nu cunoaște ${{{name}}}"),
                },
            });
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        ensure!(!out.contains('\0') && out.len() <= 16_384, "Valoare prea lungă");
        Ok(out)
    }
    /// Every text inside a value, with its variables filled.
    fn deep(&self, v: &V) -> Result<V> {
        Ok(match v {
            V::String(s) => json!(self.fill(s)?),
            V::Array(a) => V::Array(a.iter().map(|x| self.deep(x)).collect::<Result<_>>()?),
            V::Object(o) => V::Object(o.iter().map(|(k, x)| Ok((k.clone(), self.deep(x)?))).collect::<Result<_>>()?),
            _ => v.clone(),
        })
    }
}
fn quote(s: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+=:,@%".contains(c);
    if !s.is_empty() && s.chars().all(plain) {
        s.into()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}
fn load(root: &Path, name: &str) -> Result<Option<V>> {
    let path = safe(root, name)?;
    if !path.is_file() {
        return Ok(None);
    }
    vsix::parse_jsonc(read(&path)?.trim_start_matches('\u{feff}'))
        .map(Some)
        .with_context(|| format!("{name} nu se poate citi"))
}
/// The Linux section replaces the common values.
fn merged(v: &V) -> V {
    let mut out = v.clone();
    if let (Some(o), Some(own)) = (out.as_object_mut(), v["linux"].as_object()) {
        o.extend(own.clone());
    }
    out
}
fn label(t: &V) -> &str {
    t["label"].as_str().or_else(|| t["taskName"].as_str()).unwrap_or("")
}
fn command(all: &[V], t: &V, at: &Place, depth: usize) -> Result<String> {
    ensure!(depth < 8, "Sarcinile depind una de alta");
    let mut steps = vec![];
    let names = match &t["dependsOn"] {
        V::String(s) => vec![s.as_str()],
        V::Array(a) => a.iter().filter_map(V::as_str).collect(),
        _ => vec![],
    };
    for n in names {
        let other = all.iter().find(|x| label(x) == n).with_context(|| format!("Lipsește sarcina {n}"))?;
        steps.push(command(all, other, at, depth + 1)?);
    }
    let t = merged(t);
    let kind = t["type"].as_str().unwrap_or("process");
    let text = |v: &V| -> Result<String> {
        at.fill(v.as_str().or_else(|| v["value"].as_str()).context("Argument invalid")?)
    };
    let run = match kind {
        "npm" => format!("npm run {}", quote(&text(&t["script"])?)),
        "shell" | "process" if t["command"].is_null() && !steps.is_empty() => String::new(),
        "shell" | "process" => {
            let program = text(&t["command"])?;
            // A shell task is a command line. A process is a single program.
            let mut line = if kind == "shell" { program } else { quote(&program) };
            for a in t["args"].as_array().into_iter().flatten() {
                line.push(' ');
                line.push_str(&quote(&text(a)?));
            }
            line
        }
        _ => bail!("Tipul „{kind}” cere o extensie VS Code"),
    };
    if !run.is_empty() {
        let mut line = String::new();
        if let Some(d) = t["options"]["cwd"].as_str() {
            line = format!("cd {} && ", quote(&at.fill(d)?));
        }
        for (k, v) in t["options"]["env"].as_object().into_iter().flatten() {
            ensure!(!k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'), "Nume de variabilă invalid");
            line.push_str(&format!("export {k}={} && ", quote(&text(v)?)));
        }
        steps.push(line + &run);
    }
    ensure!(!steps.is_empty(), "Sarcina nu are o comandă");
    Ok(if steps.len() == 1 {
        steps.remove(0)
    } else {
        steps.iter().map(|s| format!("( {s} )")).collect::<Vec<_>>().join(" && ")
    })
}
/// Name and command line, or the reason why a task cannot run here.
pub fn tasks(root: &Path, file: &str) -> Result<Vec<(String, Result<String>)>> {
    let Some(v) = load(root, ".vscode/tasks.json")? else { return Ok(vec![]) };
    let all = v["tasks"].as_array().cloned().unwrap_or_default();
    let at = Place { root, file };
    Ok(all
        .iter()
        .take(200)
        .filter(|t| t["hide"] != true)
        .map(|t| {
            let name = match label(t) {
                "" => t["script"].as_str().or_else(|| t["command"].as_str()).unwrap_or("Sarcină"),
                n => n,
            };
            (name.chars().take(120).collect(), command(&all, t, &at, 0))
        })
        .collect())
}
pub struct Launch {
    pub name: String,
    pub adapter: &'static str,
    pub first: Option<String>,
    pub args: V,
}
fn launch(root: &Path, file: &str, c: &V) -> Result<Launch> {
    let c = merged(c);
    let at = Place { root, file };
    let name = c["name"].as_str().unwrap_or("Pornire").chars().take(120).collect();
    ensure!(c["request"].as_str().unwrap_or("launch") == "launch", "Atașarea la un proces pornit nu este inclusă");
    let kind = c["type"].as_str().unwrap_or("");
    let adapter = match kind {
        "cppdbg" | "gdb" | "lldb" | "lldb-dap" | "codelldb" | "rust" => "gdb",
        "python" | "debugpy" => "debugpy",
        _ => bail!("Tipul „{kind}” cere o extensie VS Code"),
    };
    let mut args = json!({});
    // Only these fields have an effect. Commands of an adapter are left out.
    let kept: &[&str] = if adapter == "gdb" { &["program", "args", "cwd"] } else { &["program", "module", "args", "cwd", "env", "justMyCode", "stopOnEntry"] };
    for k in kept {
        if !c[*k].is_null() {
            args[*k] = at.deep(&c[*k])?;
        }
    }
    if adapter == "gdb" {
        let mut env = serde_json::Map::new();
        for v in c["environment"].as_array().into_iter().flatten() {
            env.insert(v["name"].as_str().context("Variabilă fără nume")?.into(), at.deep(&v["value"])?);
        }
        if let V::Object(o) = at.deep(&c["env"])? {
            env.extend(o);
        }
        if !env.is_empty() {
            args["env"] = V::Object(env);
        }
        ensure!(args["program"].is_string(), "Lipsește programul");
        let stop = c["stopAtEntry"] == true || c["stopOnEntry"] == true;
        args["stopAtBeginningOfMainSubprogram"] = json!(stop);
    } else {
        ensure!(args["program"].is_string() || args["module"].is_string(), "Lipsește programul");
        args["console"] = json!("internalConsole");
        let local = root.join(".venv/bin/python");
        if local.is_file() {
            args["python"] = json!([local]);
        }
    }
    if args["cwd"].is_null() {
        args["cwd"] = json!(root);
    }
    for k in ["program", "cwd"] {
        if let Some(p) = args[k].as_str().filter(|p| !p.starts_with('/')) {
            args[k] = json!(root.join(p));
        }
    }
    let first = c["preLaunchTask"].as_str().map(str::to_owned);
    Ok(Launch { name, adapter, first, args })
}
pub fn launches(root: &Path, file: &str) -> Result<Vec<(String, Result<Launch>)>> {
    let Some(v) = load(root, ".vscode/launch.json")? else { return Ok(vec![]) };
    Ok(v["configurations"]
        .as_array()
        .into_iter()
        .flatten()
        .take(200)
        .map(|c| (c["name"].as_str().unwrap_or("Pornire").chars().take(120).collect(), launch(root, file, c)))
        .collect())
}
impl App {
    pub(crate) fn launch_menu(&mut self) -> Result<()> {
        let file = self.doc().name.clone();
        let list = launches(&self.root, &file)?;
        ensure!(!list.is_empty(), "Proiectul nu are configurații în .vscode/launch.json");
        let items = list
            .into_iter()
            .enumerate()
            .map(|(i, (name, l))| match l {
                Ok(l) => {
                    let what = l.args["program"].as_str().or_else(|| l.args["module"].as_str()).unwrap_or("");
                    let what = Path::new(what).strip_prefix(&self.root).map_or(what.to_owned(), |p| p.display().to_string());
                    (format!("{name}   ·   {what}"), format!("tools:launch:{i}"))
                }
                Err(e) => (format!("{name}   ·   indisponibil: {e}"), "dismiss".into()),
            })
            .collect();
        self.menu("Pornește în depanator · rulează cu drepturile tale", items);
        Ok(())
    }
    pub(crate) fn launch_start(&mut self, i: usize) -> Result<()> {
        ensure!(!self.debug.connected(), "Oprește întâi sesiunea DAP deschisă");
        ensure!(!self.docs.iter().any(Doc::dirty), "Salvează fișierele înainte de depanare");
        let file = self.doc().name.clone();
        let plan = launches(&self.root, &file)?.into_iter().nth(i).context("Configurația a dispărut")?.1?;
        match &plan.first {
            Some(name) => {
                let line = tasks(&self.root, &file)?
                    .into_iter()
                    .find(|t| &t.0 == name)
                    .with_context(|| format!("Lipsește sarcina {name}"))?
                    .1?;
                self.action(&format!("preview:once:{line}"))?;
                self.notice = format!("Depanarea pornește după „{name}”");
                self.tools.launch = Some((line, plan));
            }
            None => self.debug_launch(plan)?,
        }
        Ok(())
    }
    /// Continues after the task that had to run first.
    pub(crate) fn launch_tick(&mut self) -> Result<bool> {
        let Some((line, _)) = &self.tools.launch else { return Ok(false) };
        let Some(ok) = self.preview.finished(line) else { return Ok(false) };
        let (_, plan) = self.tools.launch.take().unwrap();
        ensure!(ok, "Depanarea nu a pornit, pentru că sarcina dinaintea ei s-a încheiat cu eroare");
        self.debug_launch(plan)?;
        Ok(true)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn project(name: &str) -> Result<PathBuf> {
        let root = std::env::temp_dir().join(format!("argus-{name}-{}", unique()));
        directory(&root)?;
        directory(&root.join(".vscode"))?;
        Ok(root)
    }
    #[test]
    fn project_tasks_become_command_lines() -> Result<()> {
        let root = project("sarcini")?;
        atomic(
            &root.join(".vscode/tasks.json"),
            r#"{ // din VS Code
              "version": "2.0.0", "tasks": [
                {"label": "unu", "type": "shell", "command": "echo ${relativeFile} | cat", "options": {"cwd": "${workspaceFolder}/un loc", "env": {"A": "x y"}}},
                {"label": "doi", "type": "process", "command": "gcc", "args": ["-g", "a b.c", {"value": "${fileBasenameNoExtension}", "quoting": "strong"}]},
                {"label": "tot", "dependsOn": ["unu", "doi"]},
                {"label": "ext", "type": "cargo", "command": "build"},
                {"label": "cere", "type": "shell", "command": "echo ${input:x}"},
                {"label": "cerc", "type": "shell", "command": "a", "dependsOn": "cerc"},
              ] }"#
                .as_bytes(),
        )?;
        let list = tasks(&root, "src/a.c")?;
        let line = |n: &str| list.iter().find(|t| t.0 == n).unwrap().1.as_ref().map(String::as_str);
        let one = format!("cd '{}/un loc' && export A='x y' && echo src/a.c | cat", root.display());
        assert_eq!(line("unu").unwrap(), one);
        assert_eq!(line("doi").unwrap(), "gcc -g 'a b.c' a");
        assert_eq!(line("tot").unwrap(), format!("( {one} ) && ( gcc -g 'a b.c' a )"));
        assert!(line("ext").is_err() && line("cere").is_err() && line("cerc").is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }
    fn finish(app: &mut App, what: &str) -> Result<()> {
        let start = Instant::now();
        while !app.output.iter().any(|l| l.contains(what)) {
            ensure!(start.elapsed() < Duration::from_secs(30), "Lipsește {what} · {} · {:?}", app.notice, app.output);
            app.preview_poll()?;
            app.launch_tick()?;
            app.debug_tick()?;
            app.query = None;
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
    #[test]
    #[ignore = "are nevoie de gdb, gcc și debugpy instalate"]
    fn launch_configurations_build_and_stop_in_c_and_python() -> Result<()> {
        let root = project("pornire")?;
        atomic(&root.join("a.c"), b"int main(int n, char** v) {\n  int suma = n + 40;\n  return suma - suma;\n}\n")?;
        atomic(&root.join("b.py"), b"import sys\nx = len(sys.argv) * 7\nprint('gata', x)\n")?;
        atomic(&root.join(".vscode/tasks.json"), br#"{"tasks":[{"label":"compileaza","type":"shell","command":"gcc -g -O0 a.c -o a"}]}"#)?;
        atomic(
            &root.join(".vscode/launch.json"),
            br#"{"configurations":[
              {"name":"C","type":"cppdbg","request":"launch","program":"${workspaceFolder}/a","args":["p"],"preLaunchTask":"compileaza"},
              {"name":"Py","type":"debugpy","request":"launch","program":"${file}","args":["1","2"]},
              {"name":"Chrome","type":"chrome","request":"launch"}]}"#,
        )?;
        let mut app = App::new(root.clone(), true, true)?;
        app.home = root.join("stare");
        directory(&app.home)?;
        app.open("a.c")?;
        app.goto(2);
        app.debug_command("break", "")?;
        app.launch_start(0)?;
        finish(&mut app, "suma  42")?;
        app.debug_command("stop", "")?;
        let start = Instant::now();
        while app.debug.connected() && start.elapsed() < Duration::from_secs(8) {
            app.debug_tick()?;
        }
        app.state.breaks.clear();
        app.open("b.py")?;
        app.goto(2);
        app.debug_command("break", "")?;
        app.launch_start(1)?;
        finish(&mut app, "x  21")?;
        assert!(app.launch_start(2).is_err());
        drop(app);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}

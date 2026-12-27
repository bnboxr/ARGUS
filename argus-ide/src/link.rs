//! Content-Length framed JSON transport to a local socket or an installed
//! program, with bounded queues.
use super::*;
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
        process::CommandExt,
    },
    process::{Child, Command, Stdio},
    sync::mpsc::{self, SyncSender, TryRecvError},
};
const LIMIT: usize = 8 * 1024 * 1024;
enum Wire {
    Unix(UnixStream),
    Tcp(TcpStream),
    Program(Child),
}
fn packet<R: BufRead>(r: &mut R) -> Result<Value> {
    let mut len = None;
    let mut total = 0;
    loop {
        let mut line = String::new();
        let n = r.by_ref().take(4097).read_line(&mut line)?;
        total += n;
        ensure!(
            n != 0 && total <= 8192 && line.ends_with('\n'),
            "Antet local invalid sau conexiune închisă"
        );
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((key, val)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("Content-Length") {
                ensure!(len.is_none(), "Lungime duplicată");
                len = Some(val.trim().parse::<usize>()?);
            }
        }
    }
    let n = len.context("Content-Length lipsește")?;
    ensure!((1..=LIMIT).contains(&n), "Mesaj prea mare");
    let mut buf = vec![0; n];
    r.read_exact(&mut buf)?;
    Ok(serde_json::from_slice(&buf)?)
}
pub struct Link {
    tx: SyncSender<Value>,
    rx: Receiver<Result<Value>>,
    stream: Wire,
    /// The project here and on the other computer.
    places: Option<(PathBuf, PathBuf)>,
}
/// Addresses may be written with or without percent signs, so they are parsed.
fn translate(v: Value, from: &Path, to: &Path) -> Value {
    let text = |s: String| -> String {
        if s.starts_with("file://") {
            let path = url::Url::parse(&s).ok().and_then(|u| u.to_file_path().ok());
            let new = path.and_then(|p| p.strip_prefix(from).ok().map(|r| if r.as_os_str().is_empty() { to.to_owned() } else { to.join(r) }));
            return new.and_then(|p| url::Url::from_file_path(p).ok()).map_or(s, String::from);
        }
        match (from.to_str(), to.to_str()) {
            (Some(a), Some(b)) if s.contains(a) => s.replace(a, b),
            _ => s,
        }
    };
    match v {
        Value::String(s) => Value::String(text(s)),
        Value::Array(a) => a.into_iter().map(|v| translate(v, from, to)).collect(),
        Value::Object(o) => o.into_iter().map(|(k, v)| (text(k), translate(v, from, to))).collect(),
        v => v,
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        use std::net::Shutdown::Both;
        let _ = match &mut self.stream {
            Wire::Tcp(s) => s.shutdown(Both),
            Wire::Unix(s) => s.shutdown(Both),
            Wire::Program(c) => {
                unsafe { libc::kill(-(c.id() as i32), libc::SIGKILL) };
                c.wait().map(|_| ())
            }
        };
    }
}
impl Link {
    pub fn new(addr: &str) -> Result<Self> {
        let stream = if Path::new(addr).is_absolute() {
            let m = fs::symlink_metadata(addr)?;
            ensure!(
                m.file_type().is_socket() && m.uid() == unsafe { libc::geteuid() },
                "Folosește propriul socket Unix"
            );
            Wire::Unix(UnixStream::connect(addr)?)
        } else {
            let a = addr
                .parse::<SocketAddr>()
                .context("Folosește o cale absolută sau 127.0.0.1:port")?;
            ensure!(a.ip().is_loopback() && a.port() > 0, "Doar servicii locale");
            Wire::Tcp(TcpStream::connect_timeout(&a, Duration::from_secs(2))?)
        };
        let (reader, writer): (Box<dyn Read + Send>, Box<dyn Write + Send>) = match &stream {
            Wire::Program(_) => unreachable!(),
            Wire::Unix(s) => {
                s.set_write_timeout(Some(Duration::from_secs(2)))?;
                (Box::new(s.try_clone()?), Box::new(s.try_clone()?))
            }
            Wire::Tcp(s) => {
                s.set_write_timeout(Some(Duration::from_secs(2)))?;
                (Box::new(s.try_clone()?), Box::new(s.try_clone()?))
            }
        };
        Ok(Self::start(stream, reader, writer))
    }
    /// Starts a program that speaks over its standard streams.
    pub fn program(exe: &Path, args: &[&str], dir: &Path) -> Result<Self> {
        let mut child = Command::new(exe)
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .with_context(|| format!("{} nu a pornit", exe.display()))?;
        let (reader, writer) = (child.stdout.take().unwrap(), child.stdin.take().unwrap());
        Ok(Self::start(Wire::Program(child), Box::new(reader), Box::new(writer)))
    }
    /// A program on another computer. Paths are translated in both directions.
    pub fn distant(args: &[String], dir: &Path, there: &str) -> Result<Self> {
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        let mut link = Self::program(Path::new("ssh"), &args, dir)?;
        link.places = Some((dir.into(), there.into()));
        Ok(link)
    }
    fn start(stream: Wire, reader: Box<dyn Read + Send>, mut writer: Box<dyn Write + Send>) -> Self {
        let (tx, queue) = mpsc::sync_channel::<Value>(24);
        let (feed, rx) = mpsc::sync_channel::<Result<Value>>(24);
        let err = feed.clone();
        std::thread::spawn(move || {
            for v in queue {
                let result = (|| -> Result<()> {
                    let bytes = serde_json::to_vec(&v)?;
                    ensure!(bytes.len() <= LIMIT, "Mesaj prea mare");
                    write!(writer, "Content-Length: {}\r\n\r\n", bytes.len())?;
                    writer.write_all(&bytes)?;
                    writer.flush()?;
                    Ok(())
                })();
                if let Err(e) = result {
                    let _ = err.send(Err(e));
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let mut reader = BufReader::new(reader);
            loop {
                let msg = packet(&mut reader);
                let end = msg.is_err();
                if feed.send(msg).is_err() || end {
                    break;
                }
            }
        });
        Self { stream, tx, rx, places: None }
    }
    pub fn send(&self, v: Value) -> Result<()> {
        let v = match &self.places {
            Some((here, there)) => translate(v, here, there),
            None => v,
        };
        self.tx
            .try_send(v)
            .map_err(|_| anyhow::anyhow!("Serviciul local nu poate primi cererea"))
    }
    pub fn poll(&self) -> Result<Option<Value>> {
        match self.rx.try_recv() {
            Ok(r) => match &self.places {
                Some((here, there)) => Ok(Some(translate(r?, there, here))),
                None => r.map(Some),
            },
            Err(TryRecvError::Empty) => Ok(None),
            _ => bail!("Serviciul local a închis conexiunea"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framed() {
        let mut b = &b"Content-Length: 2\r\n\r\n{}Content-Length: 2\r\n\r\n[]"[..];
        assert!(packet(&mut b).unwrap().is_object());
        assert!(packet(&mut b).unwrap().is_array());
        assert!(packet(&mut &b"Content-Length: 999999999\n\n"[..]).is_err());
    }
}

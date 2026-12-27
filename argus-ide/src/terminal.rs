use anyhow::{Context, Result};
use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
};

/// xterm 256-color palette + 24-bit colors; a pure function so tests do
/// not need to spawn a terminal child or touch the user filesystem.
fn ansi_rgb(color: vt100::Color, foreground: bool, bold: bool) -> [u8; 3] {
    const BASIC: [[u8; 3]; 16] = [
        [20, 24, 29],
        [205, 49, 49],
        [13, 188, 121],
        [229, 229, 16],
        [36, 114, 200],
        [188, 63, 188],
        [17, 168, 205],
        [204, 204, 204],
        [102, 102, 102],
        [241, 76, 76],
        [35, 209, 139],
        [245, 245, 67],
        [59, 142, 234],
        [214, 112, 214],
        [41, 184, 219],
        [255, 255, 255],
    ];
    let [r, g, b] = match color {
        vt100::Color::Default => {
            if foreground {
                [205, 218, 226]
            } else {
                [4, 6, 9]
            }
        }
        vt100::Color::Rgb(r, g, b) => [r, g, b],
        vt100::Color::Idx(index) => {
            let idx = index as usize;
            if idx < 16 {
                BASIC[if bold && foreground && idx < 8 {
                    idx + 8
                } else {
                    idx
                }]
            } else if idx < 232 {
                let i = idx - 16;
                let cube = |value: usize| {
                    if value == 0 {
                        0
                    } else {
                        (55 + 40 * value) as u8
                    }
                };
                [cube(i / 36), cube((i / 6) % 6), cube(i % 6)]
            } else {
                let gray = (8 + 10 * (idx - 232)) as u8;
                [gray, gray, gray]
            }
        }
    };
    if r > g && g > b && r.saturating_sub(b) > 32 && g.saturating_sub(b) > 10 {
        [b, g.max(120), r]
    } else {
        [r, g, b]
    }
}

/// A grid of styled *runs*, not ANSI escape bytes or a free-form text field.
/// Runs preserve foreground/background, inverse, 24-bit SGR, underline and
/// wide-character column widths. The native UI renders these as cells.
fn screen_viewport(screen: &vt100::Screen, rows: u16, cols: u16) -> Value {
    let mut runs = Vec::new();
    let cursor = screen.cursor_position();
    for row in 0..rows.min(120) {
        let mut pending: Option<(u16, u16, String, [u8; 3], [u8; 3], bool, bool, bool)> = None;
        let flush =
            |out: &mut Vec<Value>,
             run: Option<(u16, u16, String, [u8; 3], [u8; 3], bool, bool, bool)>| {
                if let Some((column, columns, text, fg, bg, bold, italic, underline)) = run {
                    if !text.trim().is_empty()
                        || bg != [4, 6, 9]
                        || fg != [205, 218, 226]
                        || underline
                    {
                        out.push(json!({"row":row,"column":column,"columns":columns,
                        "text":text,"fg":fg,"bg":bg,"bold":bold,
                        "italic":italic,"underline":underline}));
                    }
                }
            };
        let mut column = 0;
        while column < cols.min(300) {
            let Some(cell) = screen.cell(row, column) else {
                break;
            };
            let bold = cell.bold();
            let italic = cell.italic();
            let underline = cell.underline();
            let mut fg = ansi_rgb(cell.fgcolor(), true, bold);
            let mut bg = ansi_rgb(cell.bgcolor(), false, false);
            if cell.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }
            let is_cursor = !screen.hide_cursor() && cursor == (row, column);
            if is_cursor {
                std::mem::swap(&mut fg, &mut bg);
            }
            let width = if cell.is_wide() && column + 1 < cols {
                2
            } else {
                1
            };
            let glyph = if cell.has_contents() {
                cell.contents()
            } else {
                " ".to_owned()
            };
            if let Some((_, ref mut count, ref mut text, f, b, weight, italic_style, line_style)) =
                pending
            {
                if (f, b, weight, italic_style, line_style) == (fg, bg, bold, italic, underline) {
                    *count += width;
                    text.push_str(&glyph);
                    column += width;
                    continue;
                }
            }
            flush(&mut runs, pending.take());
            pending = Some((column, width, glyph, fg, bg, bold, italic, underline));
            column += width;
        }
        flush(&mut runs, pending.take());
    }
    json!({"rows":rows,"cols":cols,"runs":runs,
        "cursor":{"row":cursor.0,"column":cursor.1,"visible":!screen.hide_cursor()},
        "alternate":screen.alternate_screen(),
        "application_cursor":screen.application_cursor(),
        "bracketed_paste":screen.bracketed_paste(),
        "mouse_enabled":screen.mouse_protocol_mode()!=vt100::MouseProtocolMode::None
            && screen.mouse_protocol_encoding()==vt100::MouseProtocolEncoding::Sgr})
}

/// XTerm SGR (1006) mouse protocol. All coordinates are one-based on the wire,
/// and deliberately bounded by the PTY's actual viewport. No shell involved.
#[cfg(test)]
fn mouse_click_sgr(row: u16, col: u16) -> Vec<u8> {
    format!(
        "\x1b[<0;{};{}M\x1b[<0;{};{}m",
        col + 1,
        row + 1,
        col + 1,
        row + 1
    )
    .into_bytes()
}

/// XTerm SGR-1006 mouse events.  The caller supplies the *actual* mouse
/// button and action; a simulated click would lose drag selection, scrolling,
/// and separate press/release events needed by tmux, vim, and ncurses.
/// `modifiers` follows XTerm bits: Shift=4, Alt=8, Ctrl=16.
fn mouse_sgr_event(row: u16, col: u16, action: &str, button: u8, modifiers: u8) -> Result<Vec<u8>> {
    if modifiers & !28 != 0 || button > 2 && !action.starts_with("wheel_") {
        anyhow::bail!("Invalid XTerm mouse modifiers or button");
    }
    let code: u8 = match action {
        "down" => button,
        "up" => 3, // SGR uses 'm' terminator for release
        "move" => 32 + button,
        "hover" => 35, // motion without pressed button (DECSET 1003)
        "wheel_up" => 64,
        "wheel_down" => 65,
        "wheel_left" => 66,
        "wheel_right" => 67,
        _ => anyhow::bail!("Unknown XTerm mouse action"),
    };
    let suffix = if action == "up" { 'm' } else { 'M' };
    Ok(format!(
        "\x1b[<{};{};{}{}",
        code + modifiers,
        col as u32 + 1,
        row as u32 + 1,
        suffix
    )
    .into_bytes())
}

/// XTerm CSI modifier encoding (1 + Shift + 2*Alt + 4*Ctrl).
/// Special keys are not shell text: applications such as neovim and tmux
/// rely on these byte sequences to distinguish modified arrows and F keys.
fn modified_key(token: &str) -> Option<Vec<u8>> {
    let (mods, key) = token.rsplit_once(':')?;
    let mut mask = 0u8;
    for modifier in mods.split(':') {
        let bit = match modifier {
            "SHIFT" => 1,
            "ALT" => 2,
            "CTRL" => 4,
            _ => return None,
        };
        if mask & bit != 0 {
            return None;
        }
        mask |= bit;
    }
    if mask == 0 {
        return None;
    }
    let xterm = 1 + mask;
    let suffix = match key {
        "UP" => Some("A"),
        "DOWN" => Some("B"),
        "RIGHT" => Some("C"),
        "LEFT" => Some("D"),
        "HOME" => Some("H"),
        "END" => Some("F"),
        "F1" => Some("P"),
        "F2" => Some("Q"),
        "F3" => Some("R"),
        "F4" => Some("S"),
        _ => None,
    };
    if let Some(code) = suffix {
        return Some(format!("\x1b[1;{xterm}{code}").into_bytes());
    }
    let number = match key {
        "INSERT" => 2,
        "DELETE" => 3,
        "PAGEUP" => 5,
        "PAGEDOWN" => 6,
        "F5" => 15,
        "F6" => 17,
        "F7" => 18,
        "F8" => 19,
        "F9" => 20,
        "F10" => 21,
        "F11" => 23,
        "F12" => 24,
        _ => return None,
    };
    Some(format!("\x1b[{number};{xterm}~").into_bytes())
}

/// Standard VT control chords including combined Alt+Ctrl.  These are
/// encoded as key input, never passed to a shell as a textual command.
fn control_chord(key: &str) -> Option<u8> {
    if key.eq_ignore_ascii_case("SPACE") || key == "@" {
        return Some(0);
    }
    let mut ch = key.chars();
    let c = ch.next()?;
    if ch.next().is_some() {
        return None;
    }
    let upper = c.to_ascii_uppercase();
    if upper.is_ascii_uppercase() {
        return Some(upper as u8 - b'A' + 1);
    }
    match c {
        '[' => Some(27),
        '\\' => Some(28),
        ']' => Some(29),
        '^' => Some(30),
        '_' => Some(31),
        '?' => Some(127),
        _ => None,
    }
}

/// Bracketed-paste markers are emitted only when the application has requested
/// DECSET 2004. In normal shell mode a multiline paste is rejected rather than
/// executing an unreviewed batch of commands. Escape sequences in pasted text
/// are rejected even inside the bracketed payload to prevent forged 201~ ends.
fn encode_paste(text: &str, bracketed: bool) -> Result<Vec<u8>> {
    if text.is_empty() || text.len() > 64 * 1024 {
        anyhow::bail!("Paste must contain between 1 and 65536 UTF-8 bytes");
    }
    if text
        .chars()
        .any(|ch| (ch.is_control() && ch != '\t' && ch != '\n' && ch != '\r') || ch == '\u{009b}')
    {
        anyhow::bail!("Terminal escape/control bytes are not allowed in paste");
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if !bracketed && normalized.contains('\n') {
        anyhow::bail!("Multiline paste requires terminal bracketed-paste mode");
    }
    let body = normalized.replace('\n', "\r");
    if bracketed {
        Ok(format!("\x1b[200~{}\x1b[201~", body).into_bytes())
    } else {
        Ok(body.into_bytes())
    }
}

/// XTerm OSC52 output can request a clipboard write. Unlike traditional
/// terminals, ARGUS NEVER writes clipboard data on behalf of a PTY process.
/// Only a bounded, validated UTF-8 OFFER is retained for explicit Core/UI
/// approval. Clipboard queries are ignored (never disclose host contents).
#[derive(Default)]
struct OscPolicy {
    state: u8, // 0 normal, 1 saw ESC, 2 OSC payload
    buffer: Vec<u8>,
    escape: bool,
    overflow: bool,
}

fn decode_clipboard64(value: &str) -> Option<String> {
    if value.is_empty() || value.len() > 32768 || value.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(value.len() / 4 * 3);
    let quartet_count = value.len() / 4;
    for (index, chunk) in value.as_bytes().chunks_exact(4).enumerate() {
        let decode = |v: u8| -> Option<u8> {
            match v {
                b'A'..=b'Z' => Some(v - b'A'),
                b'a'..=b'z' => Some(v - b'a' + 26),
                b'0'..=b'9' => Some(v - b'0' + 52),
                b'+' => Some(62),
                b'/' => Some(63),
                _ => None,
            }
        };
        let a = decode(chunk[0])?;
        let b = decode(chunk[1])?;
        if chunk[2] == b'=' && chunk[3] != b'=' {
            return None;
        }
        let pad = if chunk[2] == b'=' {
            2
        } else if chunk[3] == b'=' {
            1
        } else {
            0
        };
        if pad > 0 && index + 1 != quartet_count {
            // padding belongs only to final quartet
            return None;
        }
        let c = if pad == 2 { 0 } else { decode(chunk[2])? };
        let d = if pad > 0 { 0 } else { decode(chunk[3])? };
        if pad == 2 && (b & 0x0F) != 0 || pad == 1 && (c & 0x03) != 0 {
            return None;
        }
        out.push((a << 2) | (b >> 4));
        if pad < 2 {
            out.push((b << 4) | (c >> 2));
        }
        if pad == 0 {
            out.push((c << 6) | d);
        }
    }
    let text = String::from_utf8(out).ok()?;
    if text.len() > 16384
        || text
            .chars()
            .any(|ch| ch == '\0' || ch == '\u{001b}' || ch == '\u{009b}')
    {
        return None;
    }
    Some(text)
}

impl OscPolicy {
    fn feed(&mut self, chunk: &[u8], offered: &mut Option<String>) -> Vec<u8> {
        let mut clean = Vec::with_capacity(chunk.len());
        for &byte in chunk {
            match self.state {
                0 => {
                    if byte == 0x1b {
                        self.state = 1;
                    } else {
                        clean.push(byte);
                    }
                }
                1 => {
                    if byte == b']' {
                        self.state = 2;
                        self.escape = false;
                        self.overflow = false;
                        self.buffer.clear();
                    } else {
                        clean.push(0x1b);
                        if byte == 0x1b {
                            self.state = 1;
                        } else {
                            clean.push(byte);
                            self.state = 0;
                        }
                    }
                }
                _ => {
                    if byte == 0x07 || self.escape && byte == b'\\' {
                        let terminated = byte;
                        if !self.overflow && self.buffer.starts_with(b"52;") {
                            let content = &self.buffer[3..];
                            if let Some(sep) = content.iter().position(|v| *v == b';') {
                                if sep == 1 && matches!(content[0], b'c' | b'p' | b's') {
                                    if let Ok(encoded) = std::str::from_utf8(&content[sep + 1..]) {
                                        if let Some(value) = decode_clipboard64(encoded) {
                                            *offered = Some(value);
                                        }
                                    }
                                }
                            }
                        } else if !self.overflow && self.buffer.len() <= 8192 {
                            // Preserve ordinary terminal-title and color OSC messages.
                            clean.extend_from_slice(b"\x1b]");
                            clean.extend_from_slice(&self.buffer);
                            if self.escape {
                                clean.push(0x1b);
                            }
                            clean.push(terminated);
                        }
                        self.buffer.clear();
                        self.escape = false;
                        self.overflow = false;
                        self.state = 0;
                    } else if self.escape {
                        if self.buffer.len() < 32768 {
                            self.buffer.push(0x1b);
                        } else {
                            self.overflow = true;
                        }
                        if byte == 0x1b {
                            self.escape = true;
                        } else {
                            if self.buffer.len() < 32768 {
                                self.buffer.push(byte);
                            } else {
                                self.overflow = true;
                            }
                            self.escape = false;
                        }
                    } else if byte == 0x1b {
                        self.escape = true;
                    } else if self.buffer.len() < 32768 {
                        self.buffer.push(byte);
                    } else {
                        self.overflow = true;
                    }
                }
            }
        }
        clean
    }
}

pub struct Terminal {
    pub parser: Arc<Mutex<vt100::Parser>>,
    revision: Arc<AtomicU64>,
    clipboard_offer: Arc<Mutex<Option<String>>>,
    pub track: Arc<Mutex<crate::shell::Track>>,
    held_button: Option<u8>,
    last_motion_cell: Option<(u16, u16)>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    pub alive: bool,
    pub size: (u16, u16),
    pub error: Option<String>,
}
impl Terminal {
    #[cfg(test)]
    pub fn spawn(path: &Path) -> Result<Self> {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
        Self::start(path, &shell, vec!["-i".into()], vec![])
    }
    /// A shell that also reports where every command starts and ends.
    pub fn spawn_shell(path: &Path, shell: &str, home: &Path) -> Result<Self> {
        let (args, vars) = crate::shell::setup(shell, home)?;
        Self::start(path, shell, args, vars)
    }
    pub(crate) fn start(path: &Path, shell: &str, args: Vec<String>, vars: Vec<(&'static str, String)>) -> Result<Self> {
        let pair = portable_pty::native_pty_system().openpty(PtySize {
            rows: 24,
            cols: 100,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        let mut command = CommandBuilder::new(shell);
        command.args(args);
        command.cwd(path);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("ARGUS_TERMINAL", "1");
        for (k, v) in vars {
            command.env(k, v);
        }
        let child = pair.slave.spawn_command(command)?;
        let killer = child.clone_killer();
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let parser = Arc::new(Mutex::new(vt100::Parser::new(24, 100, 10000)));
        let out = parser.clone();
        let revision = Arc::new(AtomicU64::new(0));
        let output_revision = revision.clone();
        let clipboard_offer = Arc::new(Mutex::new(None));
        let received_offer = clipboard_offer.clone();
        let track = Arc::new(Mutex::new(crate::shell::Track::default()));
        let marks = track.clone();
        thread::spawn(move || {
            let mut osc = OscPolicy::default();
            let mut bytes = [0u8; 16384];
            loop {
                match reader.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut offered = None;
                        let sanitized = osc.feed(&bytes[..n], &mut offered);
                        if let Some(text) = offered {
                            *received_offer.lock().unwrap() = Some(text);
                        }
                        if !sanitized.is_empty() {
                            marks.lock().unwrap().feed(&sanitized);
                            out.lock().unwrap().process(&sanitized);
                        }
                        output_revision.fetch_add(1, Ordering::Release);
                    }
                }
            }
        });
        Ok(Self {
            parser,
            revision,
            clipboard_offer,
            track,
            held_button: None,
            last_motion_cell: None,
            master: pair.master,
            writer,
            child,
            killer,
            alive: true,
            size: (24, 100),
            error: None,
        })
    }
    /// Translate native UI keystrokes to xterm-compatible PTY bytes. Only a
    /// bounded key token is accepted; no shell invocation or fake command echo.
    pub fn key(&mut self, token: &str) -> Result<()> {
        // Applications such as vim and htop request DECCKM (CSI ? 1 h),
        // changing arrow/Home/End sequences from CSI to SS3.
        let application_cursor = self.parser.lock().unwrap().screen().application_cursor();
        let payload: Vec<u8> = match token {
            "ENTER" => b"\r".to_vec(),
            "TAB" => b"\t".to_vec(),
            "BACKSPACE" => b"\x7f".to_vec(),
            "ESC" => b"\x1b".to_vec(),
            "UP" => {
                if application_cursor {
                    b"\x1bOA".to_vec()
                } else {
                    b"\x1b[A".to_vec()
                }
            }
            "DOWN" => {
                if application_cursor {
                    b"\x1bOB".to_vec()
                } else {
                    b"\x1b[B".to_vec()
                }
            }
            "RIGHT" => {
                if application_cursor {
                    b"\x1bOC".to_vec()
                } else {
                    b"\x1b[C".to_vec()
                }
            }
            "LEFT" => {
                if application_cursor {
                    b"\x1bOD".to_vec()
                } else {
                    b"\x1b[D".to_vec()
                }
            }
            "HOME" => {
                if application_cursor {
                    b"\x1bOH".to_vec()
                } else {
                    b"\x1b[H".to_vec()
                }
            }
            "END" => {
                if application_cursor {
                    b"\x1bOF".to_vec()
                } else {
                    b"\x1b[F".to_vec()
                }
            }
            "PAGEUP" => b"\x1b[5~".to_vec(),
            "PAGEDOWN" => b"\x1b[6~".to_vec(),
            "DELETE" => b"\x1b[3~".to_vec(),
            "INSERT" => b"\x1b[2~".to_vec(),
            "SHIFT:TAB" => b"\x1b[Z".to_vec(),
            "F1" => b"\x1bOP".to_vec(),
            "F2" => b"\x1bOQ".to_vec(),
            "F3" => b"\x1bOR".to_vec(),
            "F4" => b"\x1bOS".to_vec(),
            "F5" => b"\x1b[15~".to_vec(),
            "F6" => b"\x1b[17~".to_vec(),
            "F7" => b"\x1b[18~".to_vec(),
            "F8" => b"\x1b[19~".to_vec(),
            "F9" => b"\x1b[20~".to_vec(),
            "F10" => b"\x1b[21~".to_vec(),
            "F11" => b"\x1b[23~".to_vec(),
            "F12" => b"\x1b[24~".to_vec(),
            "CTRL:SPACE" => vec![0],
            _ => {
                if let Some(bytes) = modified_key(token) {
                    bytes
                } else if let Some(key) = token.strip_prefix("CTRL:ALT:") {
                    let c = control_chord(key).context("Invalid Ctrl+Alt key")?;
                    vec![0x1b, c]
                } else if let Some(key) = token.strip_prefix("ALT:CTRL:") {
                    let c = control_chord(key).context("Invalid Alt+Ctrl key")?;
                    vec![0x1b, c]
                } else if let Some(key) = token.strip_prefix("CTRL:") {
                    vec![control_chord(key).context("Control key unsupported")?]
                } else if let Some(key) = token.strip_prefix("ALT:") {
                    if key.is_empty() || key.len() > 16 || key.chars().any(|c| c.is_control()) {
                        anyhow::bail!("Invalid Alt keyboard text");
                    }
                    let mut bytes = vec![0x1b];
                    bytes.extend_from_slice(key.as_bytes());
                    bytes
                } else {
                    if token.is_empty()
                        || token.len() > 4096
                        || token.chars().any(|c| c.is_control())
                    {
                        anyhow::bail!("Invalid PTY keyboard text");
                    }
                    token.as_bytes().to_vec()
                }
            }
        };
        self.input(&payload)
    }
    /// Paste text through the PTY with the negotiated xterm input mode.
    pub fn paste(&mut self, text: &str) -> Result<()> {
        let bracketed = self.parser.lock().unwrap().screen().bracketed_paste();
        let payload = encode_paste(text, bracketed)?;
        self.input(&payload)
    }
    /// Dispatch SGR mouse events only when the PTY requested them.  The
    /// negotiated DEC mode determines whether press, release, drag or hover
    /// can be sent, instead of blindly forwarding GUI pointer events.
    pub fn mouse_event(
        &mut self,
        row: u16,
        col: u16,
        action: &str,
        button: u8,
        modifiers: u8,
    ) -> Result<bool> {
        if row >= self.size.0 || col >= self.size.1 {
            return Ok(false);
        }
        let mode = {
            let parser = self.parser.lock().unwrap();
            let screen = parser.screen();
            if screen.mouse_protocol_encoding() != vt100::MouseProtocolEncoding::Sgr {
                return Ok(false);
            }
            screen.mouse_protocol_mode()
        };
        if mode == vt100::MouseProtocolMode::None {
            return Ok(false);
        }
        let enabled = match action {
            "down" => true,
            "up" => mode != vt100::MouseProtocolMode::Press,
            "move" => {
                matches!(
                    mode,
                    vt100::MouseProtocolMode::ButtonMotion | vt100::MouseProtocolMode::AnyMotion
                ) && self.held_button.is_some()
            }
            "hover" => mode == vt100::MouseProtocolMode::AnyMotion,
            "wheel_up" | "wheel_down" | "wheel_left" | "wheel_right" => true,
            _ => anyhow::bail!("Unknown mouse action"),
        };
        if !enabled {
            // The X10 press-only protocol does not encode releases, but our
            // local held-button state still has to be reset on physical up.
            if action == "up" {
                self.held_button = None;
                self.last_motion_cell = None;
            }
            return Ok(false);
        }
        let effective_button = match action {
            "move" => self.held_button.unwrap_or(button),
            "up" => self.held_button.unwrap_or(button),
            _ => button,
        };
        if matches!(action, "move" | "hover") && self.last_motion_cell == Some((row, col)) {
            return Ok(false);
        }
        let encoded = mouse_sgr_event(row, col, action, effective_button, modifiers)?;
        self.input(&encoded)?;
        match action {
            "down" => {
                self.held_button = Some(button);
                self.last_motion_cell = None;
            }
            "up" => {
                self.held_button = None;
                self.last_motion_cell = None;
            }
            "move" | "hover" => self.last_motion_cell = Some((row, col)),
            _ => {}
        }
        Ok(true)
    }
    /// Legacy click RPC remains compatible with callers using down+up.
    pub fn click(&mut self, row: u16, col: u16) -> Result<bool> {
        let down = self.mouse_event(row, col, "down", 0, 0)?;
        let up = self.mouse_event(row, col, "up", 0, 0)?;
        Ok(down || up)
    }
    /// Reading clipboard content requires an explicit user-initiated RPC.
    pub fn clipboard_offer_pending(&self) -> bool {
        self.clipboard_offer.lock().unwrap().is_some()
    }
    pub fn take_clipboard_offer(&mut self) -> Option<String> {
        self.clipboard_offer.lock().unwrap().take()
    }
    pub fn viewport(&self) -> Value {
        let parser = self.parser.lock().unwrap();
        screen_viewport(parser.screen(), self.size.0, self.size.1)
    }
    /// Includes real PTY bytes, resize and scroll; no parser serialization.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
    pub fn input(&mut self, text: &[u8]) -> Result<()> {
        self.writer.write_all(text)?;
        self.writer.flush()?;
        Ok(())
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.clamp(2, 120);
        let cols = cols.clamp(10, 300);
        if self.size != (rows, cols) {
            self.revision.fetch_add(1, Ordering::Release);
            self.size = (rows, cols);
            self.last_motion_cell = None;
            self.parser.lock().unwrap().set_size(rows, cols);
            if let Err(err) = self.master.resize(PtySize {
                rows,
                cols,
                pixel_height: 0,
                pixel_width: 0,
            }) {
                self.error = Some(err.to_string());
            }
        }
    }
    pub fn poll(&mut self) {
        if let Ok(Some(exit)) = self.child.try_wait() {
            self.alive = false;
            self.error = Some(format!("Shell închis: {exit:?}"));
        }
    }
    pub fn pid(&self) -> Option<u32> {
        self.child.process_id()
    }
    pub fn scroll(&mut self, lines: i32) {
        let mut p = self.parser.lock().unwrap();
        let old = p.screen().scrollback() as i32;
        p.set_scrollback((old + lines).max(0) as usize);
        self.revision.fetch_add(1, Ordering::Release);
    }
    pub fn clear_scrollback(&mut self) {
        self.parser.lock().unwrap().set_scrollback(0);
        self.revision.fetch_add(1, Ordering::Release);
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.killer.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod viewport_tests {
    use super::*;
    #[test]
    fn renderer_keeps_indexed_truecolor_and_inverted_cells() {
        let mut parser = vt100::Parser::new(3, 30, 0);
        parser.process(b"plain \x1b[31mRED\x1b[0m \x1b[38;2;22;33;44mRGB\x1b[7m!");
        let frame = screen_viewport(parser.screen(), 3, 30);
        let spans = frame["runs"].as_array().unwrap();
        assert!(spans
            .iter()
            .any(|r| r["text"] == "RED" && r["fg"] == json!([205, 49, 49])));
        assert!(spans
            .iter()
            .any(|r| r["text"] == "RGB" && r["fg"] == json!([22, 33, 44])));
        assert!(spans
            .iter()
            .any(|r| r["text"].as_str().unwrap_or("").contains('!')));
    }
    #[test]
    fn renderer_does_not_emit_default_blank_background() {
        let parser = vt100::Parser::new(2, 10, 0);
        let frame = screen_viewport(parser.screen(), 2, 10);
        // The initial visible cursor is intentionally rendered as one cell.
        let runs = frame["runs"].as_array().unwrap();
        assert!(runs.len() <= 1);
        assert!(runs.iter().all(|run| run["columns"] == 1));
    }
}

#[cfg(test)]
mod input_protocol_tests {
    use super::*;
    #[test]
    fn paste_requires_bracketed_mode_for_multiline() {
        assert!(encode_paste("first\nsecond", false).is_err());
        assert_eq!(
            encode_paste("first\nsecond", true).unwrap(),
            b"\x1b[200~first\rsecond\x1b[201~"
        );
        assert!(encode_paste("\x1b[201~", true).is_err());
        assert!(encode_paste("hello\0world", true).is_err());
        assert_eq!(encode_paste("simple", false).unwrap(), b"simple");
    }
    #[test]
    fn sgr_mouse_click_is_one_based_and_releases() {
        assert_eq!(mouse_click_sgr(0, 0), b"\x1b[<0;1;1M\x1b[<0;1;1m");
        assert_eq!(mouse_click_sgr(8, 27), b"\x1b[<0;28;9M\x1b[<0;28;9m");
    }
    #[test]
    fn xterm_modifier_sequences_preserve_key_combinations() {
        assert_eq!(modified_key("SHIFT:UP").unwrap(), b"\x1b[1;2A");
        assert_eq!(modified_key("CTRL:RIGHT").unwrap(), b"\x1b[1;5C");
        assert_eq!(modified_key("CTRL:ALT:SHIFT:F12").unwrap(), b"\x1b[24;8~");
        assert!(modified_key("CTRL:CTRL:UP").is_none());
        assert!(modified_key("CTRL:UNKNOWN").is_none());
    }
    #[test]
    fn sgr_mouse_motion_wheel_and_modifier_encoding() {
        assert_eq!(
            mouse_sgr_event(0, 0, "down", 0, 0).unwrap(),
            b"\x1b[<0;1;1M"
        );
        assert_eq!(mouse_sgr_event(2, 3, "up", 0, 0).unwrap(), b"\x1b[<3;4;3m");
        assert_eq!(
            mouse_sgr_event(2, 3, "move", 0, 4).unwrap(),
            b"\x1b[<36;4;3M"
        );
        assert_eq!(
            mouse_sgr_event(2, 3, "wheel_down", 0, 16).unwrap(),
            b"\x1b[<81;4;3M"
        );
        assert_eq!(
            mouse_sgr_event(2, 3, "hover", 0, 0).unwrap(),
            b"\x1b[<35;4;3M"
        );
        assert!(mouse_sgr_event(0, 0, "malformed", 0, 0).is_err());
        assert!(mouse_sgr_event(0, 0, "down", 3, 0).is_err());
        assert!(mouse_sgr_event(0, 0, "down", 0, 128).is_err());
    }
    #[test]
    fn vt_control_chords_are_explicitly_bounded() {
        assert_eq!(control_chord("c"), Some(3));
        assert_eq!(control_chord("SPACE"), Some(0));
        assert_eq!(control_chord("\\"), Some(28));
        assert_eq!(control_chord("_"), Some(31));
        assert_eq!(control_chord("?"), Some(127));
        assert_eq!(control_chord("two characters"), None);
    }
    #[test]
    fn terminal_modes_follow_application_not_mock_state() {
        let mut p = vt100::Parser::new(24, 80, 100);
        assert!(!p.screen().bracketed_paste());
        p.process(b"\x1b[?2004h\x1b[?1h\x1b[?1000h\x1b[?1006h");
        assert!(p.screen().bracketed_paste());
        assert!(p.screen().application_cursor());
        assert!(p.screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None);
    }
}

#[cfg(test)]
mod osc52_tests {
    use super::*;
    #[test]
    fn osc52_offer_requires_confirmation_not_direct_clipboard() {
        let mut policy = OscPolicy::default();
        let mut offer = None;
        assert!(policy.feed(b"plain \x1b]52;c;aGV", &mut offer) == b"plain ");
        assert!(offer.is_none());
        assert!(policy.feed(b"sbG8=\x07 end", &mut offer) == b" end");
        assert_eq!(offer.as_deref(), Some("hello"));
    }
    #[test]
    fn queries_and_invalid_base64_are_refused() {
        let mut policy = OscPolicy::default();
        let mut offer = None;
        policy.feed(b"\x1b]52;c;?\x07", &mut offer);
        policy.feed(b"\x1b]52;c;invalid!\x07", &mut offer);
        assert!(offer.is_none());
        assert!(decode_clipboard64("aGVsbG8=").as_deref() == Some("hello"));
        assert!(decode_clipboard64("YQ==YQ==").is_none());
    }
    #[test]
    fn other_osc_and_normal_ansi_are_not_erased() {
        let mut policy = OscPolicy::default();
        let mut offer = None;
        let bytes = policy.feed(b"\x1b[31mred\x1b]0;title\x07", &mut offer);
        assert_eq!(bytes, b"\x1b[31mred\x1b]0;title\x07");
    }
}

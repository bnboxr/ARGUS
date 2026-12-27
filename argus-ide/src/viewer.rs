use super::*;
use window::{label, pop};
unsafe extern "C" {
    fn arg_pdf(data: *const u8, len: usize, page: i32, out: *mut u8, w: i32, h: i32) -> i32;
}
#[derive(Default)]
pub struct ViewFile {
    zoom: i32,
    pan: [f64; 2],
    size: [usize; 2],
    encoding: &'static str,
    pub name: String,
    data: Vec<u8>,
    pixels: Vec<u8>,
    rows: Vec<Vec<String>>,
    first: usize,
    col: usize,
    total: usize,
}
fn table(text: &str, separator: char) -> Result<Vec<Vec<String>>> {
    let mut in_quotes = false;
    let mut iter = text.trim_start_matches('\u{feff}').chars().peekable();
    let (mut rows, mut row, mut value) = (Vec::new(), Vec::new(), String::new());
    let mut cells = 0;
    while let Some(c) = iter.next() {
        if c == '"' && in_quotes && iter.peek() == Some(&'"') {
            iter.next();
            value.push('"')
        } else if c == '"' && (in_quotes || value.is_empty()) {
            in_quotes = !in_quotes
        } else if !in_quotes && (c == separator || c == '\n' || c == '\r') {
            row.push(std::mem::take(&mut value));
            cells += 1;
            ensure!(cells <= 500_000, "Peste 500 000 de celule");
            if c != separator {
                if c == '\r' && iter.peek() == Some(&'\n') {
                    iter.next();
                }
                rows.push(std::mem::take(&mut row))
            }
        } else {
            value.push(if matches!(c, '\n' | '\r') { ' ' } else { c })
        }
    }
    ensure!(!in_quotes, "Câmp cu ghilimele neînchise");
    if !value.is_empty() || !row.is_empty() {
        row.push(value);
        rows.push(row)
    }
    Ok(rows)
}
impl ViewFile {
    fn raster(&mut self, idx: usize) -> Result<()> {
        let mut pixels = vec![0; 1280 * 1640 * 4];
        let count = unsafe {
            arg_pdf(
                self.data.as_ptr(),
                self.data.len(),
                idx as i32,
                pixels.as_mut_ptr(),
                1280,
                1640,
            )
        };
        ensure!(
            count != -1,
            "Instalează biblioteca nativă libpoppler-glib.so.8 pentru PDF"
        );
        ensure!(count > 0, "Pagină protejată sau PDF invalid");
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2)
        }
        self.first = idx;
        self.total = count as usize;
        self.pixels = pixels;
        self.size = [1280, 1640];
        self.pan = [0.; 2];
        Ok(())
    }
    pub fn draw(&self, r: R, hit: &mut Vec<Hit>) {
        let R(x, y, w, h) = r;
        hit.push((r, "view".into()));
        let scale = 2f64.powf(self.zoom as f64 / 4.);
        let cols = ((w - 12.) / 10.).clamp(16., 33.);
        let tag = format!("{} · {} · {:.0}%", self.name, self.encoding, scale * 100.);
        label(
            x + 12.,
            y + 28.,
            &tag,
            13.,
            2,
            0xececec,
            (w - 10. * cols - 92.).max(0.),
        );
        label(
            x + w - 10. * cols - 78.,
            y + 28.,
            &format!("{}/{}", self.first + 1, self.total),
            13.,
            1,
            0xb2b2b2,
            101.,
        );
        for (i, (key, s)) in [
            ("−", "viewpage:smaller"),
            ("⊙", "viewpage:fit"),
            ("+", "viewpage:larger"),
            ("‹", "viewpage:previous"),
            ("›", "viewpage:next"),
            ("←", "viewpage:left"),
            ("→", "viewpage:right"),
            ("↑", "viewpage:up"),
            ("↓", "viewpage:down"),
            ("×", "viewclose"),
        ]
        .into_iter()
        .enumerate()
        {
            let b = R(x + w - 4. - (10 - i) as f64 * cols, y + 8., cols - 3., 30.);
            b.fill(5., 0x868686, 0.2);
            label(b.0 + 7., y + 29., key, 15., 0, 0xc4c4c4, 23.);
            hit.push((b, s.into()))
        }
        let body = R(x + 10., y + 47., w - 20., h - 56.);
        body.clip();
        if self.pixels.is_empty() {
            let lh = 26. * scale;
            let col = 170. * scale;
            for (i, row) in self
                .rows
                .iter()
                .enumerate()
                .skip(self.first)
                .take((body.3 / lh) as usize + 1)
            {
                let yy = body.1 + (i - self.first) as f64 * lh;
                R(body.0, yy, body.2, lh - 1.).fill(
                    0.,
                    if i == 0 { 0xc3c3c3 } else { 0x909090 },
                    if i == 0 {
                        0.12
                    } else if i % 2 == 0 {
                        0.07
                    } else {
                        0.02
                    },
                );
                label(
                    body.0 + 5.,
                    yy + 18. * scale,
                    &(i + 1).to_string(),
                    12. * scale,
                    1,
                    0xacacac,
                    52.,
                );
                for (k, cell) in row
                    .iter()
                    .skip(self.col)
                    .take((body.2 / col) as usize + 1)
                    .enumerate()
                {
                    let tx = body.0 + 60. + k as f64 * col;
                    R(tx - 6., yy, 1., lh - 1.).fill(0., 0xadadad, 0.23);
                    label(
                        tx,
                        yy + 18. * scale,
                        &cell.chars().take(100).collect::<String>(),
                        13. * scale,
                        0,
                        if i == 0 { 0xd5d5d5 } else { 0xe4e4e4 },
                        col - 12.,
                    )
                }
            }
        } else {
            let [iw, ih] = self.size;
            let factor = (body.2 / iw as f64).min(body.3 / ih as f64) * scale;
            let (w, h) = (factor * iw as f64, factor * ih as f64);
            let shift = |space: f64, len: f64, pos: f64| {
                (space - len) * 0.5 - (len - space).max(0.) * 0.5 * pos
            };
            R(
                body.0 + shift(body.2, w, self.pan[0]),
                body.1 + shift(body.3, h, self.pan[1]),
                w,
                h,
            )
            .rgba(&self.pixels, iw, ih)
        }
        pop()
    }
}
fn decode(raw: Vec<u8>) -> Result<(String, &'static str)> {
    let (text, code) = match raw.as_slice() {
        [0xff, 0xfe, b @ ..] | [0xfe, 0xff, b @ ..] => {
            ensure!(b.len() % 2 == 0, "UTF-16 incomplet");
            let little = raw[0] == 0xff;
            let v = b
                .chunks_exact(2)
                .map(|p| {
                    if little {
                        u16::from_le_bytes([p[0], p[1]])
                    } else {
                        u16::from_be_bytes([p[0], p[1]])
                    }
                })
                .collect::<Vec<_>>();
            (
                String::from_utf16(&v)?,
                if little { "UTF-16LE" } else { "UTF-16BE" },
            )
        }
        _ => {
            let mut text = String::from_utf8(raw).context("Codificare necunoscută")?;
            let bom = text.starts_with('\u{feff}');
            if bom {
                text.remove(0);
            }
            (text, if bom { "UTF-8 BOM" } else { "UTF-8" })
        }
    };
    ensure!(!text.contains('\0'), "Date binare");
    Ok((text, code))
}
fn cell_value(v: &serde_json::Value) -> String {
    if let Some(a) = v.as_array() {
        a.iter().filter_map(|s| s.as_str()).collect()
    } else {
        v.as_str().unwrap_or("").into()
    }
}
fn notebook(text: &str) -> Result<Vec<Vec<String>>> {
    let data: serde_json::Value = serde_json::from_str(text)?;
    let cells = data["cells"].as_array().context("Notebook invalid")?;
    let mut rows = vec![];
    let mut budget = 0;
    let mut add = |name: &str, text: &str| -> Result<()> {
        for line in text.lines() {
            let mut row = vec![name.to_owned()];
            let chars = line.chars().filter(|v| !v.is_control()).collect::<Vec<_>>();
            budget += 1 + chars.len().div_ceil(17);
            ensure!(budget <= 250000, "Prea multe celule");
            row.extend(chars.chunks(17).map(|p| p.iter().collect::<String>()));
            rows.push(row)
        }
        Ok(())
    };
    for (i, c) in cells.iter().enumerate() {
        let name = format!(
            "#{}  {}",
            i + 1,
            c["cell_type"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(20)
                .collect::<String>()
        );
        add(&name, &cell_value(&c["source"]))?;
        for out in c["outputs"].as_array().into_iter().flatten() {
            let text = match out["output_type"].as_str() {
                Some("stream") => cell_value(&out["text"]),
                Some("error") => format!(
                    "{} · {}",
                    cell_value(&out["ename"]),
                    cell_value(&out["evalue"])
                ),
                _ => cell_value(&out["data"]["text/plain"]),
            };
            add(
                &format!("#{}  rezultat", i + 1),
                if text.is_empty() {
                    "[ieșire fără text]"
                } else {
                    &text
                },
            )?;
        }
    }
    Ok(rows)
}
impl App {
    pub fn view_file(&mut self, name: &str) -> Result<()> {
        let path = safe(&self.root, name)?;
        ensure!(path.is_file(), "Alege un fișier");
        let lower = name.to_ascii_lowercase();
        let mut view = ViewFile {
            name: name.into(),
            total: 1,
            ..Default::default()
        };
        if lower.ends_with(".pdf") {
            ensure!(path.metadata()?.len() <= 50_000_000, "PDF peste 50 MB");
            view.data = fs::read(path)?;
            view.encoding = "PDF";
            view.raster(0)?;
        } else if matches!(lower.rsplit('.').next(), Some("jpg" | "jpeg" | "png")) {
            ensure!(path.metadata()?.len() < 48_000_000, "Imagine prea mare");
            let mut reader = image::ImageReader::open(path)?;
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(32000);
            limits.max_image_height = Some(32000);
            limits.max_alloc = Some(160_000_000);
            reader.limits(limits);
            let img = reader.decode()?;
            ensure!(
                img.width() as u64 * img.height() as u64 <= 32_000_000,
                "Imagine prea mare"
            );
            view.size = [img.width() as usize, img.height() as usize];
            view.pixels = img.into_rgba8().into_raw();
            view.encoding = "Imagine";
        } else {
            let (text, code) = if let Some(d) = self.docs.iter().find(|d| d.name == name) {
                (d.text.clone(), "UTF-8")
            } else {
                ensure!(path.metadata()?.len() <= 5_000_000, "Document peste 5 MB");
                decode(fs::read(&path)?)?
            };
            view.encoding = code;
            if lower.ends_with(".ipynb") {
                view.rows = notebook(&text)?;
            } else {
                let header = text.lines().next().unwrap_or("");
                let delim = if lower.ends_with(".tsv") {
                    '\t'
                } else if header.matches(';').count() > header.matches(',').count() {
                    ';'
                } else {
                    ','
                };
                view.rows = table(&text, delim)?;
            }
            ensure!(!view.rows.is_empty(), "Document gol");
            view.total = view.rows.len()
        }
        self.viewer = Some(view);
        self.focus = "editor".into();
        Ok(())
    }
    pub fn page_view(&mut self, direction: &str) -> Result<()> {
        let v = self.viewer.as_mut().context("Document închis")?;
        self.focus = "editor".into();
        if matches!(direction, "larger" | "smaller" | "fit") {
            v.zoom = match direction {
                "larger" => v.zoom + 1,
                "smaller" => v.zoom - 1,
                _ => 0,
            }
            .clamp(-2, if v.pixels.is_empty() { 4 } else { 12 });
            if v.zoom <= 0 {
                v.pan = [0.; 2]
            }
        } else if !v.pixels.is_empty() {
            if matches!(direction, "next" | "previous") || v.zoom <= 0 {
                if !v.data.is_empty() {
                    let i = if matches!(direction, "previous" | "left" | "up") {
                        v.first.saturating_sub(1)
                    } else {
                        (v.first + 1).min(v.total - 1)
                    };
                    if i != v.first {
                        v.raster(i)?
                    }
                }
            } else {
                let axis = usize::from(matches!(direction, "up" | "down"));
                v.pan[axis] = (v.pan[axis]
                    + if matches!(direction, "left" | "up") {
                        -0.2
                    } else {
                        0.2
                    })
                .clamp(-1., 1.);
            }
        } else {
            match direction {
                "left" => v.col = v.col.saturating_sub(1),
                "right" => {
                    v.col = (v.col + 1).min(
                        v.rows
                            .iter()
                            .map(Vec::len)
                            .max()
                            .unwrap_or_default()
                            .saturating_sub(1),
                    )
                }
                "previous" => v.first = v.first.saturating_sub(20),
                "next" => v.first = (v.first + 20).min(v.total - 1),
                "up" => v.first = v.first.saturating_sub(4),
                _ => v.first = (v.first + 4).min(v.total - 1),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_encoding() {
        assert_eq!(decode(vec![0xff, 0xfe, 65, 0]).unwrap().0, "A");
        assert_eq!(decode(vec![0xfe, 0xff, 0, 66]).unwrap().0, "B");
        assert!(decode(vec![0, 123, 0]).is_err());
        assert!(decode(vec![255, 254, 1]).is_err());
    }
    #[test]
    fn plain_notebook() {
        let rows=notebook(r#"{"cells":[{"cell_type":"code","source":["1+1"],"outputs":[{"output_type":"execute_result","data":{"text/plain":["2"]}}]}]}"#).unwrap();
        assert_eq!(rows[1][1], "2")
    }
}

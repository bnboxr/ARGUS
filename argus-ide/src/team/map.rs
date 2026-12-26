//! Native spatial view. Edges connect staged work to the joint change set.
//! Only observed activity emits a moving pulse. Knots are generated in Rust.
use super::*;
use std::f64::consts::TAU;
use window::{label, line, width};
const LIGHT: u32 = 0xf5f5f5;
const DIM: u32 = 0xb3b3b3;
use argus_core::geometry::{self, knot};
fn center(cx: f64, y: f64, v: &str, size: f64, style: i32, col: u32) {
    let n = width(v, size, style);
    label(cx - n * 0.5, y, v, size, style, col, n + 4.);
}
use crate::render::route as wire;
struct Lane {
    worker: R,
    file: R,
    sign: f64,
    angle: f64,
}
fn layout(r: R, n: usize, i: usize) -> Lane {
    let l = geometry::layout(geometry::R(r.0, r.1, r.2, r.3), n, i);
    let convert = |a: geometry::R| R(a.0, a.1, a.2, a.3);
    Lane {
        worker: convert(l.worker),
        file: convert(l.file),
        sign: l.sign,
        angle: l.angle,
    }
}
fn fit(text: &str, limit: f64, size: f64, style: i32) -> String {
    if width(text, size, style) <= limit {
        return text.into();
    }
    let end = text
        .chars()
        .rev()
        .take((limit / size * 1.4).max(2.) as usize)
        .collect::<Vec<_>>();
    format!("…{}", end.into_iter().rev().collect::<String>())
}
fn file_icon(x: f64, y: f64, col: u32) {
    let shape = [
        (0., 0.),
        (10., 0.),
        (16., 6.),
        (16., 20.),
        (0., 20.),
        (0., 0.),
    ];
    for pair in shape.windows(2) {
        line(
            x + pair[0].0,
            y + pair[0].1,
            x + pair[1].0,
            y + pair[1].1,
            col,
            0.84,
            1.3,
        );
    }
    for (a, b, c, d) in [
        (10., 0., 10., 6.),
        (10., 6., 16., 6.),
        (4., 11., 12., 11.),
        (4., 15., 10., 15.),
    ] {
        line(x + a, y + b, x + c, y + d, col, 0.84, 1.15);
    }
}
impl App {
    pub(crate) fn team_map(&mut self, box_: R, t: f64) {
        let R(x, y, w, h) = box_;
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let len = self.team.board.people.len();
        let rad = (w * 0.101).min(h * 0.27).min(140.);
        box_.clip();
        if !self.pace.eco {
            for j in 1..(h / 25.) as i32 {
                for i in 1..(w / 25.) as i32 {
                    let (dx, dy) = (i as f64 * 25., j as f64 * 25.);
                    let edge = dx.min(w - dx).min(dy.min(h - dy));
                    R(x + dx, y + dy, 1.3, 1.3).fill(0.35, LIGHT, 0.145 * (edge / 55.).min(1.));
                }
            }
        }
        let mut nodes = vec![];
        for index in 0..len {
            let lane = layout(box_, len, index);
            let Lane {
                worker: r,
                file: f,
                sign,
                angle,
            } = lane;
            let selected = self.team.selected == index;
            let run = self.team.active.iter().find(|r| r.idx == index);
            let hover = r.has(self.mx, self.my) || f.has(self.mx, self.my);
            let strong = selected || run.is_some() || hover;
            let gate = (cx + sign * rad * angle.cos(), cy + rad * angle.sin());
            let tip = r.0 + r.2 * 0.5;
            let yy = r.1 + r.3 * 0.5;
            let entry = (tip - sign * r.2 * 0.5, yy);
            let start = (tip + sign * r.2 * 0.5, yy);
            let end = (f.0 + f.2 * 0.5 - sign * f.2 * 0.5, f.1 + f.3 * 0.5);
            let pulse = run
                .filter(|_| !self.state.reduced)
                .map(|_| (t * 0.52 + index as f64 * 0.732).fract());
            let reading = run.is_some_and(|r| r.pieces.load(Ordering::Relaxed) == 0);
            wire(entry, gate, strong, pulse);
            wire(
                start,
                end,
                strong,
                pulse.map(|v| if reading { 1. - v } else { v }),
            );
            for dy in [-3.6, 3.6] {
                line(
                    end.0 - sign * 11.,
                    end.1 + dy,
                    end.0 - sign * 5.,
                    end.1,
                    LIGHT,
                    if strong { 0.95 } else { 0.52 },
                    1.3,
                );
            }
            nodes.push((index, lane, strong));
        }
        for f in [1.12, 1., 0.93] {
            let r = rad * f;
            R(cx - r, cy - r, r * 2., r * 2.).edge(r, LIGHT, if f == 1. { 0.32 } else { 0.092 });
        }
        for j in 0..96 {
            let u = j as f64 * TAU / 96.;
            let (a, b) = (u.cos(), u.sin());
            let l = if j % 8 == 0 { 0.065 } else { 0.026 };
            line(
                cx + rad * 1.03 * a,
                cy + rad * 1.03 * b,
                cx + rad * (1.03 + l) * a,
                cy + rad * (1.03 + l) * b,
                LIGHT,
                if j % 8 == 0 { 0.67 } else { 0.24 },
                1.,
            );
        }
        let ww = rad * 1.24;
        let scale = if self.pace.eco { 1. } else { 1.75 };
        let pixels = (ww * scale) as usize;
        let hh = (pixels as f64 / 1.29) as usize;
        let data = self.field.responding(
            pixels,
            hh,
            t as f32 - argus_particles::ASSEMBLY,
            View::Mark,
            self.talk.signal(self.state.reduced),
        );
        let mark = R(cx - ww * 0.5, cy - rad * 0.62, ww, ww / 1.29);
        mark.rgba(&data, pixels, hh);
        mark.rgba(&data, pixels, hh);
        center(
            cx,
            cy + 0.59 * rad,
            "A R G U S",
            if rad > 95. { 14. } else { 11. },
            2,
            LIGHT,
        );
        let count = self.team.board.members().count();
        let subtitle = if self.team.checker.is_some() {
            "În verificare".into()
        } else if self.team.running {
            format!("{} în lucru", self.team.active.len())
        } else if count == 1 {
            "1 agent".into()
        } else {
            format!("{count} agenți")
        };
        center(cx, cy + rad * 1.12 + 23., &subtitle, 12.5, 0, DIM);
        for (index, lane, strong) in nodes {
            let r = lane.worker;
            let f = lane.file;
            let R(nx, ny, nw, nh) = r;
            let p = &self.team.board.people[index];
            let sel = index == self.team.selected;
            let compact = nh < 65.;
            let tiny = nh < 43.;
            let radius = if compact { 6. } else { 11. };
            if strong {
                R(nx - 3., ny - 3., nw + 6., nh + 6.).edge(radius + 3., LIGHT, 0.108)
            }
            r.fill(radius, if sel { 0x252525 } else { 0x141414 }, 0.98);
            r.edge(
                radius,
                LIGHT,
                if sel {
                    0.84
                } else if strong {
                    0.61
                } else {
                    0.26
                },
            );
            let sz = if compact {
                (nh - 9.).min(29.)
            } else if nw > 132. {
                38.
            } else {
                28.
            };
            let tx = nx + sz + if compact { 11. } else { 16. };
            let avatar = R(
                nx + if compact { 5. } else { 8. },
                ny + if compact { (nh - sz) * 0.5 } else { 10. },
                sz,
                sz,
            );
            while self.team.glyphs.len() <= index {
                self.team.glyphs.push(knot(self.team.glyphs.len()))
            }
            avatar.rgba(&self.team.glyphs[index], 144, 144);
            let status = self.team.status(index);
            let wtext = nx + nw - tx - 5.;
            let name = if tiny {
                format!("A{} · {}", index + 1, status)
            } else if nw < 125. {
                format!("A{:02}", index + 1)
            } else {
                format!("Agent {:02}", index + 1)
            };
            label(
                tx,
                ny + if tiny {
                    nh * 0.5 + 4.
                } else if compact {
                    17.
                } else {
                    25.
                },
                &name,
                if compact { 11.5 } else { 13.4 },
                2,
                LIGHT,
                wtext,
            );
            if !tiny {
                label(
                    tx,
                    ny + if compact { 35. } else { 44. },
                    &status,
                    if nw < 130. { 10.5 } else { 11.8 },
                    0,
                    DIM,
                    wtext,
                );
            }
            if nh > 79. {
                let desc = if let Some(j) = p.depends {
                    format!("Pas {}  ·  după A{}", p.step, j + 1)
                } else if nw > 147. {
                    format!("Pas {}  ·  independent", p.step)
                } else {
                    format!("Pas {}", p.step)
                };
                line(
                    nx + 10.,
                    ny + nh - 36.,
                    nx + nw - 10.,
                    ny + nh - 36.,
                    LIGHT,
                    0.15,
                    1.,
                );
                label(nx + 12., ny + nh - 14., &desc, 11.4, 0, DIM, nw - 21.);
            }
            let R(fx, fy, fw, fh) = f;
            let common = self
                .team
                .board
                .members()
                .find(|(j, o)| *j != index && o.file == p.file);
            let conflicts =
                common.is_some_and(|(_, o)| !o.blob.is_empty() && !p.blob.is_empty()) && !p.revoked;
            let cname = draw::leaf(&p.file);
            let parent = p.file.rsplit_once('/').map_or("proiect", |k| k.0);
            let path = if conflicts {
                "Conflict".into()
            } else if let Some((j, _)) = common.filter(|_| !p.revoked) {
                format!("Comun cu A{}", j + 1)
            } else if !p.blob.is_empty() {
                "Propunere".into()
            } else {
                format!("{parent}/")
            };
            f.fill(radius, if strong { 0x1e1e1e } else { 0x101010 }, 0.94);
            f.edge(radius, LIGHT, if strong { 0.73 } else { 0.28 });
            if fh > 60. {
                file_icon(fx + 13., fy + 12., if strong { LIGHT } else { DIM });
                label(
                    fx + 39.,
                    fy + 27.,
                    &fit(&path, fw - 46., 11.4, 0),
                    11.4,
                    0,
                    DIM,
                    fw - 44.,
                );
                label(
                    fx + 13.,
                    fy + fh - 18.,
                    &fit(cname, fw - 23., 13., 1),
                    13.,
                    1,
                    LIGHT,
                    fw - 22.,
                );
            } else {
                label(
                    fx + 9.,
                    fy + if tiny { fh * 0.5 + 4. } else { 17. },
                    &fit(cname, fw - 15., 11.5, 1),
                    11.5,
                    1,
                    LIGHT,
                    fw - 15.,
                );
                if !tiny {
                    label(
                        fx + 9.,
                        fy + 34.,
                        &fit(&path, fw - 15., 11., 0),
                        11.,
                        0,
                        DIM,
                        fw - 15.,
                    );
                }
            }
            self.hit.push((r, format!("team:select:{index}")));
            self.hit.push((f, format!("team:file:{index}")));
        }
        if len == 0 {
            center(
                cx,
                y + 27.,
                "Adaugă un agent pentru fiecare fișier la care vrei să lucrezi.",
                13.,
                0,
                LIGHT,
            );
        }
        window::pop();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_agent_has_distinct_clickable_file() {
        for area in [
            R(0., 0., 707., 361.),
            R(6., 9., 1028., 527.),
            R(0., 0., 1300., 630.),
        ] {
            for n in 1..=MAX_AGENTS {
                let mut boxes: Vec<R> = Vec::new();
                for k in 0..n {
                    let lane = layout(area, n, k);
                    for r in [lane.worker, lane.file] {
                        assert!(
                            area.has(r.0, r.1) && area.has(r.0 + r.2 - 0.1, r.1 + r.3 - 0.1),
                            "out of view n={n} k={k} {area:?} {r:?}"
                        );
                        assert!(
                            boxes.iter().all(|b| r.0 >= b.0 + b.2
                                || b.0 >= r.0 + r.2
                                || r.1 >= b.1 + b.3
                                || b.1 >= r.1 + r.3),
                            "overlap n={n} k={k} {r:?}"
                        );
                        boxes.push(r)
                    }
                }
            }
        }
    }
}

//! Native overview of real plan members. No synthetic traffic or timers
//! that advance work. Activity comes from Run, Verify and context dispatch.
use super::*;
use crate::render::{label, studio, StationView};
const WHITE: u32 = 0xfafafa;

pub(super) fn sample(s: &str) -> String {
    s[..boundary(s, s.len().min(4096))]
        .lines()
        .take(6)
        .map(|l| {
            l.chars()
                .take(42)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

use std::f64::consts::{PI, TAU};

#[derive(Default)]
pub(super) struct Orbit {
    angle: f64,
    last: Option<f64>,
    area: R,
    drag: Option<Gesture>,
    easing: bool,
}

struct Gesture {
    start: (f64, f64),
    last: (f64, f64),
    moved: bool,
    command: String,
}
fn signed(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}
impl Team {
    fn room(&self) -> Vec<usize> {
        let members = self.board.members().map(|(i, _)| i).collect::<Vec<_>>();
        let current = members
            .iter()
            .position(|&i| i == self.selected)
            .unwrap_or_default();
        if self.closeup {
            return members.get(current).copied().into_iter().collect();
        }
        members
    }
    pub(crate) fn turn_room(&mut self, back: bool) {
        let members = self.board.members().map(|(i, _)| i).collect::<Vec<_>>();
        if members.is_empty() {
            return;
        }
        let current = members
            .iter()
            .position(|&i| i == self.selected)
            .unwrap_or_default();
        self.selected =
            members[(current + if back { members.len() - 1 } else { 1 }) % members.len()];
    }
    pub(super) fn rotation(&mut self, r: R, t: f64, still: bool) -> f64 {
        let ids = self.room();
        self.orbit.area = r;
        let dt = self
            .orbit
            .last
            .replace(t)
            .map_or(1., |u| (t - u).clamp(0., 1.));
        self.orbit.easing = false;
        if ids.len() <= 1 {
            self.orbit.angle = 0.;
            return 0.;
        }
        let current = ids
            .iter()
            .position(|&i| i == self.selected)
            .unwrap_or_default();
        let target = -(current as f64) * TAU / ids.len() as f64;
        if self.orbit.drag.is_none() {
            let delta = signed(target - self.orbit.angle);
            // Exact exponential motion is independent of render frequency.
            let f = if still || delta.abs() < 0.001 {
                1.
            } else {
                1. - (-dt * 13.).exp()
            };
            self.orbit.angle = signed(self.orbit.angle + delta * f);
            self.orbit.easing = f < 1.;
        }
        self.orbit.angle
    }
    pub(crate) fn grab(&mut self, x: f64, y: f64, action: &str) -> bool {
        if !self.visible || self.roster || self.diagram || !self.orbit.area.has(x, y) {
            return false;
        }
        if !(action.is_empty()
            || action.starts_with("team:select:")
            || action.starts_with("team:file:"))
        {
            return false;
        }
        self.orbit.drag = Some(Gesture {
            start: (x, y),
            last: (x, y),
            moved: false,
            command: action.into(),
        });
        true
    }
    pub(crate) fn motion(&mut self, x: f64, y: f64, down: bool) -> bool {
        if !down {
            self.orbit.drag = None;
            return false;
        }
        let r = self.orbit.area;
        let Some(g) = self.orbit.drag.as_mut() else {
            return false;
        };
        if !g.moved && (x - g.start.0).hypot(y - g.start.1) < 4. {
            return true;
        }
        g.moved = true;
        let (px, py) = g.last;
        let nx = |x: f64| (x - r.0 - r.2 * 0.5) / (r.2 * 0.36);
        let ny = |y: f64| (y - r.1 - r.3 * 0.497) / (r.3 * 0.315);
        let near = nx(px).hypot(ny(py)) < 0.24 || nx(x).hypot(ny(y)) < 0.24;
        let dx = x - px;
        let dy = y - py;
        let step = if near || self.closeup || dx.abs() > dy.abs() * 1.8 {
            dx * TAU / (r.2 * 1.12)
                * if ny(g.start.1) < -0.3 && !self.closeup {
                    -1.
                } else {
                    1.
                }
        } else {
            signed(nx(x).atan2(ny(y)) - nx(px).atan2(ny(py)))
        };
        if self.closeup {
            if (x - g.last.0).abs() < r.2.min(660.) * 0.18 {
                return true;
            }
            g.last = (x, y);
            self.turn_room(dx > 0.);
            return true;
        }
        g.last = (x, y);
        self.orbit.angle = signed(self.orbit.angle + step);
        let ids = self.room();
        if !ids.is_empty() {
            let index = (-self.orbit.angle / TAU * ids.len() as f64).round() as i32;
            self.selected = ids[index.rem_euclid(ids.len() as i32) as usize];
        }
        true
    }
    pub(crate) fn release(&mut self) -> Option<String> {
        self.orbit
            .drag
            .take()
            .filter(|g| !g.moved && !g.command.is_empty())
            .map(|g| g.command)
    }
}
impl App {
    // Assign actual files, preferring open buffers and project source code.
    // No implicit revocation or replacement of an existing plan.
    pub(crate) fn assign_seats(&mut self, count: usize) -> Result<()> {
        self.team.editable()?;
        ensure!(
            !self.team.running && self.team.active.is_empty() && self.team.checker.is_none(),
            "Pune echipa în pauză înainte de alocare."
        );
        let now = self.team.board.members().count();
        ensure!(
            (1..=MAX_AGENTS).contains(&count) && count >= now,
            "Alege între {} și {MAX_AGENTS} agenți. Revocă manual posturile nedorite.",
            now.max(1)
        );
        if count == now {
            return Ok(());
        }
        ensure!(
            self.team.board.people.len() + count - now <= MAX_AGENTS,
            "Planul are deja posturi revocate. Alege Plan nou."
        );
        let mut occupied = self
            .team
            .board
            .people
            .iter()
            .map(|p| p.file.clone())
            .collect::<BTreeSet<_>>();
        let mut files = self
            .files
            .iter()
            .filter(|s| sources(s))
            .map(String::as_str)
            .collect::<Vec<_>>();
        files.sort_by_key(|s| {
            (
                !s.starts_with("src/"),
                s.matches('/').count(),
                s.ends_with(".md"),
            )
        });
        let mut ready = Vec::new();
        for path in self
            .docs
            .iter()
            .filter(|d| d.original.is_some())
            .map(|d| d.name.as_str())
            .chain(files)
        {
            if !agent::allowed(path) || path == contracts::FILE || !occupied.insert(path.into()) {
                continue;
            }
            let Ok(full) = safe(&self.root, path) else {
                continue;
            };
            let Ok(Some(value)) = disk(&full) else {
                continue;
            };
            if clean(&value).is_err() {
                continue;
            }
            ready.push((path.to_owned(), sample(&value)));
            if ready.len() + now == count {
                break;
            }
        }
        ensure!(
            ready.len() + now == count,
            "Sunt eligibile doar {} fișiere. Poți atribui manual o cale folosind + Agent.",
            ready.len() + now
        );
        for (path, screen) in ready {
            self.team.board.add(&path)?;
            self.team.board.people.last_mut().unwrap().assigned_preview = screen;
        }
        if !self.render {
            self.team.board.save(&self.home)?
        }
        self.team.closeup = false;
        self.team.roster = false;
        self.team.diagram = false;
        Ok(())
    }
}

impl Team {
    pub(super) fn dispatch(&mut self, idx: usize) {
        let mask = self
            .board
            .members()
            .filter(|(j, _)| *j != idx)
            .fold(0u32, |mask, (j, _)| mask | (1 << j));
        if mask != 0 {
            let ids = self
                .board
                .members()
                .filter(|(j, _)| *j != idx)
                .map(|(j, p)| format!("A{} · pas {}", j + 1, p.step))
                .collect::<Vec<_>>()
                .join(", ");
            self.board.record(&format!("Context → A{}", idx + 1), &ids);
            self.transfers.retain(|(to, _, _)| *to != idx);
            self.transfers.push((idx, mask, Instant::now()));
        }
    }
}
impl App {
    pub(super) fn office(&mut self, r: R, t: f64) {
        let indices = self.team.room();
        let mut views = Vec::new();
        for &i in &indices {
            let p = &self.team.board.people[i];
            let work = self
                .team
                .active
                .iter()
                .find(|r| r.idx == i && !r.stop.load(Ordering::Acquire));
            let verify =
                self.team.checker.as_ref().is_some_and(|r| {
                    r.owner.is_none_or(|j| j == i) && !r.stop.load(Ordering::Acquire)
                });
            let mut flags = (self.team.selected == i) as i32;
            let code = if let Some(run) = work {
                flags |= if run.pieces.load(Ordering::Acquire) == 0 {
                    2
                } else {
                    4
                };
                if let Some(value) = run.live.read() {
                    flags |= 16;
                    let lines = draw::wrap(&value, 31);
                    lines[lines.len().saturating_sub(6)..].join("\n")
                } else {
                    run.screen.clone()
                }
            } else if !p.excerpt.is_empty() {
                sample(&p.excerpt)
            } else if let Some(doc) = self.docs.iter().find(|d| d.name == p.file) {
                sample(doc.text.get(p.offset..).unwrap_or_default())
            } else if !p.assigned_preview.is_empty() {
                p.assigned_preview.clone()
            } else {
                sample(&p.target)
            };
            if verify {
                flags |= 8
            }
            let status = if flags & 16 != 0 {
                format!("Ciornă · {}", self.team.status(i))
            } else if verify {
                "Verificare".into()
            } else {
                self.team.status(i)
            };
            let (peers, pulse) = self
                .team
                .transfers
                .iter()
                .find(|(to, _, _)| *to == i)
                .map(|(_, ids, at)| (*ids, at.elapsed().as_secs_f64() / 1.75))
                .filter(|(_, age)| *age < 1.)
                .unwrap_or((0, -1.));
            let (peers, pulse) = if let Some((from, _, when)) = self
                .team
                .board
                .signal
                .filter(|(_, to, when)| *to == i && when.elapsed().as_secs_f64() < 2.4)
            {
                (1u32 << from, when.elapsed().as_secs_f64() / 2.4)
            } else {
                (peers, pulse)
            };
            views.push(StationView {
                path: draw::leaf(&p.file).into(),
                status,
                code,
                number: i + 1,
                flags,
                depends: p.depends.map_or(0, |j| j + 1),
                peers,
                pulse,
            });
        }
        let angle = self.team.rotation(r, t, self.state.reduced);
        let rects = studio(
            r,
            &views,
            t,
            self.pace.eco,
            self.state.reduced,
            self.team.closeup,
            angle,
        );
        for ((desk, tag), v) in rects.into_iter().zip(&views) {
            let i = v.number - 1;
            let active = v.flags != 0;
            let hover = desk.has(self.mx, self.my);
            let w = tag.2.min(324.);
            let hh = tag.3.min(50.);
            let x = tag.0 + (tag.2 - w) * 0.5;
            let y = tag.1;
            let file = R(x, y, w, hh);
            let emph = active || hover || file.has(self.mx, self.my);
            let rounded = (hh * 0.49).min(12.);
            file.fill(rounded, if emph { 0x282828 } else { 0x0b0b0b }, 0.98);
            file.edge(rounded, WHITE, if emph { 0.87 } else { 0.39 });
            let h = if hh < 32. { hh * 0.5 + 3.6 } else { 15. };
            let size = (hh * 0.78).clamp(7.5, 12.5);
            let id = format!("A{:02}", i + 1);
            let start = if w < 96. {
                x + (w - window::width(&id, size, 2)) * 0.5
            } else {
                x + 9.
            };
            label(start, y + h, &id, size, 2, WHITE, w.min(36.));
            if w >= 96. {
                let left = x + 44.;
                label(left, y + h, &v.path, size, 1, WHITE, x + w - left - 8.);
            }
            if hh >= 32. {
                let badge = if let Some(j) = self.team.board.people[i].depends {
                    format!("{} · după A{}", v.status, j + 1)
                } else {
                    v.status.clone()
                };
                label(x + 9., y + hh - 5., &badge, 11.3, 0, 0xdddddd, w - 18.);
            }
            self.hit.push((desk, format!("team:select:{i}")));
            self.hit.push((file, format!("team:file:{i}")));
        }
        if indices.is_empty() {
            self.button(
                R(r.0 + r.2 * 0.5 - 105., r.1 + r.3 * 0.68, 210., 34.),
                "+  Adaugă primul agent",
                "team:add",
                2,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dispatch_is_real_and_every_desk_reachable() {
        let mut t = Team::default();
        for i in 0..24 {
            t.board.add(&format!("src/worker{i}.rs")).unwrap()
        }
        assert!(t.transfers.is_empty());
        t.dispatch(2);
        assert_eq!(t.transfers[0].1, 0xffffff ^ 4);
        t.board.people[9].revoked = true;
        t.dispatch(2);
        assert_eq!(t.transfers.len(), 1);
        assert_eq!(t.transfers[0].1, 0xffffff ^ 4 ^ 512);
        assert_eq!(t.room(), (0..24).filter(|i| *i != 9).collect::<Vec<_>>());
        for _ in 0..23 {
            t.turn_room(false);
        }
        assert_eq!(t.selected, 0);
        t.closeup = true;
        t.turn_room(true);
        assert_eq!(t.room(), [23]);
        t.turn_room(false);
        assert_eq!(t.room(), [0]);
        assert_eq!(sample("ă\nx\tq"), "ă\nx q");
    }
}

impl Team {
    pub(crate) fn needs_frames(&self) -> bool {
        self.visible
            && !self.roster
            && !self.diagram
            && (self.orbit.easing
                || self.orbit.drag.is_some()
                || self.running
                || !self.active.is_empty())
    }
    pub(crate) fn uses_studio(&self) -> bool {
        self.visible && !self.roster && !self.diagram
    }
}

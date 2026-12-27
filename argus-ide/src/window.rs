#![allow(non_upper_case_globals)]
//! Single-process Linux desktop. X11 manages input, selections and the window.
//! C++ owns the drawing context for the entire lifetime of this window.
use anyhow::{bail, Result};
use std::{
    ffi::{c_char, c_void, CString},
    mem, ptr,
};
use x11_dl::xlib::*;
unsafe extern "C" {
    fn arg_visual(d: *mut Display, s: i32) -> *mut XVisualInfo;
    fn arg_connect(d: *mut Display, win: u64, v: *mut Visual, vi: *mut XVisualInfo) -> i32;
    fn arg_begin(w: i32, h: i32, dw: f64, dh: f64, t: f64, x: f64, y: f64);
    fn arg_end(export: *const c_char) -> i32;
    fn arg_destroy();
    #[link_name = "XCreateIC"]
    fn make_ic(im: XIM, ...) -> XIC;
}
fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "�")).unwrap()
}
pub use crate::render::{label, line, pop, width, R};
pub enum Event {
    Key(u32, String, u32),
    Click(f64, f64, u32, u32),
    Move(f64, f64, bool),
    Up,
    Paint,
    Paste(String),
    Close,
}
pub struct Desktop {
    x: Xlib,
    d: *mut Display,
    win: Window,
    im: XIM,
    ic: XIC,
    close: Atom,
    clip: Atom,
    utf: Atom,
    targets: Atom,
    clipboard: String,
    property: Atom,
    pub gpu: bool,
    pub w: i32,
    pub h: i32,
    pub scale: f64,
    pub visible: bool,
}
impl Desktop {
    pub fn open(sw: bool) -> Result<Self> {
        unsafe {
            libc::setlocale(libc::LC_CTYPE, c"".as_ptr());
            let x = Xlib::open().map_err(|e| anyhow::anyhow!("{e}"))?;
            let d = (x.XOpenDisplay)(ptr::null());
            if d.is_null() {
                bail!("Este necesară o sesiune Linux X11 cu DISPLAY activ.")
            }
            let s = (x.XDefaultScreen)(d);
            let root = (x.XRootWindow)(d, s);
            let w = 1600.min((x.XDisplayWidth)(d, s).max(600));
            let h = 946.min(((x.XDisplayHeight)(d, s) - 48).max(420));
            let vi = if sw {
                ptr::null_mut()
            } else {
                arg_visual(d, s)
            };
            let (visual, depth) = if vi.is_null() {
                ((x.XDefaultVisual)(d, s), (x.XDefaultDepth)(d, s))
            } else {
                ((*vi).visual, (*vi).depth)
            };
            let mut attrs: XSetWindowAttributes = mem::zeroed();
            attrs.colormap = (x.XCreateColormap)(d, root, visual, AllocNone);
            attrs.event_mask = KeyPressMask
                | StructureNotifyMask
                | ExposureMask
                | PointerMotionMask
                | ButtonPressMask
                | ButtonReleaseMask
                | FocusChangeMask
                | VisibilityChangeMask;
            let win = (x.XCreateWindow)(
                d,
                root,
                0,
                0,
                w as u32,
                h as u32,
                0,
                depth,
                InputOutput as u32,
                visual,
                CWColormap | CWEventMask,
                &mut attrs,
            );
            let atom = |s: &str| (x.XInternAtom)(d, cs(s).as_ptr(), False);
            let mut close = atom("WM_DELETE_WINDOW");
            let clip = atom("CLIPBOARD");
            let utf = atom("UTF8_STRING");
            let targets = atom("TARGETS");
            let property = atom("ARGUS_SELECTION");
            (x.XSetWMProtocols)(d, win, &mut close, 1);
            (x.XStoreName)(d, win, c"ARGUS  /  Native IDE".as_ptr());
            let mut hints: XClassHint = mem::zeroed();
            hints.res_name = c"argus".as_ptr().cast_mut();
            hints.res_class = c"ARGUS".as_ptr().cast_mut();
            (x.XSetClassHint)(d, win, &mut hints);
            let field = argus_particles::Field::new(argus_particles::SEED);
            let mut icon: Vec<libc::c_ulong> = vec![];
            for edge in [32usize, 64, 128] {
                icon.extend([edge as libc::c_ulong, edge as libc::c_ulong]);
                for p in field
                    .draw(edge, edge, 0., argus_particles::View::Icon)
                    .chunks_exact(4)
                {
                    icon.push(u32::from_be_bytes([p[3], p[0], p[1], p[2]]) as libc::c_ulong);
                }
            }
            (x.XChangeProperty)(
                d,
                win,
                atom("_NET_WM_ICON"),
                XA_CARDINAL,
                32,
                PropModeReplace,
                icon.as_ptr().cast(),
                icon.len() as i32,
            );
            let mut size: XSizeHints = mem::zeroed();
            size.flags = PMinSize;
            size.min_width = 840;
            size.min_height = 540;
            (x.XSetWMNormalHints)(d, win, &mut size);
            (x.XMapWindow)(d, win);
            (x.XSync)(d, False);
            let gpu = arg_connect(d, win, visual, vi) != 0;
            if !vi.is_null() {
                (x.XFree)(vi.cast());
            }
            (x.XSetLocaleModifiers)(c"".as_ptr());
            let im = (x.XOpenIM)(d, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            let ic = if im.is_null() {
                ptr::null_mut()
            } else {
                make_ic(
                    im,
                    c"inputStyle".as_ptr(),
                    (XIMPreeditNothing | XIMStatusNothing) as u64,
                    c"clientWindow".as_ptr(),
                    win,
                    c"focusWindow".as_ptr(),
                    win,
                    ptr::null::<c_void>(),
                )
            };
            let mut desk = Self {
                x,
                d,
                win,
                im,
                ic,
                close,
                clip,
                utf,
                targets,
                clipboard: String::new(),
                property,
                gpu,
                w,
                h,
                scale: 1.,
                visible: true,
            };
            desk.resize(w, h);
            Ok(desk)
        }
    }
    fn resize(&mut self, w: i32, h: i32) {
        self.w = w.clamp(1, 7680);
        self.h = h.clamp(1, 4320);
        self.scale = (self.w as f64 / 1130.)
            .min(self.h as f64 / 680.)
            .min((self.w as f64 / 1940.).max(1.))
            .max(0.1);
    }
    pub fn size(&self) -> (f64, f64) {
        (self.w as f64 / self.scale, self.h as f64 / self.scale)
    }
    pub fn begin(&self, t: f64, mx: f64, my: f64) {
        let (w, h) = self.size();
        unsafe { arg_begin(self.w, self.h, w, h, t, mx, my) }
    }
    pub fn end(&self, export: Option<&str>) -> Result<()> {
        let path = export.map(cs);
        let status = unsafe {
            let s = arg_end(path.as_ref().map_or(ptr::null(), |v| v.as_ptr()));
            (self.x.XFlush)(self.d);
            s
        };
        if status != 0 {
            bail!("Eroare de randare {status}")
        }
        Ok(())
    }
    pub fn copy(&mut self, s: String) {
        self.clipboard = s;
        unsafe {
            (self.x.XSetSelectionOwner)(self.d, self.clip, self.win, CurrentTime);
        }
    }
    pub fn paste(&mut self) {
        unsafe {
            (self.x.XConvertSelection)(
                self.d,
                self.clip,
                self.utf,
                self.property,
                self.win,
                CurrentTime,
            );
            (self.x.XFlush)(self.d);
        }
    }
    pub fn events(&mut self) -> Vec<Event> {
        unsafe {
            let mut v = vec![];
            for _ in 0..192 {
                if (self.x.XPending)(self.d) <= 0 {
                    break;
                }
                let mut e: XEvent = mem::zeroed();
                (self.x.XNextEvent)(self.d, &mut e);
                if (self.x.XFilterEvent)(&mut e, 0) != 0 {
                    continue;
                }
                match e.type_ {
                    ClientMessage if e.client_message.data.get_long(0) as u64 == self.close => {
                        v.push(Event::Close)
                    }
                    VisibilityNotify => {
                        self.visible = e.visibility.state != VisibilityFullyObscured
                    }
                    MapNotify => self.visible = true,
                    UnmapNotify => self.visible = false,
                    Expose => v.push(Event::Paint),
                    ConfigureNotify => {
                        self.resize(e.configure.width, e.configure.height);
                        v.push(Event::Paint);
                    }
                    MotionNotify => {
                        let m = e.motion;
                        if matches!(v.last(),Some(Event::Move(_,_,state)) if *state==(m.state&Button1Mask!=0))
                        {
                            v.pop();
                        }
                        v.push(Event::Move(
                            m.x as f64 / self.scale,
                            m.y as f64 / self.scale,
                            m.state & Button1Mask != 0,
                        ))
                    }
                    ButtonPress => {
                        let b = e.button;
                        v.push(Event::Click(
                            b.x as f64 / self.scale,
                            b.y as f64 / self.scale,
                            b.button,
                            b.state,
                        ))
                    }
                    ButtonRelease => v.push(Event::Up),
                    FocusIn if !self.ic.is_null() => (self.x.XSetICFocus)(self.ic),
                    FocusOut if !self.ic.is_null() => (self.x.XUnsetICFocus)(self.ic),
                    KeyPress => {
                        let mut k = e.key;
                        let mut data = [0u8; 1024];
                        let mut sym = 0;
                        let mut status = 0;
                        let n = if self.ic.is_null() {
                            (self.x.XLookupString)(
                                &mut k,
                                data.as_mut_ptr().cast(),
                                1023,
                                &mut sym,
                                ptr::null_mut(),
                            )
                        } else {
                            (self.x.Xutf8LookupString)(
                                self.ic,
                                &mut k,
                                data.as_mut_ptr().cast(),
                                1023,
                                &mut sym,
                                &mut status,
                            )
                        };
                        if (0..=1023).contains(&n) {
                            let s = String::from_utf8_lossy(&data[..n as usize]).to_string();
                            v.push(Event::Key(sym as u32, s, k.state));
                        }
                    }
                    SelectionRequest => {
                        let r = e.selection_request;
                        let mut reply: XEvent = mem::zeroed();
                        let mut sr: XSelectionEvent = mem::zeroed();
                        sr.type_ = SelectionNotify;
                        sr.requestor = r.requestor;
                        sr.display = r.display;
                        sr.time = r.time;
                        sr.selection = r.selection;
                        sr.target = r.target;
                        sr.property = if r.property == 0 {
                            r.target
                        } else {
                            r.property
                        };
                        if r.target == self.targets {
                            let a = [self.targets, self.utf, XA_STRING];
                            (self.x.XChangeProperty)(
                                self.d,
                                r.requestor,
                                sr.property,
                                XA_ATOM,
                                32,
                                PropModeReplace,
                                a.as_ptr().cast(),
                                3,
                            );
                        } else if (r.target == self.utf || r.target == XA_STRING)
                            && self.clipboard.len()
                                <= (self.x.XMaxRequestSize)(self.d) as usize * 4 - 128
                        {
                            (self.x.XChangeProperty)(
                                self.d,
                                r.requestor,
                                sr.property,
                                r.target,
                                8,
                                PropModeReplace,
                                self.clipboard.as_ptr(),
                                self.clipboard.len() as i32,
                            );
                        } else {
                            sr.property = 0;
                        }
                        reply.selection = sr;
                        (self.x.XSendEvent)(self.d, r.requestor, False, 0, &mut reply);
                    }
                    SelectionNotify if e.selection.property == self.property => {
                        let (mut ty, mut format, mut count, mut left, mut p) =
                            (0, 0, 0, 0, ptr::null_mut());
                        let rc = (self.x.XGetWindowProperty)(
                            self.d,
                            self.win,
                            self.property,
                            0,
                            524288,
                            True,
                            self.utf,
                            &mut ty,
                            &mut format,
                            &mut count,
                            &mut left,
                            &mut p,
                        );
                        if rc == 0 && !p.is_null() && format == 8 && left == 0 {
                            let bytes = std::slice::from_raw_parts(p, count as usize);
                            if let Ok(s) = std::str::from_utf8(bytes) {
                                v.push(Event::Paste(s.replace("\r\n", "\n")))
                            }
                        }
                        if !p.is_null() {
                            (self.x.XFree)(p.cast());
                        }
                    }
                    _ => {}
                }
            }
            v
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            arg_destroy();
            if !self.ic.is_null() {
                (self.x.XDestroyIC)(self.ic)
            }
            if !self.im.is_null() {
                (self.x.XCloseIM)(self.im);
            }
            (self.x.XDestroyWindow)(self.d, self.win);
            (self.x.XCloseDisplay)(self.d);
        }
    }
}

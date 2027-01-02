//! Pure-Rust X11 (`x11rb`) child-window backend with dedicated connection and zero C toolchain dependencies.

use std::collections::{HashMap, HashSet};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, Char2b, ConfigureWindowAux, ConnectionExt,
    CreateGCAux, CreateWindowAux, EventMask, Gcontext, InputFocus, KeyButMask, PropMode, Rectangle,
    Segment, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperConnectionExt;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME};

use super::super::{NativeIslandError, NativeViewKind};
use super::model::{
    X11Backend, X11KeyInput, X11RawEvent, encode_x11_char2b_pairs, map_keysym_to_input,
};

const XEMBED_VERSION: u32 = 0;
const XEMBED_MAPPED: u32 = 1;

struct KeymapTable {
    min_keycode: u8,
    keysyms_per_keycode: usize,
    keysyms: Vec<u32>,
}

impl KeymapTable {
    fn load(conn: &RustConnection) -> Self {
        let min_keycode = conn.setup().min_keycode;
        let max_keycode = conn.setup().max_keycode;
        let count = max_keycode.saturating_sub(min_keycode).saturating_add(1);
        let reply = conn
            .get_keyboard_mapping(min_keycode, count)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        match reply {
            Some(map) => Self {
                min_keycode,
                keysyms_per_keycode: usize::from(map.keysyms_per_keycode),
                keysyms: map.keysyms,
            },
            None => Self {
                min_keycode,
                keysyms_per_keycode: 0,
                keysyms: Vec::new(),
            },
        }
    }

    fn resolve(&self, keycode: u8, state: KeyButMask) -> Option<X11KeyInput> {
        if self.keysyms_per_keycode == 0 || keycode < self.min_keycode {
            return None;
        }
        let row = usize::from(keycode - self.min_keycode) * self.keysyms_per_keycode;
        if row >= self.keysyms.len() {
            return None;
        }
        let shifted = (u16::from(state) & u16::from(KeyButMask::SHIFT)) != 0;
        let col = if shifted && self.keysyms_per_keycode > 1 {
            1
        } else {
            0
        };
        let mut keysym = self.keysyms.get(row + col).copied().unwrap_or(0);
        if keysym == 0 && col != 0 {
            keysym = self.keysyms.get(row).copied().unwrap_or(0);
        }
        map_keysym_to_input(keysym)
    }
}

struct ChildGcs {
    bg_gc: Gcontext,
    fg_gc: Gcontext,
    size: (u16, u16),
}

/// Real Linux X11 backend backed by an independent pure-Rust `x11rb::RustConnection`.
pub struct RealX11Backend {
    conn: RustConnection,
    parent_window: Window,
    black_pixel: u32,
    white_pixel: u32,
    xembed_info_atom: Option<Atom>,
    keymap: KeymapTable,
    children: HashMap<Window, ChildGcs>,
    custom_children: HashSet<Window>,
}

impl RealX11Backend {
    pub fn connect(parent_window: u32) -> Result<Self, NativeIslandError> {
        if parent_window == 0 {
            return Err(NativeIslandError::UnsupportedWindowHandle {
                detail: "parent X11 window XID is 0".into(),
            });
        }
        let (conn, screen_num) =
            RustConnection::connect(None).map_err(|err| NativeIslandError::HostCreationFailed {
                detail: format!("failed to connect to X11 display: {err}"),
            })?;
        let screen = conn.setup().roots.get(screen_num).ok_or_else(|| {
            NativeIslandError::HostCreationFailed {
                detail: format!("X11 screen index {screen_num} is out of bounds"),
            }
        })?;
        let black_pixel = screen.black_pixel;
        let white_pixel = screen.white_pixel;

        // Subscribe to StructureNotify on this dedicated connection so ParentDestroyed is observed
        // without altering winit's separate client event mask on the parent window.
        let _ = conn.change_window_attributes(
            parent_window,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        );

        // Reserve `_XEMBED_INFO` atom boundary for future XEmbed host integration.
        let xembed_info_atom = conn
            .intern_atom(false, b"_XEMBED_INFO")
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.atom);

        let keymap = KeymapTable::load(&conn);
        let _ = conn.flush();

        Ok(Self {
            conn,
            parent_window,
            black_pixel,
            white_pixel,
            xembed_info_atom,
            keymap,
            children: HashMap::new(),
            custom_children: HashSet::new(),
        })
    }

    fn rollback_child(&self, child: Window, bg_gc: Option<Gcontext>, fg_gc: Option<Gcontext>) {
        if let Some(gc) = fg_gc {
            let _ = self.conn.free_gc(gc);
        }
        if let Some(gc) = bg_gc {
            let _ = self.conn.free_gc(gc);
        }
        let _ = self.conn.destroy_window(child);
    }

    fn free_child_gcs(&self, gcs: ChildGcs) {
        let _ = self.conn.free_gc(gcs.bg_gc);
        let _ = self.conn.free_gc(gcs.fg_gc);
    }
}

fn x11_err(op: &'static str, err: impl std::fmt::Display) -> NativeIslandError {
    NativeIslandError::PlatformCallFailed {
        op,
        detail: err.to_string(),
    }
}

fn to_x11_char2b_display(text: &str) -> Vec<Char2b> {
    encode_x11_char2b_pairs(text)
        .into_iter()
        .map(|[byte1, byte2]| Char2b { byte1, byte2 })
        .collect()
}

impl X11Backend for RealX11Backend {
    type WindowId = Window;

    fn create_child_window(
        &mut self,
        rect: (i16, i16, u16, u16),
    ) -> Result<Self::WindowId, NativeIslandError> {
        let child = self
            .conn
            .generate_id()
            .map_err(|e| x11_err("x11_generate_id", e))?;
        let event_mask = EventMask::EXPOSURE
            | EventMask::BUTTON_PRESS
            | EventMask::KEY_PRESS
            | EventMask::FOCUS_CHANGE
            | EventMask::STRUCTURE_NOTIFY;
        let aux = CreateWindowAux::new()
            .background_pixel(self.white_pixel)
            .border_pixel(self.black_pixel)
            .event_mask(event_mask);
        self.conn
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                child,
                self.parent_window,
                rect.0,
                rect.1,
                rect.2.max(1),
                rect.3.max(1),
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &aux,
            )
            .map_err(|e| x11_err("x11_create_window", e))?;

        if let Some(atom) = self.xembed_info_atom {
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                child,
                atom,
                AtomEnum::CARDINAL,
                &[XEMBED_VERSION, XEMBED_MAPPED],
            );
        }

        let bg_gc = self.conn.generate_id().map_err(|e| {
            self.rollback_child(child, None, None);
            x11_err("x11_generate_gc", e)
        })?;
        let fg_gc = self.conn.generate_id().map_err(|e| {
            self.rollback_child(child, None, None);
            x11_err("x11_generate_gc", e)
        })?;
        self.conn
            .create_gc(
                bg_gc,
                child,
                &CreateGCAux::new()
                    .foreground(self.white_pixel)
                    .background(self.white_pixel),
            )
            .map_err(|e| {
                self.rollback_child(child, None, None);
                x11_err("x11_create_gc", e)
            })?;
        self.conn
            .create_gc(
                fg_gc,
                child,
                &CreateGCAux::new()
                    .foreground(self.black_pixel)
                    .background(self.white_pixel),
            )
            .map_err(|e| {
                self.rollback_child(child, Some(bg_gc), None);
                x11_err("x11_create_gc", e)
            })?;
        self.conn.map_window(child).map_err(|e| {
            self.rollback_child(child, Some(bg_gc), Some(fg_gc));
            x11_err("x11_map_window", e)
        })?;
        self.children.insert(
            child,
            ChildGcs {
                bg_gc,
                fg_gc,
                size: (rect.2.max(1), rect.3.max(1)),
            },
        );
        Ok(child)
    }

    fn create_custom_child_window(
        &mut self,
        rect: (i16, i16, u16, u16),
        visible: bool,
        _kind: &NativeViewKind,
    ) -> Result<Self::WindowId, NativeIslandError> {
        let child = self
            .conn
            .generate_id()
            .map_err(|e| x11_err("x11_generate_id", e))?;
        let event_mask =
            EventMask::BUTTON_PRESS | EventMask::FOCUS_CHANGE | EventMask::STRUCTURE_NOTIFY;
        let aux = CreateWindowAux::new()
            .background_pixel(self.black_pixel)
            .event_mask(event_mask);
        self.conn
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                child,
                self.parent_window,
                rect.0,
                rect.1,
                rect.2.max(1),
                rect.3.max(1),
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &aux,
            )
            .map_err(|e| x11_err("x11_create_window", e))?;

        if let Some(atom) = self.xembed_info_atom {
            let flags = if visible { XEMBED_MAPPED } else { 0 };
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                child,
                atom,
                AtomEnum::CARDINAL,
                &[XEMBED_VERSION, flags],
            );
        }

        if visible {
            self.conn.map_window(child).map_err(|e| {
                self.rollback_child(child, None, None);
                x11_err("x11_map_window", e)
            })?;
        }
        self.custom_children.insert(child);
        Ok(child)
    }

    fn configure_window(&mut self, window: Self::WindowId, rect: (i16, i16, u16, u16)) {
        let w = rect.2.max(1);
        let h = rect.3.max(1);
        if let Some(entry) = self.children.get_mut(&window) {
            entry.size = (w, h);
        }
        let aux = ConfigureWindowAux::new()
            .x(i32::from(rect.0))
            .y(i32::from(rect.1))
            .width(u32::from(w))
            .height(u32::from(h));
        let _ = self.conn.configure_window(window, &aux);
    }

    fn redraw_text(
        &mut self,
        window: Self::WindowId,
        text: &str,
        placeholder: &str,
        caret: usize,
        focused: bool,
    ) {
        let Some(entry) = self.children.get(&window) else {
            return;
        };
        let (w, h) = entry.size;
        let bg_rect = Rectangle {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        let _ = self
            .conn
            .poly_fill_rectangle(window, entry.bg_gc, &[bg_rect]);

        let border = Rectangle {
            x: 0,
            y: 0,
            width: w.saturating_sub(1),
            height: h.saturating_sub(1),
        };
        let _ = self.conn.poly_rectangle(window, entry.fg_gc, &[border]);
        if focused && w > 3 && h > 3 {
            let inner_border = Rectangle {
                x: 1,
                y: 1,
                width: w.saturating_sub(3),
                height: h.saturating_sub(3),
            };
            let _ = self
                .conn
                .poly_rectangle(window, entry.fg_gc, &[inner_border]);
        }

        let display_source = if text.is_empty() { placeholder } else { text };
        let display_chars = to_x11_char2b_display(display_source);
        let baseline_y = (i16::try_from(h).unwrap_or(24) / 2).saturating_add(4);
        if !display_chars.is_empty() {
            let _ = self
                .conn
                .image_text16(window, entry.fg_gc, 8, baseline_y, &display_chars);
        }

        if focused {
            let prefix_chars = text
                .get(..caret.min(text.len()))
                .map(|slice| slice.chars().count())
                .unwrap_or(0);
            let caret_x = i16::try_from(8 + prefix_chars.saturating_mul(6))
                .unwrap_or(i16::MAX)
                .min(i16::try_from(w.saturating_sub(4)).unwrap_or(8).max(8));
            let top = 4i16;
            let bottom = i16::try_from(h.saturating_sub(4)).unwrap_or(top).max(top);
            let seg = Segment {
                x1: caret_x,
                y1: top,
                x2: caret_x,
                y2: bottom,
            };
            let _ = self.conn.poly_segment(window, entry.fg_gc, &[seg]);
        }
    }

    fn focus_window(&mut self, window: Self::WindowId) {
        let _ = self
            .conn
            .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME);
    }

    fn focus_parent(&mut self) {
        let _ = self
            .conn
            .set_input_focus(InputFocus::PARENT, self.parent_window, CURRENT_TIME);
    }

    fn set_window_visible(&mut self, window: Self::WindowId, visible: bool) {
        if let Some(atom) = self.xembed_info_atom {
            let flags = if visible { XEMBED_MAPPED } else { 0 };
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                window,
                atom,
                AtomEnum::CARDINAL,
                &[XEMBED_VERSION, flags],
            );
        }
        if visible {
            let _ = self.conn.map_window(window);
        } else {
            let _ = self.conn.unmap_window(window);
        }
    }

    fn destroy_window(&mut self, window: Self::WindowId) {
        if let Some(gcs) = self.children.remove(&window) {
            self.free_child_gcs(gcs);
        }
        self.custom_children.remove(&window);
        let _ = self.conn.destroy_window(window);
    }

    fn flush(&mut self) {
        let _ = self.conn.flush();
    }

    fn poll_raw_events(&mut self) -> Vec<X11RawEvent<Self::WindowId>> {
        let mut events = Vec::new();
        while let Ok(Some(event)) = self.conn.poll_for_event() {
            match event {
                Event::Expose(e) if e.count == 0 => {
                    events.push(X11RawEvent::Expose { window: e.window });
                }
                Event::ButtonPress(e) => {
                    events.push(X11RawEvent::ButtonPress { window: e.event });
                }
                Event::FocusIn(e) => {
                    events.push(X11RawEvent::FocusIn { window: e.event });
                }
                Event::FocusOut(e) => {
                    events.push(X11RawEvent::FocusOut { window: e.event });
                }
                Event::KeyPress(e) => {
                    if let Some(input) = self.keymap.resolve(e.detail, e.state) {
                        events.push(X11RawEvent::KeyPress {
                            window: e.event,
                            input,
                        });
                    }
                }
                Event::DestroyNotify(e) => {
                    if e.window == self.parent_window {
                        let drained: Vec<_> = self.children.drain().map(|(_, gcs)| gcs).collect();
                        for gcs in drained {
                            self.free_child_gcs(gcs);
                        }
                        self.custom_children.clear();
                        events.push(X11RawEvent::ParentDestroyed);
                    } else {
                        if let Some(gcs) = self.children.remove(&e.window) {
                            self.free_child_gcs(gcs);
                        }
                        self.custom_children.remove(&e.window);
                        events.push(X11RawEvent::DestroyNotify { window: e.window });
                    }
                }
                _ => {}
            }
        }
        events
    }
}

//! Embedded display sink abstraction (`EmbeddedDisplaySink`), `#![no_std]` MCU bridge state
//! machine (`BridgeStateMachine`), dirty-rect strip splitter, and in-memory virtual display.

#[cfg(feature = "alloc")]
use alloc::vec;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt;

#[cfg(feature = "alloc")]
use crate::pixel::blit_tile_to_rgba8;
use crate::pixel::{DisplaySpec, EmbeddedPixelFormat, TileRect};
use crate::rle::{RleError, TileCompression, decode_rle};
use crate::wire::{HARDWARE_PROTOCOL_VERSION, MODE_DIRTY_TILE_STREAM, WireMessage};

/// Error reported by an embedded display hardware driver or sink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplaySinkError {
    OutOfBounds,
    FormatMismatch,
    BufferLengthMismatch,
    DecompressionFailed(RleError),
    BusIoFailed,
}

impl fmt::Display for DisplaySinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfBounds => f.write_str("tile rectangle exceeds display dimensions"),
            Self::FormatMismatch => f.write_str("tile pixel format does not match display target"),
            Self::BufferLengthMismatch => f.write_str("decoded tile byte length mismatch"),
            Self::DecompressionFailed(e) => write!(f, "tile RLE decompression failed: {e}"),
            Self::BusIoFailed => f.write_str("display bus I/O failed"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for DisplaySinkError {}

/// Minimal display driver seam implemented by MIPI DBI (`mipidsi`), SSD1306, parallel RGB DMA,
/// or simulated framebuffers.
pub trait EmbeddedDisplaySink {
    fn display_spec(&self) -> DisplaySpec;

    /// Flushes an uncompressed tile encoded in `self.display_spec().pixel_format` to `rect`
    /// (`CASET`/`RASET`/`RAMWR` window).
    fn flush_tile(
        &mut self,
        rect: TileRect,
        pixel_format: EmbeddedPixelFormat,
        raw_pixels: &[u8],
    ) -> Result<(), DisplaySinkError>;

    /// Optional hook to render or clear a lightweight rebuilding status indicator during host
    /// incremental recompiles.
    fn set_rebuilding(&mut self, _active: bool) {}
}

/// Optional response message produced by [`BridgeStateMachine::handle_message`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeAction {
    None,
    SendHello,
    SendFrameAck {
        frame_seq: u32,
        flush_us: u32,
        dropped_frames: u16,
    },
    SendPong {
        nonce: u32,
    },
    SendError {
        code: u8,
    },
}

/// Zero-allocation MCU-side receiver driving an [`EmbeddedDisplaySink`] from `BinaryV1` frames.
///
/// Enforces monotonic `frame_seq` filtering (1-slot stale-frame drop) and emits `FrameAck`
/// flow-control responses after committing each frame.
pub struct BridgeStateMachine {
    spec: DisplaySpec,
    last_committed_frame: u32,
    current_frame: u32,
    tiles_in_current_frame: u16,
    dropped_frames: u16,
    rebuilding: bool,
    handshake_complete: bool,
}

impl BridgeStateMachine {
    pub const fn new(spec: DisplaySpec) -> Self {
        Self {
            spec,
            last_committed_frame: 0,
            current_frame: 0,
            tiles_in_current_frame: 0,
            dropped_frames: 0,
            rebuilding: false,
            handshake_complete: false,
        }
    }

    pub const fn display_spec(&self) -> DisplaySpec {
        self.spec
    }

    pub const fn last_committed_frame(&self) -> u32 {
        self.last_committed_frame
    }

    pub const fn dropped_frames(&self) -> u16 {
        self.dropped_frames
    }

    pub const fn is_rebuilding(&self) -> bool {
        self.rebuilding
    }

    pub const fn is_handshake_complete(&self) -> bool {
        self.handshake_complete
    }

    /// Builds the MCU-originated `Hello` handshake advertisement.
    pub fn hello_message<'a>(&self, chip_tag: &'a [u8]) -> WireMessage<'a> {
        WireMessage::Hello {
            protocol_version: HARDWARE_PROTOCOL_VERSION,
            mode_flags: MODE_DIRTY_TILE_STREAM,
            display: self.spec,
            chip_tag,
        }
    }

    /// Processes a decoded host message using caller-provided `decompress_scratch` (zero heap).
    pub fn handle_message<S: EmbeddedDisplaySink>(
        &mut self,
        msg: WireMessage<'_>,
        sink: &mut S,
        decompress_scratch: &mut [u8],
        measured_flush_us: u32,
    ) -> Result<BridgeAction, DisplaySinkError> {
        match msg {
            WireMessage::HelloAck {
                protocol_version,
                active_mode,
                ..
            } => {
                if protocol_version != HARDWARE_PROTOCOL_VERSION
                    || active_mode != MODE_DIRTY_TILE_STREAM
                {
                    return Ok(BridgeAction::SendError { code: 1 });
                }
                self.handshake_complete = true;
                Ok(BridgeAction::None)
            }
            WireMessage::DirtyTile {
                frame_seq,
                rect,
                pixel_format,
                compression,
                payload,
                ..
            } => {
                if frame_seq <= self.last_committed_frame {
                    self.dropped_frames = self.dropped_frames.saturating_add(1);
                    return Ok(BridgeAction::None);
                }
                if frame_seq != self.current_frame {
                    if self.current_frame > self.last_committed_frame
                        && self.tiles_in_current_frame > 0
                    {
                        self.dropped_frames = self.dropped_frames.saturating_add(1);
                    }
                    self.current_frame = frame_seq;
                    self.tiles_in_current_frame = 0;
                }
                if pixel_format != self.spec.pixel_format {
                    return Err(DisplaySinkError::FormatMismatch);
                }
                if !rect.within(self.spec.width, self.spec.height) {
                    return Err(DisplaySinkError::OutOfBounds);
                }
                let expected = pixel_format.tile_byte_len(rect.width, rect.height);
                let raw_slice = match compression {
                    TileCompression::Raw => {
                        if payload.len() != expected {
                            return Err(DisplaySinkError::BufferLengthMismatch);
                        }
                        payload
                    }
                    TileCompression::Rle => {
                        let written =
                            decode_rle(payload, pixel_format.rle_unit_bytes(), decompress_scratch)
                                .map_err(DisplaySinkError::DecompressionFailed)?;
                        if written != expected {
                            return Err(DisplaySinkError::BufferLengthMismatch);
                        }
                        &decompress_scratch[..written]
                    }
                };
                sink.flush_tile(rect, pixel_format, raw_slice)?;
                self.tiles_in_current_frame = self.tiles_in_current_frame.saturating_add(1);
                Ok(BridgeAction::None)
            }
            WireMessage::FrameCommit { frame_seq, .. } => {
                if frame_seq < self.last_committed_frame {
                    self.dropped_frames = self.dropped_frames.saturating_add(1);
                    return Ok(BridgeAction::None);
                }
                self.last_committed_frame = frame_seq;
                self.tiles_in_current_frame = 0;
                Ok(BridgeAction::SendFrameAck {
                    frame_seq,
                    flush_us: measured_flush_us,
                    dropped_frames: self.dropped_frames,
                })
            }
            WireMessage::Rebuilding { active } => {
                self.rebuilding = active;
                sink.set_rebuilding(active);
                Ok(BridgeAction::None)
            }
            WireMessage::Ping { nonce } => Ok(BridgeAction::SendPong { nonce }),
            WireMessage::Hello { .. } => Ok(BridgeAction::SendHello),
            WireMessage::Pong { .. }
            | WireMessage::FrameAck { .. }
            | WireMessage::Input(_)
            | WireMessage::Error { .. } => Ok(BridgeAction::None),
        }
    }
}

/// Splits a dirty rectangle into horizontal strip tiles that each fit within `spec.max_tile_bytes`
/// and satisfy vertical page alignment (`8 px`) for `Mono1VerticalPage` (SSD1306) targets.
#[cfg(feature = "alloc")]
pub fn split_dirty_rect_to_tiles(rect: TileRect, spec: DisplaySpec) -> Vec<TileRect> {
    if rect.is_empty() || spec.width == 0 || spec.height == 0 {
        return Vec::new();
    }
    let x = rect.x.min(spec.width.saturating_sub(1));
    let mut y = rect.y.min(spec.height.saturating_sub(1));
    let max_w = spec.width.saturating_sub(x);
    let w = rect.width.min(max_w);
    let mut bottom = rect.y.saturating_add(rect.height).min(spec.height);

    // SSD1306 vertical page addressing requires Y and height aligned to 8-pixel pages.
    if spec.pixel_format == EmbeddedPixelFormat::Mono1VerticalPage {
        y = (y / 8) * 8;
        bottom = bottom.div_ceil(8).saturating_mul(8).min(spec.height);
    }
    if w == 0 || bottom <= y {
        return Vec::new();
    }

    let budget = (spec.max_tile_bytes as usize).max(64);
    let bytes_per_band = match spec.pixel_format {
        EmbeddedPixelFormat::Rgb565Be | EmbeddedPixelFormat::Rgb565Le => (w as usize) * 2,
        EmbeddedPixelFormat::Gray8 => w as usize,
        EmbeddedPixelFormat::Mono1Msb => (w as usize).div_ceil(8),
        EmbeddedPixelFormat::Mono1VerticalPage => w as usize, // 1 page = 8 rows
    }
    .max(1);

    let band_height: u16 = if spec.pixel_format == EmbeddedPixelFormat::Mono1VerticalPage {
        let max_pages = (budget / bytes_per_band).max(1);
        (max_pages.saturating_mul(8)).min(u16::MAX as usize) as u16
    } else {
        (budget / bytes_per_band).max(1).min(u16::MAX as usize) as u16
    };

    let mut tiles = Vec::new();
    let mut cur_y = y;
    while cur_y < bottom {
        let h = (bottom - cur_y).min(band_height);
        tiles.push(TileRect::new(x, cur_y, w, h));
        cur_y = cur_y.saturating_add(h);
    }
    tiles
}

/// In-memory virtual embedded display implementing [`EmbeddedDisplaySink`] for local simulation
/// and automated pixel-accurate regression testing.
#[cfg(feature = "alloc")]
#[derive(Debug, Clone)]
pub struct MemoryDisplaySink {
    spec: DisplaySpec,
    rgba: Vec<u8>,
    flush_count: u64,
    bytes_received: u64,
    rebuilding: bool,
}

#[cfg(feature = "alloc")]
impl MemoryDisplaySink {
    pub fn new(spec: DisplaySpec) -> Self {
        let len = (spec.width as usize) * (spec.height as usize) * 4;
        let mut rgba = vec![0u8; len];
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Self {
            spec,
            rgba,
            flush_count: 0,
            bytes_received: 0,
            rebuilding: false,
        }
    }

    pub fn rgba_pixels(&self) -> &[u8] {
        &self.rgba
    }

    pub fn pixel_at(&self, x: u16, y: u16) -> Option<[u8; 4]> {
        if x >= self.spec.width || y >= self.spec.height {
            return None;
        }
        let off = ((y as usize) * (self.spec.width as usize) + (x as usize)) * 4;
        Some([
            self.rgba[off],
            self.rgba[off + 1],
            self.rgba[off + 2],
            self.rgba[off + 3],
        ])
    }

    pub fn flush_count(&self) -> u64 {
        self.flush_count
    }

    pub fn bytes_received(&self) -> u64 {
        self.bytes_received
    }

    pub fn is_rebuilding(&self) -> bool {
        self.rebuilding
    }
}

#[cfg(feature = "alloc")]
impl EmbeddedDisplaySink for MemoryDisplaySink {
    fn display_spec(&self) -> DisplaySpec {
        self.spec
    }

    fn flush_tile(
        &mut self,
        rect: TileRect,
        pixel_format: EmbeddedPixelFormat,
        raw_pixels: &[u8],
    ) -> Result<(), DisplaySinkError> {
        if pixel_format != self.spec.pixel_format {
            return Err(DisplaySinkError::FormatMismatch);
        }
        if !rect.within(self.spec.width, self.spec.height) {
            return Err(DisplaySinkError::OutOfBounds);
        }
        let expected = pixel_format.tile_byte_len(rect.width, rect.height);
        if raw_pixels.len() != expected {
            return Err(DisplaySinkError::BufferLengthMismatch);
        }
        if !blit_tile_to_rgba8(
            raw_pixels,
            rect,
            pixel_format,
            &mut self.rgba,
            self.spec.width,
            self.spec.height,
        ) {
            return Err(DisplaySinkError::OutOfBounds);
        }
        self.flush_count += 1;
        self.bytes_received += raw_pixels.len() as u64;
        Ok(())
    }

    fn set_rebuilding(&mut self, active: bool) {
        self.rebuilding = active;
    }
}

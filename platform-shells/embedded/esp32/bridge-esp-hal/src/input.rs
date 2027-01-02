//! `#![no_std]` GPIO button debouncer and Gray-code quadrature rotary encoder decoder producing
//! `BinaryV1` [`WireInput`] events for zero-reflash ESP32 hardware preview.

use ironside_render_embedded::pixel::DisplaySpec;
use ironside_render_embedded::touch::{
    Ft6336u, Gt911, TouchCalibration, TouchInputMapper, TouchPoint, Xpt2046, Xpt2046Sample,
};
use ironside_render_embedded::wire::WireInput;

pub const BUTTON_RELEASED: u8 = 0;
pub const BUTTON_PRESSED: u8 = 1;
pub const BUTTON_REPEAT: u8 = 2;
pub const BUTTON_LONG_PRESS: u8 = 3;

/// Zero-allocation GPIO button debouncer with press, release, long-press, and key-repeat events.
#[derive(Debug, Clone, Copy)]
pub struct ButtonDebouncer {
    code: u16,
    active_low: bool,
    debounce_ms: u32,
    long_press_ms: u32,
    repeat_ms: u32,
    stable_pressed: bool,
    candidate_pressed: bool,
    candidate_since_ms: u32,
    pressed_since_ms: u32,
    long_press_emitted: bool,
    last_repeat_ms: u32,
}

impl ButtonDebouncer {
    pub const fn new(code: u16, active_low: bool, debounce_ms: u32) -> Self {
        Self {
            code,
            active_low,
            debounce_ms,
            long_press_ms: 600,
            repeat_ms: 150,
            stable_pressed: false,
            candidate_pressed: false,
            candidate_since_ms: 0,
            pressed_since_ms: 0,
            long_press_emitted: false,
            last_repeat_ms: 0,
        }
    }

    pub const fn with_long_press_ms(mut self, long_press_ms: u32) -> Self {
        self.long_press_ms = long_press_ms;
        self
    }

    pub const fn with_repeat_ms(mut self, repeat_ms: u32) -> Self {
        self.repeat_ms = repeat_ms;
        self
    }

    pub const fn is_pressed(&self) -> bool {
        self.stable_pressed
    }

    /// Samples the raw GPIO pin logic level at monotonic `now_ms`.
    pub fn poll(&mut self, raw_pin_high: bool, now_ms: u32) -> Option<WireInput> {
        let raw_pressed = if self.active_low {
            !raw_pin_high
        } else {
            raw_pin_high
        };

        if raw_pressed != self.candidate_pressed {
            self.candidate_pressed = raw_pressed;
            self.candidate_since_ms = now_ms;
        }

        if self.candidate_pressed != self.stable_pressed
            && now_ms.wrapping_sub(self.candidate_since_ms) >= self.debounce_ms
        {
            self.stable_pressed = self.candidate_pressed;
            if self.stable_pressed {
                self.pressed_since_ms = now_ms;
                self.long_press_emitted = false;
                self.last_repeat_ms = now_ms;
                return Some(WireInput::Button {
                    code: self.code,
                    state: BUTTON_PRESSED,
                    timestamp_ms: now_ms,
                });
            }
            return Some(WireInput::Button {
                code: self.code,
                state: BUTTON_RELEASED,
                timestamp_ms: now_ms,
            });
        }

        if self.stable_pressed {
            if !self.long_press_emitted
                && self.long_press_ms > 0
                && now_ms.wrapping_sub(self.pressed_since_ms) >= self.long_press_ms
            {
                self.long_press_emitted = true;
                self.last_repeat_ms = now_ms;
                return Some(WireInput::Button {
                    code: self.code,
                    state: BUTTON_LONG_PRESS,
                    timestamp_ms: now_ms,
                });
            }
            if self.long_press_emitted
                && self.repeat_ms > 0
                && now_ms.wrapping_sub(self.last_repeat_ms) >= self.repeat_ms
            {
                self.last_repeat_ms = now_ms;
                return Some(WireInput::Button {
                    code: self.code,
                    state: BUTTON_REPEAT,
                    timestamp_ms: now_ms,
                });
            }
        }

        None
    }
}

/// 16-entry Gray-code quadrature transition table indexed by `(prev_ab << 2) | cur_ab`.
/// Valid clockwise steps yield `+1`, counter-clockwise `-1`, and bounce/invalid jumps `0`.
const QUADRATURE_LUT: [i8; 16] = [
    0, -1, 1, 0, // prev = 00
    1, 0, 0, -1, // prev = 01
    -1, 0, 0, 1, // prev = 10
    0, 1, -1, 0, // prev = 11
];

/// Zero-allocation quadrature rotary encoder decoder (EC11 / KY-040) with optional push switch.
#[derive(Debug, Clone, Copy)]
pub struct RotaryEncoderDecoder {
    id: u8,
    steps_per_detent: i16,
    last_ab: u8,
    quarter_accum: i16,
    button: ButtonDebouncer,
}

impl RotaryEncoderDecoder {
    pub const fn new(
        id: u8,
        initial_clk_high: bool,
        initial_dt_high: bool,
        steps_per_detent: i16,
        sw_active_low: bool,
        sw_debounce_ms: u32,
    ) -> Self {
        let ab = ((initial_clk_high as u8) << 1) | (initial_dt_high as u8);
        Self {
            id,
            steps_per_detent: if steps_per_detent <= 0 {
                1
            } else {
                steps_per_detent
            },
            last_ab: ab,
            quarter_accum: 0,
            button: ButtonDebouncer::new(id as u16, sw_active_low, sw_debounce_ms)
                .with_long_press_ms(0)
                .with_repeat_ms(0),
        }
    }

    pub const fn is_button_pressed(&self) -> bool {
        self.button.is_pressed()
    }

    /// Samples CLK, DT, and push-switch GPIO logic levels at monotonic `now_ms`.
    pub fn poll(
        &mut self,
        clk_high: bool,
        dt_high: bool,
        sw_high: bool,
        now_ms: u32,
    ) -> Option<WireInput> {
        let cur_ab = ((clk_high as u8) << 1) | (dt_high as u8);
        let idx = ((self.last_ab << 2) | cur_ab) as usize;
        self.last_ab = cur_ab;
        let step = QUADRATURE_LUT[idx] as i16;
        self.quarter_accum = self.quarter_accum.saturating_add(step);

        let mut delta = 0i16;
        while self.quarter_accum >= self.steps_per_detent {
            self.quarter_accum -= self.steps_per_detent;
            delta = delta.saturating_add(1);
        }
        while self.quarter_accum <= -self.steps_per_detent {
            self.quarter_accum += self.steps_per_detent;
            delta = delta.saturating_sub(1);
        }

        let button_event = self.button.poll(sw_high, now_ms);
        if delta != 0 || button_event.is_some() {
            return Some(WireInput::RotaryEncoder {
                id: self.id,
                delta,
                pressed: self.button.is_pressed(),
                timestamp_ms: now_ms,
            });
        }
        None
    }
}

/// Zero-allocation `#![no_std]` touch panel bridge decoding FT6336U, GT911, or XPT2046 frames
/// into calibrated, debounced `BinaryV1` [`WireInput::Touch`] events.
#[derive(Debug, Clone, Copy)]
pub struct TouchPanelBridge {
    spec: DisplaySpec,
    calibration: TouchCalibration,
    mapper: TouchInputMapper<5>,
}

impl TouchPanelBridge {
    pub const fn new(
        spec: DisplaySpec,
        calibration: TouchCalibration,
        move_threshold_px: u16,
        release_debounce_polls: u8,
    ) -> Self {
        Self {
            spec,
            calibration,
            mapper: TouchInputMapper::new(move_threshold_px, release_debounce_polls),
        }
    }

    /// Decodes an FT6336U I2C register burst (`0x02..=0x0E` or `0x00..=0x0E`) and emits
    /// calibrated [`WireInput::Touch`] events into `out`.
    pub fn poll_ft6336u(&mut self, regs: &[u8], now_ms: u32, out: &mut [WireInput]) -> usize {
        let mut raw = [TouchPoint::default(); Ft6336u::MAX_POINTS];
        let Some(n) = Ft6336u::decode_registers(regs, &mut raw) else {
            return 0;
        };
        for pt in raw.iter_mut().take(n) {
            *pt = self
                .calibration
                .map_point(*pt, self.spec.width, self.spec.height);
        }
        self.mapper.process_frame_wire(&raw[..n], now_ms, out)
    }

    /// Decodes a GT911 I2C status+coordinate burst (`0x814E..`) and emits calibrated
    /// [`WireInput::Touch`] events into `out`.
    pub fn poll_gt911(&mut self, regs: &[u8], now_ms: u32, out: &mut [WireInput]) -> usize {
        let mut raw = [TouchPoint::default(); Gt911::MAX_POINTS];
        let Some(n) = Gt911::decode_registers(regs, &mut raw) else {
            return 0;
        };
        for pt in raw.iter_mut().take(n) {
            *pt = self
                .calibration
                .map_point(*pt, self.spec.width, self.spec.height);
        }
        self.mapper.process_frame_wire(&raw[..n], now_ms, out)
    }

    /// Feeds one XPT2046 12-bit SPI sample through `xpt` and emits debounced [`WireInput::Touch`]
    /// events into `out`.
    pub fn poll_xpt2046(
        &mut self,
        xpt: &mut Xpt2046,
        sample: Xpt2046Sample,
        now_ms: u32,
        out: &mut [WireInput],
    ) -> usize {
        match xpt.push_sample(sample) {
            Some(pt) => self.mapper.process_frame_wire(&[pt], now_ms, out),
            None => self.mapper.process_frame_wire(&[], now_ms, out),
        }
    }
}

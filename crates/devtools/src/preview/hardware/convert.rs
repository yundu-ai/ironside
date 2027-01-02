//! Conversions between `ironside-core::hardware` DTOs and `#![no_std]` `ironside-render-embedded` types.

use ironside_core::hardware::{
    DisplayRotation, DisplayTarget, HardwareButtonState, HardwareInputEvent, HardwareSensorValue,
    HardwareTouchPhase, PixelFormat,
};
use ironside_render_embedded::pixel::{DisplaySpec, EmbeddedPixelFormat, EmbeddedRotation};
use ironside_render_embedded::wire::WireInput;

pub(crate) fn display_target_from_spec(spec: DisplaySpec) -> DisplayTarget {
    DisplayTarget {
        width: spec.width,
        height: spec.height,
        pixel_format: match spec.pixel_format {
            EmbeddedPixelFormat::Rgb565Be => PixelFormat::Rgb565Be,
            EmbeddedPixelFormat::Rgb565Le => PixelFormat::Rgb565Le,
            EmbeddedPixelFormat::Gray8 => PixelFormat::Gray8,
            EmbeddedPixelFormat::Mono1Msb => PixelFormat::Mono1Msb,
            EmbeddedPixelFormat::Mono1VerticalPage => PixelFormat::Mono1VerticalPage,
        },
        rotation: match spec.rotation {
            EmbeddedRotation::Deg0 => DisplayRotation::Deg0,
            EmbeddedRotation::Deg90 => DisplayRotation::Deg90,
            EmbeddedRotation::Deg180 => DisplayRotation::Deg180,
            EmbeddedRotation::Deg270 => DisplayRotation::Deg270,
        },
        max_tile_bytes: spec.max_tile_bytes,
        supports_partial_flush: spec.supports_partial_flush,
        supports_rle: spec.supports_rle,
        refresh_hz: spec.refresh_hz,
    }
}

pub fn wire_input_to_core(input: WireInput) -> HardwareInputEvent {
    match input {
        WireInput::Button {
            code,
            state,
            timestamp_ms,
        } => HardwareInputEvent::Button {
            code,
            label: None,
            state: match state {
                1 => HardwareButtonState::Pressed,
                2 => HardwareButtonState::Repeat,
                3 => HardwareButtonState::LongPress,
                _ => HardwareButtonState::Released,
            },
            timestamp_ms,
        },
        WireInput::RotaryEncoder {
            id,
            delta,
            pressed,
            timestamp_ms,
        } => HardwareInputEvent::RotaryEncoder {
            id,
            delta,
            pressed,
            timestamp_ms,
        },
        WireInput::Touch {
            contact_id,
            x,
            y,
            phase,
            timestamp_ms,
        } => HardwareInputEvent::Touch {
            contact_id,
            x,
            y,
            phase: match phase {
                0 => HardwareTouchPhase::Down,
                1 => HardwareTouchPhase::Move,
                2 => HardwareTouchPhase::Up,
                _ => HardwareTouchPhase::Cancel,
            },
            timestamp_ms,
        },
        WireInput::Gpio {
            pin,
            high,
            timestamp_ms,
        } => HardwareInputEvent::Gpio {
            pin,
            high,
            timestamp_ms,
        },
        WireInput::SensorInt {
            channel_id,
            value,
            timestamp_ms,
        } => HardwareInputEvent::Sensor {
            channel: format!("ch_{channel_id}"),
            value: HardwareSensorValue::Int(value),
            timestamp_ms,
        },
    }
}

pub fn core_input_to_wire(event: &HardwareInputEvent) -> Option<WireInput> {
    match event {
        HardwareInputEvent::Button {
            code,
            state,
            timestamp_ms,
            ..
        } => Some(WireInput::Button {
            code: *code,
            state: match state {
                HardwareButtonState::Released => 0,
                HardwareButtonState::Pressed => 1,
                HardwareButtonState::Repeat => 2,
                HardwareButtonState::LongPress => 3,
            },
            timestamp_ms: *timestamp_ms,
        }),
        HardwareInputEvent::RotaryEncoder {
            id,
            delta,
            pressed,
            timestamp_ms,
        } => Some(WireInput::RotaryEncoder {
            id: *id,
            delta: *delta,
            pressed: *pressed,
            timestamp_ms: *timestamp_ms,
        }),
        HardwareInputEvent::Touch {
            contact_id,
            x,
            y,
            phase,
            timestamp_ms,
        } => Some(WireInput::Touch {
            contact_id: *contact_id,
            x: *x,
            y: *y,
            phase: match phase {
                HardwareTouchPhase::Down => 0,
                HardwareTouchPhase::Move => 1,
                HardwareTouchPhase::Up => 2,
                HardwareTouchPhase::Cancel => 3,
            },
            timestamp_ms: *timestamp_ms,
        }),
        HardwareInputEvent::Gpio {
            pin,
            high,
            timestamp_ms,
        } => Some(WireInput::Gpio {
            pin: *pin,
            high: *high,
            timestamp_ms: *timestamp_ms,
        }),
        HardwareInputEvent::Sensor {
            channel,
            value: HardwareSensorValue::Int(v),
            timestamp_ms,
        } => {
            let id = channel
                .strip_prefix("ch_")
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(0);
            Some(WireInput::SensorInt {
                channel_id: id,
                value: *v,
                timestamp_ms: *timestamp_ms,
            })
        }
        _ => None,
    }
}

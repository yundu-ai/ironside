use crate::pixel::EmbeddedRotation;
#[cfg(feature = "scene")]
use crate::touch::TouchEvent;
use crate::touch::{
    Ft6336u, Gt911, TouchCalibration, TouchInputMapper, TouchPhase, TouchPoint, Xpt2046,
    Xpt2046Sample,
};
use crate::wire::WireInput;

#[test]
fn ft6336u_decodes_two_simultaneous_contacts_from_i2c_frame() {
    // 13-byte burst from 0x02 (TD_STATUS = 2 contacts):
    // Contact 0: Press Down (flag=0), id=0, x=120 (0x078), y=260 (0x104), weight=42
    // Contact 1: Contact (flag=2), id=1, x=200 (0x0C8), y=50 (0x032), weight=30
    let mut regs = [0u8; 13];
    regs[0] = 0x02;
    regs[1] = 0x00; // flag=0, x[11:8]=0
    regs[2] = 0x78;
    regs[3] = 0x01; // id=0, y[11:8]=1
    regs[4] = 0x04;
    regs[5] = 42;
    regs[7] = 0x80; // flag=2, x[11:8]=0
    regs[8] = 0xC8;
    regs[9] = 0x10; // id=1, y[11:8]=0
    regs[10] = 0x32;
    regs[11] = 30;

    let mut out = [TouchPoint::default(); 2];
    let n = Ft6336u::decode_registers(&regs, &mut out).expect("ft6336u decode");
    assert_eq!(n, 2);
    assert_eq!(out[0], TouchPoint::new(0, 120, 260, 42, true));
    assert_eq!(out[1], TouchPoint::new(1, 200, 50, 30, true));

    // Also supports 15-byte burst starting at register 0x00.
    let mut full = [0u8; 15];
    full[2..15].copy_from_slice(&regs);
    assert_eq!(Ft6336u::decode_registers(&full, &mut out), Some(2));
}

#[test]
fn gt911_decodes_multitouch_and_rejects_unready_status() {
    let mut regs = [0u8; 1 + 2 * 8];
    // Not ready (bit 7 = 0) -> None
    regs[0] = 0x02;
    let mut out = [TouchPoint::default(); 5];
    assert_eq!(Gt911::decode_registers(&regs, &mut out), None);

    // Ready (0x80 | 2)
    regs[0] = 0x82;
    // Point 0: id=3, x=320, y=240, size=18
    regs[1] = 3;
    regs[2..4].copy_from_slice(&320u16.to_le_bytes());
    regs[4..6].copy_from_slice(&240u16.to_le_bytes());
    regs[6..8].copy_from_slice(&18u16.to_le_bytes());
    // Point 1: id=4, x=15, y=400, size=24
    regs[9] = 4;
    regs[10..12].copy_from_slice(&15u16.to_le_bytes());
    regs[12..14].copy_from_slice(&400u16.to_le_bytes());
    regs[14..16].copy_from_slice(&24u16.to_le_bytes());

    let n = Gt911::decode_registers(&regs, &mut out).expect("gt911 decode");
    assert_eq!(n, 2);
    assert_eq!(out[0], TouchPoint::new(3, 320, 240, 18, true));
    assert_eq!(out[1], TouchPoint::new(4, 15, 400, 24, true));
}

#[test]
fn xpt2046_median_filter_and_calibration_reject_spikes_and_rotate() {
    let cal = TouchCalibration::from_bounds(
        200,
        3800,
        300,
        3900,
        240,
        320,
        false,
        false,
        false,
        EmbeddedRotation::Deg0,
    );
    let mut xpt = Xpt2046::new(cal, 240, 320, 200);

    // Below pressure threshold -> None
    assert_eq!(
        xpt.push_sample(Xpt2046Sample {
            raw_x: 2000,
            raw_y: 2100,
            z1: 0,
            z2: 4095,
        }),
        None
    );

    // Feed 5 samples including one severe ADC glitch spike; median must remain stable near center.
    let samples = [
        (2000u16, 2100u16),
        (2010, 2090),
        (4090, 10), // glitch spike
        (1995, 2105),
        (2005, 2100),
    ];
    let mut last = None;
    for (rx, ry) in samples {
        last = xpt.push_sample(Xpt2046Sample {
            raw_x: rx,
            raw_y: ry,
            z1: 500,
            z2: 3500,
        });
    }
    let pt = last.expect("valid calibrated touch point");
    assert!((118..=121).contains(&pt.x), "expected ~120, got {}", pt.x);
    assert!((158..=161).contains(&pt.y), "expected ~160, got {}", pt.y);

    // Rotation Deg90 on a 240x320 panel maps (0, 0) -> (319, 0) and (239, 0) -> (319, 239).
    let rot90 = TouchCalibration::identity(EmbeddedRotation::Deg90);
    assert_eq!(rot90.map(0, 0, 240, 320), (319, 0));
    assert_eq!(rot90.map(239, 0, 240, 320), (319, 239));
}

#[test]
fn touch_input_mapper_debounces_jitter_and_emits_wire_and_hardware_events() {
    let mut mapper = TouchInputMapper::<4>::new(3, 1);
    let mut wire_out = [WireInput::Touch {
        contact_id: 0,
        x: 0,
        y: 0,
        phase: 0,
        timestamp_ms: 0,
    }; 4];

    // Frame 1: finger down at (50, 60)
    let n = mapper.process_frame_wire(&[TouchPoint::new(0, 50, 60, 10, true)], 10, &mut wire_out);
    assert_eq!(n, 1);
    assert_eq!(
        wire_out[0],
        WireInput::Touch {
            contact_id: 0,
            x: 50,
            y: 60,
            phase: TouchPhase::Down.to_wire_byte(),
            timestamp_ms: 10,
        }
    );

    // Frame 2: 1px jitter (< threshold 3) is suppressed
    assert_eq!(
        mapper.process_frame_wire(&[TouchPoint::new(0, 51, 61, 10, true)], 20, &mut wire_out),
        0
    );

    // Frame 3: move >= 3px emits Move
    let n = mapper.process_frame_wire(&[TouchPoint::new(0, 58, 60, 10, true)], 30, &mut wire_out);
    assert_eq!(n, 1);
    assert_eq!(
        wire_out[0],
        WireInput::Touch {
            contact_id: 0,
            x: 58,
            y: 60,
            phase: TouchPhase::Move.to_wire_byte(),
            timestamp_ms: 30,
        }
    );

    // Frame 4: single missed poll is debounced (release_debounce_polls = 1)
    assert_eq!(mapper.process_frame_wire(&[], 40, &mut wire_out), 0);

    // Frame 5: second missed poll emits Up at last stable coordinate
    let n = mapper.process_frame_wire(&[], 50, &mut wire_out);
    assert_eq!(n, 1);
    assert_eq!(
        wire_out[0],
        WireInput::Touch {
            contact_id: 0,
            x: 58,
            y: 60,
            phase: TouchPhase::Up.to_wire_byte(),
            timestamp_ms: 50,
        }
    );

    #[cfg(feature = "scene")]
    {
        let ev = TouchEvent {
            contact_id: 2,
            x: 100,
            y: 200,
            phase: TouchPhase::Down,
            timestamp_ms: 99,
        };
        assert_eq!(
            ev.to_hardware_input_event(),
            ironside_core::hardware::HardwareInputEvent::Touch {
                contact_id: 2,
                x: 100,
                y: 200,
                phase: ironside_core::hardware::HardwareTouchPhase::Down,
                timestamp_ms: 99,
            }
        );
    }
}

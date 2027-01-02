//! AppKit subview constructors and property updaters for the 6 unified `.native()` controls
//! (ADR-0041). Split out of `controls.rs` to keep every production module strictly `<= 500` lines.

#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSAutoresizingMaskOptions, NSBorderType, NSControl, NSControlStateValueOff,
    NSControlStateValueOn, NSDatePicker, NSDatePickerElementFlags, NSDatePickerStyle, NSFont,
    NSPopUpButton, NSScrollView, NSSecureTextField, NSSwitch, NSTextField, NSTextFieldBezelStyle,
    NSTextFieldDelegate, NSTextView, NSTextViewDelegate, NSView,
};
use objc2_foundation::{NSCalendar, NSDateComponents, NSPoint, NSRect, NSSize, NSString};

use ironside_core::geometry::Rect;
use ironside_core::native_control::{
    DatePickerMode, KeyboardKind, NativeControlKind, NativeSelectOption,
};

use super::super::NativeControlState;
use super::delegate::MacOsControlObserver;

pub(super) enum HostedAppKitView {
    TextField {
        view: Retained<NSTextField>,
        is_password: bool,
        last_value: String,
    },
    NumberField {
        view: Retained<NSTextField>,
        min: f64,
        max: f64,
        precision: u8,
        last_value: f64,
    },
    TextArea {
        scroll: Retained<NSScrollView>,
        view: Retained<NSTextView>,
        last_value: String,
    },
    DatePicker {
        view: Retained<NSDatePicker>,
        last_ymd: (i32, u8, u8),
    },
    Select {
        view: Retained<NSPopUpButton>,
        options: Vec<NativeSelectOption>,
        last_value: String,
    },
    Switch {
        view: Retained<NSSwitch>,
        last_checked: bool,
    },
}

pub(super) struct LiveControlEntry {
    pub(super) kind_tag: &'static str,
    pub(super) view: HostedAppKitView,
    pub(super) logical_frame: Rect<f32>,
    pub(super) is_dark: bool,
    pub(super) revision: u64,
    pub(super) last_focused: bool,
}

impl HostedAppKitView {
    pub(super) fn as_ns_view(&self) -> &NSView {
        match self {
            Self::TextField { view, .. } | Self::NumberField { view, .. } => view,
            Self::TextArea { scroll, .. } => scroll,
            Self::DatePicker { view, .. } => view,
            Self::Select { view, .. } => view,
            Self::Switch { view, .. } => view,
        }
    }

    pub(super) fn apply_appearance(&self, is_dark: bool) {
        apply_ns_view_appearance(self.as_ns_view(), is_dark);
        if let Self::TextArea { view, .. } = self {
            apply_ns_view_appearance(view, is_dark);
        }
    }

    pub(super) fn detach_observer(&self) {
        match self {
            Self::TextField { view, .. } | Self::NumberField { view, .. } => unsafe {
                view.setDelegate(None);
                view.setTarget(None);
                view.setAction(None);
            },
            Self::TextArea { view, .. } => {
                view.setDelegate(None);
            }
            Self::DatePicker { view, .. } => clear_control_action(view),
            Self::Select { view, .. } => clear_control_action(view),
            Self::Switch { view, .. } => clear_control_action(view),
        }
    }
}

pub(super) fn create_appkit_view(
    mtm: MainThreadMarker,
    rect: NSRect,
    kind: &NativeControlKind,
    is_dark: bool,
    observer: &MacOsControlObserver,
) -> HostedAppKitView {
    let created = match kind {
        NativeControlKind::TextInput {
            value,
            placeholder,
            keyboard,
            disabled,
            ..
        } => {
            let is_password = *keyboard == KeyboardKind::Password;
            let field: Retained<NSTextField> = if is_password {
                let sec = NSSecureTextField::initWithFrame(NSSecureTextField::alloc(mtm), rect);
                Retained::into_super(sec)
            } else {
                NSTextField::initWithFrame(NSTextField::alloc(mtm), rect)
            };
            style_text_field(&field, observer);
            field.setStringValue(&NSString::from_str(value));
            field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
            field.setEnabled(!disabled);
            HostedAppKitView::TextField {
                view: field,
                is_password,
                last_value: value.clone(),
            }
        }
        NativeControlKind::NumberInput {
            value,
            min,
            max,
            precision,
            disabled,
            ..
        } => {
            let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect);
            style_text_field(&field, observer);
            let text = format!("{value:.prec$}", prec = usize::from(*precision));
            field.setStringValue(&NSString::from_str(&text));
            field.setEnabled(!disabled);
            HostedAppKitView::NumberField {
                view: field,
                min: *min,
                max: *max,
                precision: *precision,
                last_value: *value,
            }
        }
        NativeControlKind::TextArea {
            value, disabled, ..
        } => {
            let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect);
            scroll.setBorderType(NSBorderType::BezelBorder);
            scroll.setHasVerticalScroller(true);
            scroll.setHasHorizontalScroller(false);
            scroll.setAutohidesScrollers(true);
            scroll.setDrawsBackground(true);

            let inner = NSRect::new(NSPoint::new(0.0, 0.0), scroll.contentSize());
            let tv = NSTextView::initWithFrame(NSTextView::alloc(mtm), inner);
            tv.setRichText(false);
            tv.setAllowsUndo(true);
            tv.setHorizontallyResizable(false);
            tv.setVerticallyResizable(true);
            tv.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
            tv.setTextContainerInset(NSSize::new(4.0, 6.0));
            let font = NSFont::systemFontOfSize(13.0);
            tv.setFont(Some(&font));
            tv.setString(&NSString::from_str(value));
            tv.setEditable(!disabled);
            let proto: &ProtocolObject<dyn NSTextViewDelegate> = ProtocolObject::from_ref(observer);
            tv.setDelegate(Some(proto));
            scroll.setDocumentView(Some(&tv));

            HostedAppKitView::TextArea {
                scroll,
                view: tv,
                last_value: value.clone(),
            }
        }
        NativeControlKind::DatePicker {
            year,
            month,
            day,
            mode,
            disabled,
            ..
        } => {
            let dp = NSDatePicker::initWithFrame(NSDatePicker::alloc(mtm), rect);
            dp.setDatePickerStyle(NSDatePickerStyle::TextFieldAndStepper);
            dp.setDatePickerElements(date_picker_elements(*mode));
            dp.setEnabled(!disabled);
            set_date_picker_ymd(&dp, *year, *month, *day);
            wire_control_action(&dp, observer);
            HostedAppKitView::DatePicker {
                view: dp,
                last_ymd: (*year, *month, *day),
            }
        }
        NativeControlKind::Select {
            options,
            selected_value,
            disabled,
            ..
        } => {
            let popup =
                NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), rect, false);
            popup.setBordered(true);
            popup.setEnabled(!disabled);
            sync_popup_items(&popup, options, selected_value);
            wire_control_action(&popup, observer);
            HostedAppKitView::Select {
                view: popup,
                options: options.clone(),
                last_value: selected_value.clone(),
            }
        }
        NativeControlKind::Switch {
            checked, disabled, ..
        } => {
            let sw = NSSwitch::initWithFrame(NSSwitch::alloc(mtm), rect);
            sw.setEnabled(!disabled);
            sw.setState(if *checked {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            wire_control_action(&sw, observer);
            HostedAppKitView::Switch {
                view: sw,
                last_checked: *checked,
            }
        }
    };

    created.as_ns_view().setWantsLayer(true);
    created.apply_appearance(is_dark);
    created
}

pub(super) fn update_control_props(entry: &mut LiveControlEntry, state: &NativeControlState) {
    if entry.is_dark != state.descriptor.is_dark {
        entry.is_dark = state.descriptor.is_dark;
        entry.view.apply_appearance(entry.is_dark);
    }

    let stale_revision =
        state.descriptor.sync_revision > 0 && state.descriptor.sync_revision < entry.revision;
    entry.revision = entry.revision.max(state.descriptor.sync_revision);
    match (&mut entry.view, &state.descriptor.kind) {
        (
            HostedAppKitView::TextField {
                view, last_value, ..
            },
            NativeControlKind::TextInput {
                value,
                placeholder,
                disabled,
                ..
            },
        ) => {
            view.setEnabled(!disabled);
            view.setPlaceholderString(Some(&NSString::from_str(placeholder)));
            if !stale_revision && *last_value != *value {
                *last_value = value.clone();
                view.setStringValue(&NSString::from_str(value));
            }
        }
        (
            HostedAppKitView::NumberField {
                view,
                min,
                max,
                precision,
                last_value,
            },
            NativeControlKind::NumberInput {
                value,
                min: nmin,
                max: nmax,
                precision: nprec,
                disabled,
                ..
            },
        ) => {
            (*min, *max, *precision) = (*nmin, *nmax, *nprec);
            view.setEnabled(!disabled);
            if !stale_revision && (*last_value - *value).abs() > 1e-6 {
                *last_value = *value;
                let text = format!("{value:.prec$}", prec = usize::from(*nprec));
                view.setStringValue(&NSString::from_str(&text));
            }
        }
        (
            HostedAppKitView::TextArea {
                scroll,
                view,
                last_value,
            },
            NativeControlKind::TextArea {
                value, disabled, ..
            },
        ) => {
            let content = scroll.contentSize();
            view.setMinSize(content);
            view.setEditable(!disabled);
            if !stale_revision && *last_value != *value {
                *last_value = value.clone();
                view.setString(&NSString::from_str(value));
            }
        }
        (
            HostedAppKitView::DatePicker { view, last_ymd },
            NativeControlKind::DatePicker {
                year,
                month,
                day,
                mode,
                disabled,
                ..
            },
        ) => {
            view.setDatePickerElements(date_picker_elements(*mode));
            view.setEnabled(!disabled);
            if !stale_revision && *last_ymd != (*year, *month, *day) {
                *last_ymd = (*year, *month, *day);
                set_date_picker_ymd(view, *year, *month, *day);
            }
        }
        (
            HostedAppKitView::Select {
                view,
                options,
                last_value,
            },
            NativeControlKind::Select {
                options: next_opts,
                selected_value,
                disabled,
                ..
            },
        ) => {
            view.setEnabled(!disabled);
            if !stale_revision && (*options != *next_opts || *last_value != *selected_value) {
                *options = next_opts.clone();
                *last_value = selected_value.clone();
                sync_popup_items(view, next_opts, selected_value);
            }
        }
        (
            HostedAppKitView::Switch { view, last_checked },
            NativeControlKind::Switch {
                checked, disabled, ..
            },
        ) => {
            view.setEnabled(!disabled);
            if !stale_revision && *last_checked != *checked {
                *last_checked = *checked;
                view.setState(if *checked {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
            }
        }
        _ => {}
    }
}

fn style_text_field(field: &NSTextField, observer: &MacOsControlObserver) {
    field.setEditable(true);
    field.setSelectable(true);
    field.setBezeled(true);
    field.setBezelStyle(NSTextFieldBezelStyle::RoundedBezel);
    field.setDrawsBackground(true);
    let font = NSFont::systemFontOfSize(13.0);
    field.setFont(Some(&font));
    let proto: &ProtocolObject<dyn NSTextFieldDelegate> = ProtocolObject::from_ref(observer);
    unsafe {
        field.setDelegate(Some(proto));
    }
    wire_control_action(field, observer);
}

fn wire_control_action(control: &NSControl, observer: &MacOsControlObserver) {
    let target: &AnyObject = observer;
    unsafe {
        control.setTarget(Some(target));
        control.setAction(Some(sel!(onControlAction:)));
    }
}

fn clear_control_action(control: &NSControl) {
    unsafe {
        control.setTarget(None);
        control.setAction(None);
    }
}

fn apply_ns_view_appearance(view: &NSView, is_dark: bool) {
    let name = unsafe {
        if is_dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    if let Some(appearance) = NSAppearance::appearanceNamed(name) {
        view.setAppearance(Some(&appearance));
    }
}

fn date_picker_elements(mode: DatePickerMode) -> NSDatePickerElementFlags {
    match mode {
        DatePickerMode::Date => NSDatePickerElementFlags::YearMonthDay,
        DatePickerMode::Time => NSDatePickerElementFlags::HourMinute,
        DatePickerMode::DateTime => {
            NSDatePickerElementFlags::YearMonthDay | NSDatePickerElementFlags::HourMinute
        }
    }
}

fn set_date_picker_ymd(dp: &NSDatePicker, year: i32, month: u8, day: u8) {
    let comps = NSDateComponents::new();
    comps.setYear(year as isize);
    comps.setMonth(isize::from(month));
    comps.setDay(isize::from(day));
    if let Some(date) = NSCalendar::currentCalendar().dateFromComponents(&comps) {
        dp.setDateValue(&date);
    }
}

fn sync_popup_items(popup: &NSPopUpButton, options: &[NativeSelectOption], selected: &str) {
    popup.removeAllItems();
    for opt in options {
        popup.addItemWithTitle(&NSString::from_str(&opt.label));
    }
    if let Some(idx) = options.iter().position(|o| o.value == selected) {
        popup.selectItemAtIndex(idx as isize);
    }
}

pub(super) fn to_ns_rect((x, y, w, h): (f64, f64, f64, f64)) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w.max(1.0), h.max(1.0)))
}

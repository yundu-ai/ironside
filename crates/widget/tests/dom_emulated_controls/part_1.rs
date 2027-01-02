use super::*;

#[test]
fn form_state_validation_rules_and_form_field_rendering_and_semantics() {
    set_theme_mode(ThemeMode::Dark);
    let form = FormState::new();
    let email = form.add_field(
        "email",
        "",
        vec![
            ValidationRule::Required,
            ValidationRule::MinLength(5),
            ValidationRule::MaxLength(32),
            ValidationRule::Contains("@".into()),
            ValidationRule::custom(|v| {
                if v.ends_with(".dev") {
                    Ok(())
                } else {
                    Err("Must end with .dev".into())
                }
            }),
        ],
    );
    let note = form.register("note", FormFieldState::new("ok"));

    assert_eq!(form.len(), 2);
    assert!(!form.is_empty());
    assert!(!form.is_valid());
    assert!(!form.validate_all());
    assert_eq!(email.error.get().as_deref(), Some("This field is required"));
    assert!(email.touched.get());
    assert!(note.is_valid());

    // Mount FormField and verify required asterisk, error text color, and semantic Alert node.
    let mut h = UiTestHarness::mount(
        FormField::new("Email", email.clone(), |_| {
            WidgetNode::text("input-placeholder")
        })
        .helper_text("Work address")
        .semantic_key(SemanticKey::new("form/email").unwrap()),
        Size::new(360.0, 120.0),
    );

    let texts = h.rendered_texts();
    assert!(texts.iter().any(|t| t == "Email"));
    assert!(texts.iter().any(|t| t == " *"));
    assert!(texts.iter().any(|t| t == "This field is required"));
    assert!(h.scene().draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Text { text, color, .. }
            if text == "This field is required" && *color == ThemeTokens::dark().status_danger
    )));

    let sem = h.semantic_tree().unwrap();
    let field_node = sem
        .get_by_key(&SemanticKey::new("form/email").unwrap())
        .unwrap();
    assert_eq!(field_node.role, SemanticRole::Section);
    assert_eq!(
        field_node.value.as_deref(),
        Some("error: This field is required")
    );
    let err_node = sem
        .get_by_key(&SemanticKey::new("form/email/error").unwrap())
        .unwrap();
    assert_eq!(err_node.role, SemanticRole::Alert);
    assert_eq!(err_node.state.live_region, LiveRegionPoliteness::Polite);

    // Step through MinLength -> Contains -> Custom -> Valid.
    email.set_value("a@b");
    assert_eq!(
        email.error.get().as_deref(),
        Some("Must be at least 5 characters")
    );
    email.set_value("abcdef");
    assert_eq!(email.error.get().as_deref(), Some("Must contain \"@\""));
    email.set_value("user@example.com");
    assert_eq!(email.error.get().as_deref(), Some("Must end with .dev"));
    email.set_value("user@ironside.dev");
    assert!(form.validate_all());
    assert!(form.is_valid());
    assert_eq!(email.error.get(), None);

    h.update();
    assert!(h.rendered_texts().iter().any(|t| t == "Work address"));
    let sem_valid = h.semantic_tree().unwrap();
    assert!(
        sem_valid
            .get_by_key(&SemanticKey::new("form/email/error").unwrap())
            .is_none()
    );

    // Direct explicit validate(&[ValidationRule]) and reset().
    assert!(!note.validate(&[ValidationRule::MaxLength(1)]));
    assert!(note.error.get().is_some());
    form.reset();
    assert_eq!(email.value.get(), "");
    assert!(!email.touched.get());
    assert_eq!(email.error.get(), None);
    assert_eq!(note.value.get(), "ok");
    assert_eq!(note.error.get(), None);
}

#[test]
fn simple_date_calendar_math_and_date_picker_navigation_and_selection() {
    // Pure calendar arithmetic checks.
    assert!(SimpleDate::is_leap_year(2000));
    assert!(SimpleDate::is_leap_year(2024));
    assert!(!SimpleDate::is_leap_year(1900));
    assert!(!SimpleDate::is_leap_year(2023));
    assert_eq!(SimpleDate::days_in_month(2024, 2), 29);
    assert_eq!(SimpleDate::days_in_month(2025, 2), 28);
    assert_eq!(SimpleDate::days_in_month(2026, 4), 30);
    assert_eq!(SimpleDate::new(2000, 1, 1).day_of_week(), 6); // Saturday
    assert_eq!(SimpleDate::new(2024, 2, 29).day_of_week(), 4); // Thursday
    assert_eq!(SimpleDate::new(2026, 12, 23).day_of_week(), 3); // Wednesday
    assert_eq!(SimpleDate::new(2026, 3, 5).format_iso(), "2026-03-05");
    assert_eq!(
        SimpleDate::new(2024, 1, 31).next_month(),
        SimpleDate::new(2024, 2, 29)
    );
    assert_eq!(
        SimpleDate::new(2026, 1, 15).prev_month(),
        SimpleDate::new(2025, 12, 15)
    );
    assert_eq!(
        SimpleDate::new(2026, 12, 31).add_days(1),
        SimpleDate::new(2027, 1, 1)
    );
    assert_eq!(
        SimpleDate::new(2026, 3, 1).add_days(-1),
        SimpleDate::new(2026, 2, 28)
    );

    // DatePicker interaction: open with Space, step days/months via keyboard, commit with Enter.
    let selected = Signal::new(SimpleDate::new(2026, 3, 10));
    let open = Signal::new(false);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let changes_cb = Rc::clone(&changes);

    let mut h = UiTestHarness::mount(
        DatePicker::new(selected)
            .open_signal(open)
            .label("Due date")
            .on_change(move |d| changes_cb.borrow_mut().push(d))
            .semantic_key(SemanticKey::new("form/due-date").unwrap()),
        Size::new(400.0, 360.0),
    );

    assert!(h.rendered_texts().iter().any(|t| t == "2026-03-10"));
    h.press_key(Key::Tab, Modifiers::default()).unwrap();
    h.press_key(Key::Character(" ".into()), Modifiers::default())
        .unwrap();
    assert!(open.get());
    assert_eq!(h.runtime().overlay_stack().len(), 1);
    assert!(h.rendered_texts().iter().any(|t| t == "March 2026"));

    let sem = h.semantic_tree().unwrap();
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("form/due-date").unwrap())
            .unwrap()
            .role,
        SemanticRole::Button
    );
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("form/due-date/calendar").unwrap())
            .unwrap()
            .role,
        SemanticRole::Dialog
    );

    // Next month via PageDown -> April 2026, then step +1 day & +7 days (April 18), then -1 day (April 17).
    h.press_key(Key::PageDown, Modifiers::default()).unwrap();
    assert!(h.rendered_texts().iter().any(|t| t == "April 2026"));
    h.press_key(Key::ArrowRight, Modifiers::default()).unwrap();
    h.press_key(Key::ArrowDown, Modifiers::default()).unwrap();
    h.press_key(Key::ArrowLeft, Modifiers::default()).unwrap();
    h.press_key(Key::Enter, Modifiers::default()).unwrap();

    assert!(!open.get());
    assert_eq!(selected.get(), SimpleDate::new(2026, 4, 17));
    assert_eq!(*changes.borrow(), vec![SimpleDate::new(2026, 4, 17)]);

    // Reopen with Key::Space and cancel with Escape (selected remains unchanged).
    h.press_key(Key::Space, Modifiers::default()).unwrap();
    assert!(open.get());
    h.press_key(Key::ArrowUp, Modifiers::default()).unwrap();
    h.press_key(Key::Escape, Modifiers::default()).unwrap();
    assert!(!open.get());
    assert_eq!(selected.get(), SimpleDate::new(2026, 4, 17));
}

#[test]
fn color_picker_updates_from_sliders_palette_swatches_and_external_signal() {
    let color = Signal::new(Color::rgb(16, 32, 48));
    let log = Rc::new(RefCell::new(Vec::new()));
    let log_cb = Rc::clone(&log);

    let mut h = UiTestHarness::mount(
        ColorPicker::new(color)
            .label("Accent")
            .on_change(move |c| log_cb.borrow_mut().push(c))
            .semantic_key(SemanticKey::new("theme/accent").unwrap()),
        Size::new(360.0, 260.0),
    );

    assert!(h.rendered_texts().iter().any(|t| t == "#102030"));
    let sem = h.semantic_tree().unwrap();
    let color_node = sem
        .get_by_key(&SemanticKey::new("theme/accent").unwrap())
        .unwrap();
    assert_eq!(color_node.role, SemanticRole::Color);
    assert_eq!(color_node.value.as_deref(), Some("#102030"));

    // Focus first slider (R) via Tab and step right -> R becomes 17 (#112030).
    h.press_key(Key::Tab, Modifiers::default()).unwrap();
    h.press_key(Key::ArrowRight, Modifiers::default()).unwrap();
    assert_eq!(color.get(), Color::rgb(17, 32, 48));
    assert!(h.rendered_texts().iter().any(|t| t == "#112030"));

    // Tab past G and B sliders to first preset swatch and activate with Key::Space.
    h.press_key(Key::Tab, Modifiers::default()).unwrap(); // G
    h.press_key(Key::Tab, Modifiers::default()).unwrap(); // B
    h.press_key(Key::Tab, Modifiers::default()).unwrap(); // Swatch 0
    h.press_key(Key::Space, Modifiers::default()).unwrap();
    assert_eq!(color.get(), DEFAULT_COLOR_PALETTE[0]);
    assert!(h.rendered_texts().iter().any(|t| t == "#EF4444"));
    assert_eq!(log.borrow().last().copied(), Some(DEFAULT_COLOR_PALETTE[0]));

    // External signal mutation syncs readout.
    color.set(Color::rgb(0, 128, 255));
    h.update();
    assert!(h.rendered_texts().iter().any(|t| t == "#0080FF"));
}

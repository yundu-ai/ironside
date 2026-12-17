use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, Modifiers, OverlaySpec, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::Style;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{
    DataTable, TableColumn, TableRowData, TableState, TextInput, TextInputMode, UiTestHarness,
};

#[test]
fn seam_example_text_input_typing_and_ime_commit() {
    let editor = Signal::new(TextEditor::new());
    let mut harness = UiTestHarness::mount(
        TextInput::new(editor.clone())
            .mode(TextInputMode::SingleLine)
            .width(240.0)
            .semantic_key(SemanticKey::new("form/url").unwrap()),
        Size::new(320.0, 80.0),
    );

    harness.runtime_mut().focus_next();
    harness
        .commit_ime("https://example.invalid/archive.tar.zst")
        .unwrap();

    assert_eq!(editor.get().text, "https://example.invalid/archive.tar.zst");
    let sem = harness.semantic_tree().unwrap();
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("form/url").unwrap())
            .unwrap()
            .role,
        SemanticRole::TextInput
    );
    assert!(
        harness
            .rendered_texts()
            .iter()
            .any(|t| t.contains("archive.tar.zst"))
    );
}

#[test]
fn seam_example_table_multi_selection_assertions() {
    let rows = vec![
        TableRowData::new("r1", vec!["alpha.bin".into(), "12 MB/s".into()]),
        TableRowData::new("r2", vec!["beta.bin".into(), "8 MB/s".into()]),
        TableRowData::new("r3", vec!["gamma.bin".into(), "5 MB/s".into()]),
    ];
    let state = Signal::new(TableState::new(vec![
        TableColumn::new("name", "Name", 160.0),
        TableColumn::new("speed", "Speed", 100.0),
    ]));

    let mut harness = UiTestHarness::mount(
        DataTable::new(rows.clone(), state.clone(), 28.0, 140.0)
            .semantic_key(SemanticKey::new("tasks/table").unwrap()),
        Size::new(300.0, 200.0),
    );

    let ordered: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
    let mut st = state.get();
    st.select_row(&ordered, 0, false, false);
    st.select_row(&ordered, 2, true, false); // Shift-range select r1..=r3
    state.set(st);
    harness.update();

    assert_eq!(state.get().selected_rows.len(), 3);
    assert!(harness.rendered_texts().iter().any(|t| t == "alpha.bin"));
}

struct ModalDialogDemo {
    open: Signal<bool>,
}

impl Component for ModalDialogDemo {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let open_ev = self.open.clone();
        ctx.on_event(move |event| {
            if matches!(event, Event::Dismiss(_)) {
                open_ev.set(false);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let mut children = vec![WidgetNode::text("Main Page")];
        if self.open.get() {
            children.push(WidgetNode::overlay(
                OverlaySpec::modal(),
                WidgetNode::container(vec![WidgetNode::text("Confirm Deletion")]).with_style(
                    Style {
                        width: Some(200.0),
                        height: Some(80.0),
                        ..Style::default()
                    },
                ),
            ));
        }
        WidgetNode::container(children).with_style(Style {
            width: Some(400.0),
            height: Some(300.0),
            ..Style::default()
        })
    }
}

#[test]
fn seam_example_modal_dialog_open_and_escape_dismiss() {
    let open = Signal::new(false);
    let mut harness = UiTestHarness::mount(
        ModalDialogDemo { open: open.clone() },
        Size::new(400.0, 300.0),
    );
    assert!(
        !harness
            .rendered_texts()
            .iter()
            .any(|t| t == "Confirm Deletion")
    );

    open.set(true);
    harness.update();
    assert!(harness.runtime().has_modal_overlay());
    assert!(
        harness
            .rendered_texts()
            .iter()
            .any(|t| t == "Confirm Deletion")
    );

    harness
        .press_key(Key::Escape, Modifiers::default())
        .unwrap();
    assert!(!open.get());
    assert!(!harness.runtime().has_modal_overlay());
    assert!(
        !harness
            .rendered_texts()
            .iter()
            .any(|t| t == "Confirm Deletion")
    );
}

use ironside_core::geometry::Size;
use ironside_core::text::TextEditor;
use ironside_widget::{ThemeMode, UiTestHarness, set_theme_mode, theme_signal};

use crate::model::Status;
use crate::state::{AppState, TASK_COUNT};

#[test]
fn starts_with_1000_tasks_and_ticks_progress() {
    let state = AppState::new(None);
    assert_eq!(state.downloads.get().len(), TASK_COUNT as usize);
    let before: f64 = state.downloads.get().iter().map(|d| d.done_mb).sum();
    state.tick();
    let after: f64 = state.downloads.get().iter().map(|d| d.done_mb).sum();
    assert!(after > before);
}

#[test]
fn dialog_creates_task_from_url_and_rejects_empty() {
    let state = AppState::new(None);
    assert!(!state.submit_dialog());
    state.url.set(TextEditor::with_text(
        "https://example.invalid/files/中文文件.zip",
    ));
    assert!(state.submit_dialog());
    let list = state.downloads.get();
    let last = list.last().expect("task");
    assert_eq!(last.name, "中文文件.zip");
    assert_eq!(list.len(), TASK_COUNT as usize + 1);
}

#[test]
fn selection_pause_and_delete_commands() {
    let state = AppState::new(None);
    let mut table = state.table.get();
    table.selected_rows.insert("1".into());
    table.selected_rows.insert("2".into());
    state.table.set(table);
    state.press("dm/delete");
    assert_eq!(state.downloads.get().len(), TASK_COUNT as usize - 2);
    assert!(state.selected_ids().is_empty());

    let find = |id: u32| {
        state
            .downloads
            .get()
            .into_iter()
            .find(|d| d.id == id)
            .unwrap()
    };
    let was_active = matches!(find(3).status, Status::Downloading | Status::Queued);
    state.toggle_pause(&[3]);
    if was_active {
        assert_eq!(find(3).status, Status::Paused);
        state.toggle_pause(&[3]);
        assert_eq!(find(3).status, Status::Downloading);
    }
}

#[test]
fn dropped_file_creates_task() {
    let state = AppState::new(None);
    state.add_dropped("/tmp/some/archive.tar.gz");
    assert_eq!(state.downloads.get().last().unwrap().name, "archive.tar.gz");
}

#[test]
fn theme_buttons_switch_modes() {
    let state = AppState::new(None);
    state.press("dm/theme/light");
    assert_eq!(theme_signal().get().mode, ThemeMode::Light);
    state.press("dm/theme/dark");
    assert_eq!(theme_signal().get().mode, ThemeMode::Dark);
    set_theme_mode(ThemeMode::Dark);
}

#[test]
fn ui_renders_virtualized_rows_modal_and_settings() {
    let state = AppState::new(None);
    let mut harness = UiTestHarness::mount(crate::new_root(&state, 12.0), Size::new(980.0, 720.0));
    let texts = harness.rendered_texts();
    assert!(texts.iter().any(|t| t.contains("新建下载")));
    // Virtualization: only a window of the 1000 rows is materialized.
    let row_texts = texts
        .iter()
        .filter(|t| t.starts_with("sample-file-"))
        .count();
    assert!(
        row_texts > 0 && row_texts < 60,
        "mounted rows = {row_texts}"
    );

    state.press("dm/new");
    harness.update();
    assert!(harness.runtime().has_modal_overlay());
    assert!(
        harness
            .rendered_texts()
            .iter()
            .any(|t| t.contains("保存目录") || t.contains("/"))
    );
    state.press("dm/dialog/cancel");
    harness.update();
    assert!(!harness.runtime().has_modal_overlay());

    state.page.set("settings".into());
    harness.update();
    assert!(
        harness
            .rendered_texts()
            .iter()
            .any(|t| t.contains("下载完成通知"))
    );
}

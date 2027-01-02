//! Right-hand file inspector showing metadata, line-budget gauge, and real selectable source code.

use std::rc::Rc;

use ironside_core::component::WidgetNode;
use ironside_core::style::Overflow;
use ironside_widget::{CircularProgress, SelectableText, current_theme_tokens, rsx};

use crate::scanner::format_bytes;
use crate::state::PilotState;
use crate::theme::{badge, body, divider, key, muted, subtle_button, title};

pub fn build_inspector(st: &Rc<PilotState>) -> WidgetNode {
    let t = current_theme_tokens();
    let selected = st.selected_path.get();
    let snap = st.snapshot.get();
    let max_lines = st.max_lines_usize();
    let entry = selected
        .as_deref()
        .and_then(|p| snap.files.iter().find(|f| f.rel_path == p));

    let metadata_section: Vec<WidgetNode> = if let Some(file) = entry {
        let ratio = (file.line_count as f32 / max_lines.max(1) as f32).clamp(0.0, 1.0);
        let ring_color = if file.is_oversized(max_lines) {
            t.status_warning
        } else {
            t.status_success
        };
        let path_copy = file.rel_path.clone();
        let path_open = file.rel_path.clone();
        let s_copy = Rc::clone(st);
        let s_open = Rc::clone(st);

        vec![
            rsx! {
                <Row items-center gap={10}>
                    <Component
                        value={CircularProgress::new(ratio)
                            .size(40.0)
                            .stroke_width(4.0)
                            .fill_color(ring_color)
                            .label("行数占比")}
                    />
                    <Col items-stretch gap={3}>
                        {body(file.name.clone())}
                        {muted(file.rel_path.clone())}
                        <Row items-center gap={4}>
                            {badge(file.language.clone(), t.accent_primary)}
                            {badge(format!("{} 行", file.line_count), ring_color)}
                            {badge(format_bytes(file.size_bytes), t.text_muted)}
                        </Row>
                    </Col>
                </Row>
            },
            rsx! {
                <Row items-center gap={6}>
                    {subtle_button("复制路径", "pilot/insp/copy-path", move || {
                        s_copy.clipboard.write_text(&path_copy);
                        s_copy.status.set(format!("已复制路径：{path_copy}"));
                    })}
                    {subtle_button("打开所在目录", "pilot/insp/open-dir", move || {
                        s_open.open_in_file_manager(&path_open);
                    })}
                </Row>
            },
        ]
    } else {
        vec![muted("点击表格行或检索结果以预览真实文件内容。")]
    };

    rsx! {
        <Col
            gap={8}
            grow={1}
            p={8}
            bg={t.surface_panel}
            rounded={8}
            border={(1, t.border_normal)}
        >
            {title("文件源码检查器", 14.5)}
            {divider()}
            {metadata_section}
            {divider()}
            <Container
                p={8}
                bg={t.surface_canvas}
                rounded={6}
                overflow={Overflow::Auto}
                grow={1}
            >
                <Component
                    value={SelectableText::new(st.preview_text.get())
                        .clipboard(std::sync::Arc::clone(&st.clipboard))
                        .semantic_key(key("pilot/insp/preview"))}
                />
            </Container>
        </Col>
    }
}

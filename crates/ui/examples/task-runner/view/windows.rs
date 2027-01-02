//! Real OS child windows for `task-runner`:
//! 1. `DetachedLogWindow`: dedicated streaming log window for a single job.
//! 2. `FloatingHudWindow`: frameless always-on-top mini progress HUD with drag and quick-stop.

use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::style::Overflow;
use ironside_widget::{ProgressBar, SelectableText, current_theme_tokens, rsx};

use crate::state::RunnerState;
use crate::theme::{badge, body, danger_button, divider, muted, subtle_button, title};

pub struct DetachedLogWindow {
    pub state: Rc<RunnerState>,
    pub job_id: String,
}

impl Component for DetachedLogWindow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let t = current_theme_tokens();
        let job_name = self
            .state
            .jobs
            .get()
            .into_iter()
            .find(|j| j.id == self.job_id)
            .map(|j| format!("{} · {}", j.name, j.command_line()))
            .unwrap_or_else(|| self.job_id.clone());
        let lines = self.state.logs_for_job(Some(&self.job_id));
        let text = if lines.is_empty() {
            "等待该作业输出日志...".to_string()
        } else {
            lines
                .iter()
                .map(|l| format!("[{:>6}ms][{}] {}", l.elapsed_ms, l.stream.tag(), l.text))
                .collect::<Vec<_>>()
                .join("\n")
        };

        let s_run = Rc::clone(&self.state);
        let s_stop = Rc::clone(&self.state);
        let s_copy = Rc::clone(&self.state);
        let jid_run = self.job_id.clone();
        let jid_stop = self.job_id.clone();
        let text_copy = text.clone();

        rsx! {
            <Col gap={8} p={12} bg={t.surface_canvas}>
                <Row items-center gap={8}>
                    {title(job_name, 14.5)}
                    {subtle_button("重跑", "runner/child-log/run", move || {
                        s_run.run_jobs(std::slice::from_ref(&jid_run), false);
                    })}
                    {danger_button("停止", "runner/child-log/stop", move || {
                        s_stop.cancel_job(&jid_stop);
                    })}
                    {subtle_button("复制", "runner/child-log/copy", move || {
                        s_copy.clipboard.write_text(&text_copy);
                    })}
                </Row>
                {divider()}
                <Container
                    p={10}
                    bg={t.surface_panel}
                    rounded={6}
                    overflow={Overflow::Auto}
                    grow={1}
                >
                    <Component
                        value={SelectableText::new(text)
                            .clipboard(std::sync::Arc::clone(&self.state.clipboard))}
                    />
                </Container>
            </Col>
        }
    }
}

pub struct FloatingHudWindow {
    pub state: Rc<RunnerState>,
}

impl Component for FloatingHudWindow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let t = current_theme_tokens();
        let (ok, running, queued, failed, idle) = self.state.queue_counts();
        let total = (ok + running + queued + failed + idle).max(1);
        let done = ok + failed;
        let fraction = done as f32 / total as f32;

        let s_drag = Rc::clone(&self.state);
        let s_stop = Rc::clone(&self.state);
        let s_close = Rc::clone(&self.state);

        rsx! {
            <Col gap={7} p={12} bg={t.surface_panel}>
                <Row items-center gap={6}>
                    {title("Task Runner HUD", 13.5)}
                    {badge(format!("跑 {running} / 排 {queued}"), t.accent_primary)}
                </Row>
                <Component
                    value={ProgressBar::determinate(fraction)
                        .width(230.0)
                        .height(8.0)
                        .fill_color(if failed > 0 {
                            t.status_danger
                        } else {
                            t.accent_primary
                        })}
                />
                {body(format!("完成 {done}/{total} · 成功 {ok} · 失败 {failed}"))}
                {muted(self.state.status.get())}
                <Row items-center gap={6}>
                    {subtle_button("拖动", "runner/hud/drag", move || {
                        if let Some(cb) = s_drag.bridge.borrow().drag_hud_window.clone() {
                            cb();
                        }
                    })}
                    {danger_button("全停", "runner/hud/stop", move || {
                        s_stop.cancel_all();
                    })}
                    {subtle_button("关闭", "runner/hud/close", move || {
                        if let Some(cb) = s_close.bridge.borrow().close_hud_window.clone() {
                            cb();
                        }
                    })}
                </Row>
            </Col>
        }
    }
}

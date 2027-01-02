//! Job form submission, recipe I/O, AgentKernel approval decisions, and log/count selectors for
//! `RunnerState`.

use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalId, ApprovalStatus, DispatchOutcome,
};
use ironside_core::text::TextEditor;
use serde_json::json;

use crate::recipe::{JobGroup, JobSpec, PipelineRecipe, split_args};
use crate::runner::{JobRunState, JobStatus, LogLine, LogStream};

use super::RunnerState;

impl RunnerState {
    pub fn submit_add_job(&self) -> bool {
        let name = self.form_name.get().text.trim().to_string();
        let program = self.form_program.get().text.trim().to_string();
        if name.is_empty() || program.is_empty() {
            self.status.set("请填写作业名称与执行程序".to_string());
            return false;
        }
        let args = split_args(&self.form_args.get().text);
        let group = JobGroup::parse(&self.form_group.get());
        let id = format!("custom-{}", self.jobs.get().len() + 1);
        let spec = JobSpec {
            id: id.clone(),
            name: name.clone(),
            group,
            program: program.clone(),
            args: args.clone(),
            working_dir: self.workspace.get().display().to_string(),
            enabled: true,
        };
        let mut list = self.jobs.get();
        list.push(spec);
        self.jobs.set(list);
        self.focused_job_id.set(Some(id.clone()));

        let _ = self
            .kernel
            .dispatch(ActionRequest::new(
                Actor::human("desktop-user"),
                "runner.add_job",
                json!({
                    "id": id,
                    "name": name,
                    "program": program,
                    "args": args.join(" "),
                    "group": group.as_str(),
                }),
            ))
            .wait();
        self.refresh_kernel();

        self.form_name.set(TextEditor::new());
        self.form_program.set(TextEditor::new());
        self.form_args.set(TextEditor::new());
        self.add_dialog_open.set(false);
        self.status.set(format!("已创建作业：{name}"));
        true
    }

    pub fn remove_job(&self, job_id: &str) {
        self.cancel_job(job_id);
        let mut list = self.jobs.get();
        list.retain(|j| j.id != job_id);
        self.jobs.set(list);
        let _ = self
            .kernel
            .dispatch(ActionRequest::new(
                Actor::human("desktop-user"),
                "runner.remove_job",
                json!({ "job_id": job_id }),
            ))
            .wait();
        self.refresh_kernel();
    }

    /// Simulates an external AI Agent attempting to register an arbitrary shell command, triggering
    /// Ironside's native human Approval guard.
    pub fn simulate_agent_custom_job(&self) {
        let req = ActionRequest::new(
            Actor::agent("ci-optimizer-agent").with_session("runner-local"),
            "runner.add_job",
            json!({
                "id": format!("agent-job-{}", self.approvals.get().len() + 1),
                "name": "Agent 提议：检查大文件",
                "program": "git",
                "args": "status --short",
                "group": "custom"
            }),
        );
        match self.kernel.dispatch(req).wait() {
            Ok(DispatchOutcome::PendingApproval(rec)) => {
                self.inspector_tab.set("approvals".to_string());
                self.status.set(format!(
                    "已拦截 AI Agent 注册自定义命令请求（审批单 #{}），请复核",
                    rec.id
                ));
            }
            Ok(DispatchOutcome::Applied(_)) => {
                self.status.set("作业注册请求已应用".to_string());
            }
            Err(err) => self.status.set(format!("请求失败：{err:?}")),
        }
        self.refresh_kernel();
    }

    pub fn decide_approval(&self, id: ApprovalId, approve: bool) {
        let decision = if approve {
            ApprovalDecision::Approve {
                reason: Some("操作员已审查命令参数并批准".into()),
            }
        } else {
            ApprovalDecision::Reject {
                reason: "操作员拒绝执行未知外部命令".into(),
            }
        };
        let target_req = self
            .approvals
            .get()
            .into_iter()
            .find(|a| a.id == id)
            .map(|a| a.request);

        if self
            .kernel
            .decide_approval(id, Actor::human("desktop-operator"), decision)
            .wait()
            .is_ok()
        {
            if approve
                && let Some(req) = target_req
                && req.action == "runner.add_job"
                && let (Some(jid), Some(name), Some(program)) = (
                    req.params.get("id").and_then(|v| v.as_str()),
                    req.params.get("name").and_then(|v| v.as_str()),
                    req.params.get("program").and_then(|v| v.as_str()),
                )
            {
                let args = req
                    .params
                    .get("args")
                    .and_then(|v| v.as_str())
                    .map(split_args)
                    .unwrap_or_default();
                let mut list = self.jobs.get();
                list.retain(|j| j.id != jid);
                list.push(JobSpec {
                    id: jid.to_string(),
                    name: name.to_string(),
                    group: JobGroup::Custom,
                    program: program.to_string(),
                    args,
                    working_dir: self.workspace.get().display().to_string(),
                    enabled: true,
                });
                self.jobs.set(list);
                self.status
                    .set(format!("已批准审批单 #{id} 并加入作业清单"));
            } else {
                self.status.set(format!("审批单 #{id} 已拒绝"));
            }
        }
        self.refresh_kernel();
    }

    pub fn build_recipe(&self) -> PipelineRecipe {
        PipelineRecipe {
            name: self
                .workspace
                .get()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("pipeline")
                .to_string(),
            max_concurrency: self.concurrency_usize(),
            skip_succeeded: self.skip_succeeded.get(),
            jobs: self.jobs.get(),
        }
    }

    pub fn apply_recipe(&self, recipe: PipelineRecipe) {
        self.max_concurrency
            .set(recipe.max_concurrency.clamp(1, 8) as f64);
        self.skip_succeeded.set(recipe.skip_succeeded);
        self.focused_job_id
            .set(recipe.jobs.first().map(|j| j.id.clone()));
        self.status.set(format!(
            "已导入配方「{}」（{} 个作业）",
            recipe.name,
            recipe.jobs.len()
        ));
        self.jobs.set(recipe.jobs);
        self.sync_concurrency();
    }

    pub fn logs_for_job(&self, job_id: Option<&str>) -> Vec<LogLine> {
        let needle = self.log_filter_text.get().text.trim().to_lowercase();
        let only_err = self.log_only_stderr.get();
        self.logs
            .get()
            .into_iter()
            .filter(|line| {
                if let Some(target) = job_id
                    && line.job_id != target
                {
                    return false;
                }
                if only_err && line.stream != LogStream::Stderr {
                    return false;
                }
                needle.is_empty() || line.text.to_lowercase().contains(&needle)
            })
            .collect()
    }

    pub fn queue_counts(&self) -> (usize, usize, usize, usize, usize) {
        let states = self.run_states.get();
        let mut ok = 0;
        let mut running = 0;
        let mut queued = 0;
        let mut failed = 0;
        let mut idle = 0;
        for j in self.jobs.get() {
            match states
                .get(&j.id)
                .map(JobRunState::effective_status)
                .unwrap_or(JobStatus::Idle)
            {
                JobStatus::Succeeded | JobStatus::Skipped => ok += 1,
                JobStatus::Running => running += 1,
                JobStatus::Queued => queued += 1,
                JobStatus::Failed | JobStatus::Cancelled => failed += 1,
                JobStatus::Idle => idle += 1,
            }
        }
        (ok, running, queued, failed, idle)
    }

    pub fn pending_approval_count(&self) -> usize {
        self.approvals
            .get()
            .iter()
            .filter(|a| a.status == ApprovalStatus::Pending)
            .count()
    }
}

#![cfg(feature = "mcp")]

#[cfg(not(target_arch = "wasm32"))]
use std::collections::VecDeque;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{self, BufReader, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Condvar, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_protocol::jsonrpc::JsonRpcRequest;
#[cfg(not(target_arch = "wasm32"))]
use ironside_protocol::mcp::serve_stream_with_push;
use ironside_protocol::mcp::{McpActionCache, McpServerAdapter};
use ironside_protocol::telemetry::NoopProtocolTelemetry;
use serde_json::{Value, json};

mod part_1;
mod part_2;

struct CountedTaskApp {
    tasks: Vec<(u64, String)>,
    next_id: u64,
    actions_calls: Arc<AtomicUsize>,
}

impl CountedTaskApp {
    fn sample(actions_calls: Arc<AtomicUsize>) -> Self {
        Self {
            tasks: vec![(1, "Seed Task".into())],
            next_id: 2,
            actions_calls,
        }
    }
}

impl KernelApp for CountedTaskApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("ironside.mcp.session.test", "Session Test App", "0.6.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        self.actions_calls.fetch_add(1, Ordering::SeqCst);
        vec![ActionDescriptor::new(
            "task.create",
            "Create Task",
            "Create a new task item",
            ActionRisk::Write,
            json!({
                "type": "object",
                "properties": { "title": { "type": "string", "minLength": 1 } },
                "required": ["title"],
                "additionalProperties": false
            }),
        )]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "task.create" => {
                let title = request.params["title"].as_str().unwrap().to_string();
                let id = self.next_id;
                self.next_id += 1;
                self.tasks.push((id, title.clone()));
                Ok(json!({ "id": id, "title": title }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("board")?, SemanticRole::Document)
                .with_label("Session Test App"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("board/tasks")?, SemanticRole::List),
        )?;
        for (id, title) in &self.tasks {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("board/tasks/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(title.clone()),
            )?;
        }
        b.build()
    }
}

fn permissive_kernel_config() -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("task.*")
        .with_max_risk(ActionRisk::Write),
    );
    KernelConfig::default().with_policy(policy)
}

#[cfg(not(target_arch = "wasm32"))]
struct PipeBuffer {
    bytes: VecDeque<u8>,
    closed: bool,
}

#[cfg(not(target_arch = "wasm32"))]
struct PipeChannel {
    state: Mutex<PipeBuffer>,
    ready: Condvar,
}

#[cfg(not(target_arch = "wasm32"))]
struct PipeReader {
    channel: Arc<PipeChannel>,
}

#[cfg(not(target_arch = "wasm32"))]
struct PipeWriter {
    channel: Arc<PipeChannel>,
}

#[cfg(not(target_arch = "wasm32"))]
fn blocking_pipe() -> (PipeWriter, PipeReader) {
    let channel = Arc::new(PipeChannel {
        state: Mutex::new(PipeBuffer {
            bytes: VecDeque::new(),
            closed: false,
        }),
        ready: Condvar::new(),
    });
    (
        PipeWriter {
            channel: Arc::clone(&channel),
        },
        PipeReader { channel },
    )
}

#[cfg(not(target_arch = "wasm32"))]
impl PipeReader {
    fn read_line_timeout(&self, timeout: Duration) -> Option<String> {
        let deadline = Instant::now() + timeout;
        let mut guard = self.channel.state.lock().unwrap();
        loop {
            if let Some(pos) = guard.bytes.iter().position(|&b| b == b'\n') {
                let mut line = Vec::with_capacity(pos + 1);
                for _ in 0..=pos {
                    line.push(guard.bytes.pop_front().unwrap());
                }
                return Some(String::from_utf8(line).expect("utf-8 line"));
            }
            if guard.closed {
                if guard.bytes.is_empty() {
                    return None;
                }
                let rest: Vec<u8> = guard.bytes.drain(..).collect();
                return Some(String::from_utf8(rest).expect("utf-8 tail"));
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let (new_guard, wait_res) = self
                .channel
                .ready
                .wait_timeout(guard, deadline - now)
                .unwrap();
            guard = new_guard;
            if wait_res.timed_out() && !guard.closed && !guard.bytes.iter().any(|&b| b == b'\n') {
                return None;
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Read for PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut guard = self.channel.state.lock().unwrap();
        while guard.bytes.is_empty() && !guard.closed {
            guard = self.channel.ready.wait(guard).unwrap();
        }
        if guard.bytes.is_empty() {
            return Ok(0);
        }
        let n = buf.len().min(guard.bytes.len());
        for slot in buf.iter_mut().take(n) {
            *slot = guard.bytes.pop_front().unwrap();
        }
        Ok(n)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Write for PipeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut guard = self.channel.state.lock().unwrap();
        if guard.closed {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed"));
        }
        guard.bytes.extend(buf);
        self.channel.ready.notify_all();
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.channel.ready.notify_all();
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for PipeWriter {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.channel.state.lock() {
            guard.closed = true;
            self.channel.ready.notify_all();
        }
    }
}

use std::hint::black_box;
use std::time::Instant;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, Revision,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, compute_rfc6902_patch,
};
use serde_json::{Value, json};

const ITEMS: usize = 998; // 1 root + 1 list + 998 items = 1,000 nodes

struct LargeListApp {
    items: Vec<String>,
}

impl LargeListApp {
    fn new() -> Self {
        Self {
            items: (0..ITEMS).map(|i| format!("task-{i}")).collect(),
        }
    }
}

impl KernelApp for LargeListApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("bench.list", "Bench List", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![ActionDescriptor::new(
            "list.rename",
            "Rename",
            "Rename a list item",
            ActionRisk::Write,
            json!({
                "type": "object",
                "properties": {
                    "index": { "type": "integer", "minimum": 0 },
                    "title": { "type": "string", "minLength": 1 }
                },
                "required": ["index", "title"],
                "additionalProperties": false
            }),
        )]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        let idx = request
            .params
            .get("index")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let title = request
            .params
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("updated");
        if let Some(slot) = self.items.get_mut(idx) {
            *slot = title.to_string();
        }
        Ok(json!({ "index": idx }))
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("bench")?, SemanticRole::Document)
                .with_label("Bench"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("bench/list")?, SemanticRole::List),
        )?;
        for (i, title) in self.items.iter().enumerate() {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("bench/list/item:{i}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(title.clone())
                .with_value(title.clone()),
            )?;
        }
        b.build()
    }
}

fn measure_median_us(warmup: usize, batches: usize, batch_size: usize, mut f: impl FnMut()) -> f64 {
    for _ in 0..warmup {
        for _ in 0..batch_size {
            f();
        }
    }
    let mut samples = Vec::with_capacity(batches);
    for _ in 0..batches {
        let start = Instant::now();
        for _ in 0..batch_size {
            f();
        }
        samples.push(start.elapsed().as_secs_f64() * 1_000_000.0 / batch_size as f64);
    }
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

fn main() {
    let mut app = LargeListApp::new();
    let prev = app.project_semantic_tree().unwrap();
    app.items[500] = "task-500-updated".to_string();
    let next = app.project_semantic_tree().unwrap();
    assert_eq!(prev.len(), 1_000);

    let patch_us = measure_median_us(3, 25, 5, || {
        let p = compute_rfc6902_patch(
            black_box(&prev),
            black_box(&next),
            Revision::new(0),
            Revision::new(1),
        );
        assert!(!p.operations.is_empty());
        black_box(p);
    });
    println!("rfc6902_patch_1000_nodes_single_change   | median={patch_us:>10.3} us");

    let mut kernel = AgentKernel::mount_with_config(
        LargeListApp::new(),
        KernelConfig::default().with_action_log_capacity(64),
    )
    .unwrap();
    let human = Actor::human("bench");
    let mut tick = 0usize;
    let commit_us = measure_median_us(3, 25, 5, || {
        tick += 1;
        let out = kernel
            .dispatch(ActionRequest::new(
                human.clone(),
                "list.rename",
                json!({ "index": 500, "title": format!("v-{tick}") }),
            ))
            .unwrap();
        black_box(out);
    });
    println!("kernel_commit_1000_nodes_single_update   | median={commit_us:>10.3} us");
}

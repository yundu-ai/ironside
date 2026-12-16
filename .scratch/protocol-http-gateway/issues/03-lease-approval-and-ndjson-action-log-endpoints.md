# 03: `EditLease`、`Approval` 治理端点与 NDJSON `Action Log` 导出

**What to build:** 在 `crates/protocol/src/http/handlers/governance.rs` 补齐人机并发治理与确定性审计导出端点：覆盖软性 **EditLease** 列表/申请/续约/释放（`GET /v1/leases`、`PUT /v1/leases/{*key}`、`DELETE /v1/leases/{*key}`）、原生 **Approval** 查询与裁决（`GET /v1/approvals`、`GET /v1/approvals/{id}`、`POST /v1/approvals/{id}/{approve,reject,cancel}`），以及 **Action Log** 标准 `application/x-ndjson` 导出（`GET /v1/action-log`），形成「`202 Accepted` + `Location` → 查询审批 → 人类批准/拒绝 → NDJSON 导出与离线确定性重放」完整闭环。

**Blocked by:** `02: 语义树观测与带 Schema 校验的 Action 调度端点`

**Status:** done

- [x] 在 `crates/protocol/src/http/handlers/governance.rs` 实现 **EditLease** 管理端点（严格 ≤ 500 行）：
  - `GET /v1/leases`：接入 `semantic.observe`（`Read`）守卫，返回当前全部活动 `EditLease` 列表与 `X-Ironside-Revision`
  - `PUT /v1/leases/{*key}`：接入 `lease.manage`（`Write`, `target = Some(key)`）守卫，Body 为 `{ ttl_ticks }`（校验 `ttl_ticks >= 1`），调用 `kernel.acquire_edit_lease(key, actor, ttl_ticks).await`——同一持有者幂等续约返回 `200 OK`（`EditLease`）；被他人持有活动冲突租约映射为 `409 Conflict`（`urn:ironside:problem:lease-conflict`）；节点不存在映射为 `404 Not Found`
  - `DELETE /v1/leases/{*key}`：接入 `lease.manage`（`Write`, `target = Some(key)`）守卫，调用 `kernel.release_edit_lease(key, actor).await`——释放成功返回 `204 No Content`，不存在本人持有的该租约返回 `404 Not Found` RFC 9457
- [x] 在 `governance.rs` 实现 **Approval** 查询与裁决端点：
  - `GET /v1/approvals`：接入 `approval.read`（`Read`）守卫，支持 `?status=pending`（默认）、`all`、`approved`、`rejected`、`expired`、`cancelled`（非法 status 返回 `400 Bad Request`）
  - `GET /v1/approvals/{id}`：接入 `approval.read`（`Read`）守卫，按 `ApprovalId` 返回单条 `ApprovalRecord`（不存在返回 `404 Not Found`），与 `POST /v1/actions/{action}` 的 `202 Accepted` `Location` 头形成闭环
  - `POST /v1/approvals/{id}/approve`（Body `{ reason? }`）、`/reject`（Body `{ reason }`）、`/cancel`（Body `{ reason }`）：调用 `kernel.decide_approval(ApprovalId::new(id), actor, decision).await`，精确映射权限拒绝（Agent 尝试自批 → `403 Forbidden`）、审批单不存在（`404 Not Found`）、非挂起或已过时作废（`ApprovalNotPending` / `ApprovalStale` → `409 Conflict`）、活动租约阻断（`409 Conflict`），批准成功返回 `200 OK`（`ApprovalResolutionDto`）+ 新 `ETag`
- [x] 在 `governance.rs` 实现 `GET /v1/action-log`：
  - 接入 `action_log.export`（`Read`）守卫，调用 `kernel.export_action_log_ndjson().await`
  - 响应 `200 OK`、`Content-Type: application/x-ndjson; charset=utf-8`、`X-Ironside-Revision: <n>`，每行均为通过 `CoreSchemaName::ActionLogEntry` 校验的标准 JSON 记录（含透传的 `traceparent` 与 `patch`）
- [x] 在 `crates/protocol/tests/http_gateway_contract.rs`（内存 `oneshot` Seam）补全回归测试：
  - 验证人类通过 `PUT /v1/leases/{*key}` 持有租约后，Agent `POST /v1/actions/{action}` 触发 `409 Conflict`（`lease_conflict`），续约与 `DELETE` 释放后恢复可写
  - 验证 Agent 发起高风险动作返回 `202 Accepted` + `Location` → `GET Location` 查询到 `Pending` 审批单 → Agent 自批被 `403 Forbidden` 拦截 → 人类 `POST .../approve` 成功推进 `Revision` → 重复审批返回 `409 Conflict`；另测状态演进后批准过期审批单返回 `409 Conflict`（`approval_stale`）以及 `reject`/`cancel` 分支
  - 验证 `GET /v1/action-log` 返回 `application/x-ndjson`，每行通过 Draft 2020-12 `ActionLogEntry` Schema 校验，且直接喂入 `ironside_kernel::replay_action_log_ndjson` 后还原出字节等价的 `SemanticTree` 与 `Revision`
- [x] 质量门禁全部通过（含默认特性与 `--features http`）：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy -p ironside-protocol --all-targets --features http --locked -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings` 及 `-p ironside-protocol --all-targets --features http --locked --target x86_64-unknown-linux-gnu -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` 及 `-p ironside-protocol --all-targets --features http --locked --target x86_64-pc-windows-msvc -- -D warnings`
  - `cargo test --workspace --locked` 与 `cargo test -p ironside-protocol --features http --locked`
  - `cargo build -p ironside-ui --examples --locked`
  - 扫描确认所有生产源文件严格 ≤ 500 行

## Comments

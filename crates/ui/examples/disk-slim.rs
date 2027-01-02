//! DiskSlim — 本地磁盘清理服务（disk-slim）的原生 macOS 客户端示例。
//!
//! 先启动 disk-slim 服务：
//!   node ~/codes/works/disk-slim/server/bin/disk-slim.mjs
//!
//! 再运行本示例：
//!   cargo run -p ironside-ui --example disk-slim --locked
//!
//! 客户端通过本机 HTTP API（127.0.0.1:8787）拉取扫描报告并执行白名单清理。

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::style::Color;
use ironside_core::theme::ThemeTokens;
use ironside_platform::WindowConfig;
use ironside_reactivity::Signal;
use ironside_ui::desktop_host::{DesktopEventProxy, HostExtensionHooks, WinitHost};
use ironside_widget::{current_theme_tokens, rsx};
use serde::Deserialize;

const SERVICE_ADDR: &str = "127.0.0.1:8787";

#[derive(Debug, Clone, Deserialize)]
struct Report {
    disk: Option<Disk>,
    items: Vec<Item>,
    stats: Stats,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Disk {
    total_bytes: u64,
    used_bytes: u64,
    avail_bytes: u64,
    used_percent: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    name: String,
    path: String,
    hint: String,
    category: String,
    safety: String,
    cleanable: bool,
    size_bytes: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stats {
    safe_bytes: u64,
    caution_bytes: u64,
    cleanable_count: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CleanResponse {
    results: Vec<CleanResult>,
    total_freed_bytes: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CleanResult {
    ok: bool,
    message: String,
    freed_bytes: u64,
}

/// Events sent from HTTP background threads to the UI thread.
enum Command {
    Report(Result<Report, String>),
    Cleaned(Result<CleanResponse, String>),
}

type RefreshCallback = Rc<dyn Fn()>;
type CleanCallback = Rc<dyn Fn(String)>;

struct AppState {
    report: Signal<Option<Report>>,
    status: Signal<String>,
    busy_id: Signal<Option<String>>,
    notice: Signal<String>,
    refresh: RefCell<Option<RefreshCallback>>,
    clean: RefCell<Option<CleanCallback>>,
}

impl AppState {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            report: Signal::new(None),
            status: Signal::new("正在连接 disk-slim 服务…".to_string()),
            busy_id: Signal::new(None),
            notice: Signal::new(String::new()),
            refresh: RefCell::new(None),
            clean: RefCell::new(None),
        })
    }

    fn request_refresh(&self) {
        if let Some(f) = self.refresh.borrow().as_ref() {
            f();
        }
    }

    fn request_clean(&self, id: String) {
        if let Some(f) = self.clean.borrow().as_ref() {
            self.busy_id.set(Some(id.clone()));
            f(id);
        }
    }
}

// ---------- Minimal HTTP client (std only) ----------

fn http_request(method: &str, path: &str, body: Option<&str>) -> Result<String, String> {
    let mut stream = TcpStream::connect(SERVICE_ADDR)
        .map_err(|e| format!("无法连接 disk-slim 服务（{SERVICE_ADDR}）：{e}。请先启动服务。"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(300)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let body = body.unwrap_or("");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {SERVICE_ADDR}\r\nAccept: application/json\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("发送请求失败：{e}"))?;

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("读取响应失败：{e}"))?;
    let text = String::from_utf8_lossy(&raw);
    let (head, payload) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "无效的 HTTP 响应".to_string())?;
    let status_line = head.lines().next().unwrap_or_default();
    if !status_line.contains(" 200 ") {
        return Err(format!("服务返回错误：{status_line}"));
    }
    Ok(payload.to_string())
}

fn fetch_report() -> Result<Report, String> {
    let body = http_request("GET", "/api/report", None)?;
    serde_json::from_str(&body).map_err(|e| format!("解析报告失败：{e}"))
}

fn clean_item(id: &str) -> Result<CleanResponse, String> {
    let payload = serde_json::json!({ "ids": [id] }).to_string();
    let body = http_request("POST", "/api/clean", Some(&payload))?;
    serde_json::from_str(&body).map_err(|e| format!("解析清理结果失败：{e}"))
}

// ---------- Formatting helpers ----------

fn fmt_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn shorten_path(p: &str, home: &str) -> String {
    if !home.is_empty() && p.starts_with(home) {
        format!("~{}", &p[home.len()..])
    } else {
        p.to_string()
    }
}

fn category_glyph(category: &str) -> &'static str {
    match category {
        "rust-target" => "R",
        "package-manager" => "P",
        "app-cache" => "C",
        "dev-cache" => "D",
        "trash" => "T",
        _ => "K",
    }
}

fn stat_card(t: ThemeTokens, label: &'static str, value: String, value_color: Color) -> WidgetNode {
    rsx! {
        <Col grow={1} gap={2} p={10} rounded={10} bg={t.surface_control}>
            <Text color={t.text_muted} font-size={11}>{label.to_string()}</Text>
            <Text bold font-size={18} color={value_color}>{value}</Text>
        </Col>
    }
}

// ---------- View ----------

struct DiskSlimApp {
    state: Rc<AppState>,
}

impl Component for DiskSlimApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = &self.state;
        let t = current_theme_tokens();
        let report = st.report.get();
        let busy = st.busy_id.get();
        let status = st.status.get();
        let notice = st.notice.get();

        let st_refresh = Rc::clone(st);
        let header = rsx! {
            <Row items-center justify-between gap={12}>
                <Col gap={2}>
                    <Text bold font-size={22} color={t.text_title}>"DiskSlim"</Text>
                    <Text color={t.text_muted} font-size={12}>"macOS 磁盘清理 · 本地服务 127.0.0.1:8787"</Text>
                </Col>
                <Row items-center gap={10}>
                    <Text color={t.text_muted} font-size={12}>{status.clone()}</Text>
                    <Button on_click={move || st_refresh.request_refresh()}>"重新扫描"</Button>
                </Row>
            </Row>
        };

        let hero = match &report {
            None => rsx! {
                <Col gap={6} p={16} rounded={14} border={(1, t.border_normal)} bg={t.surface_panel}>
                    <Text bold font-size={16} color={t.text_title}>"正在连接并扫描磁盘…"</Text>
                    <Text color={t.text_muted} font-size={12}>"首次扫描通常需要 30–60 秒，请确认 disk-slim 服务已启动。"</Text>
                    <Text color={t.text_muted} font-size={12}>{status.clone()}</Text>
                </Col>
            },
            Some(r) => {
                let (avail, total, used, pct) = r
                    .disk
                    .as_ref()
                    .map(|d| (d.avail_bytes, d.total_bytes, d.used_bytes, d.used_percent))
                    .unwrap_or((0, 0, 0, 0));
                let disk_line = format!(
                    "已用 {} / 共 {}（{}%）",
                    fmt_bytes(used),
                    fmt_bytes(total),
                    pct
                );
                let safe_card = stat_card(
                    t,
                    "可安全清理",
                    fmt_bytes(r.stats.safe_bytes),
                    t.status_success,
                );
                let caution_card = stat_card(
                    t,
                    "谨慎清理",
                    fmt_bytes(r.stats.caution_bytes),
                    t.status_warning,
                );
                let count_card = stat_card(
                    t,
                    "可清理项",
                    format!("{} 项", r.stats.cleanable_count),
                    t.text_title,
                );
                rsx! {
                    <Col gap={10} p={16} rounded={14} border={(1, t.border_normal)} bg={t.surface_panel}>
                        <Row items-end gap={8}>
                            <Text bold font-size={34} color={t.text_title}>{fmt_bytes(avail)}</Text>
                            <Text color={t.text_muted} font-size={14}>" 可用"</Text>
                            <Spacer />
                            <Text color={t.text_muted} font-size={12}>{disk_line}</Text>
                        </Row>
                        <Row w-full h={10} rounded={999} bg={t.surface_control} overflow-hidden>
                            <Block w-pct={pct as f32} h={10} rounded={999} bg={t.accent_primary} />
                        </Row>
                        <Row gap={10}>
                            {safe_card}
                            {caution_card}
                            {count_card}
                        </Row>
                    </Col>
                }
            }
        };

        let st_clean = Rc::clone(st);
        let list: WidgetNode = match &report {
            None => rsx! { <Col /> },
            Some(r) => {
                let home = std::env::var("HOME").unwrap_or_default();
                let rows: Vec<WidgetNode> = r
                    .items
                    .iter()
                    .map(|item| {
                        let st_item = Rc::clone(&st_clean);
                        let (safety_label, safety_color) = match item.safety.as_str() {
                            "safe" => ("● 可安全清理", t.status_success),
                            "caution" => ("● 谨慎清理", t.status_warning),
                            _ => ("● 保留项", t.text_muted),
                        };
                        let is_busy = busy.as_deref() == Some(item.id.as_str());
                        let path_label = shorten_path(&item.path, &home);
                        let glyph = category_glyph(&item.category);
                        let clean_button = item.cleanable.then(|| {
                            let st_click = Rc::clone(&st_item);
                            let id = item.id.clone();
                            let label = if is_busy { "清理中…" } else { "清理" };
                            rsx! {
                                <Button on_click={move || {
                                    if !is_busy {
                                        st_click.request_clean(id.clone());
                                    }
                                }}>{label.to_string()}</Button>
                            }
                        });
                        rsx! {
                            <Row items-center gap={10} p={10} rounded={12} border={(1, t.border_normal)} bg={t.surface_panel}>
                                <Col w={34} h={34} items-center justify-center rounded={8} bg={t.surface_control}>
                                    <Text bold color={t.accent_primary}>{glyph.to_string()}</Text>
                                </Col>
                                <Col grow={1} gap={2}>
                                    <Row items-center gap={8}>
                                        <Text bold>{item.name.clone()}</Text>
                                        <Text font-size={11} color={safety_color}>{safety_label.to_string()}</Text>
                                    </Row>
                                    <Text color={t.text_muted} font-size={12}>{item.hint.clone()}</Text>
                                    <Text mono truncate color={t.text_muted} font-size={11}>{path_label}</Text>
                                </Col>
                                <Col items-end gap={4}>
                                    <Text bold>{fmt_bytes(item.size_bytes)}</Text>
                                    {clean_button}
                                </Col>
                            </Row>
                        }
                    })
                    .collect();
                rsx! { <Col gap={8}>{rows}</Col> }
            }
        };

        let footer = rsx! {
            <Row items-center justify-between gap={10}>
                <Text color={t.text_muted} font-size={12}>{status}</Text>
                <Text color={t.text_muted} font-size={12}>{notice}</Text>
            </Row>
        };

        rsx! {
            <Col h-full items-stretch gap={12} p={16} bg={t.surface_canvas}>
                {header}
                {hero}
                <Col grow={1} scroll-y gap={8}>
                    {list}
                </Col>
                {footer}
            </Col>
        }
    }
}

fn main() {
    let state = AppState::new();

    let state_ready = Rc::clone(&state);
    let state_cmd = Rc::clone(&state);

    let hooks = HostExtensionHooks::<Command> {
        on_window_ready: Some(Box::new(
            move |_controller, proxy: DesktopEventProxy<Command>| {
                let p_refresh = proxy.clone();
                *state_ready.refresh.borrow_mut() = Some(Rc::new(move || {
                    let p = p_refresh.clone();
                    std::thread::spawn(move || {
                        let _ = p.send_custom(Command::Report(fetch_report()));
                    });
                }));

                let p_clean = proxy.clone();
                *state_ready.clean.borrow_mut() = Some(Rc::new(move |id: String| {
                    let p = p_clean.clone();
                    std::thread::spawn(move || {
                        let _ = p.send_custom(Command::Cleaned(clean_item(&id)));
                    });
                }));

                state_ready.request_refresh();
            },
        )),
        on_custom_event: Some(Box::new(move |cmd, _controller, app| {
            match cmd {
                Command::Report(Ok(report)) => {
                    state_cmd.report.set(Some(report));
                    state_cmd.status.set("已连接 disk-slim 服务".to_string());
                }
                Command::Report(Err(err)) => {
                    state_cmd.status.set(err);
                }
                Command::Cleaned(Ok(res)) => {
                    state_cmd.busy_id.set(None);
                    let first = res.results.first();
                    let ok = first.is_some_and(|r| r.ok);
                    let summary = first
                        .map(|r| r.message.clone())
                        .unwrap_or_else(|| "清理完成".to_string());
                    let freed = res
                        .total_freed_bytes
                        .max(res.results.iter().map(|r| r.freed_bytes).sum::<u64>());
                    let freed_label = if freed > 0 {
                        format!(" · 释放 {}", fmt_bytes(freed))
                    } else {
                        String::new()
                    };
                    let prefix = if ok { "清理成功" } else { "清理失败" };
                    state_cmd
                        .notice
                        .set(format!("{prefix}：{summary}{freed_label}"));
                    state_cmd.status.set("正在重新扫描…".to_string());
                    state_cmd.request_refresh();
                }
                Command::Cleaned(Err(err)) => {
                    state_cmd.busy_id.set(None);
                    state_cmd.status.set(err);
                }
            }
            app.flush_external_updates()
        })),
        ..HostExtensionHooks::default()
    };

    let config = WindowConfig::new("DiskSlim", 820, 720);
    if let Err(err) = WinitHost::run_with_extensions(config, DiskSlimApp { state }, None, hooks) {
        eprintln!("desktop host error: {err}");
        std::process::exit(1);
    }
}

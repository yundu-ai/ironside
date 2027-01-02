//! Embedded zero-dependency dark-mode Web DevTools SPA (7 panels + live WebSocket hot-reload).
//!
//! Strictly compiled into Layer 5 host tooling (`ironside-devtools` / `ironside-cli`) only;
//! never shipped inside any target application runtime or production bundle.

pub(super) const DEVTOOLS_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>Ironside DevTools</title>
<style>
:root{--bg:#0d1117;--panel:#161b22;--border:#30363d;--text:#e6edf3;--muted:#8b949e;--accent:#58a6ff;--ok:#3fb950;--warn:#d29922;--err:#f85149;--chip:#21262d;--mono:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--text);font:13px/1.45 -apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif;height:100vh;display:flex;flex-direction:column}
header{display:flex;align-items:center;gap:12px;padding:8px 14px;background:var(--panel);border-bottom:1px solid var(--border);flex-wrap:wrap}
.brand{font-weight:700;letter-spacing:.2px;color:var(--accent)}.pill{padding:2px 8px;border-radius:99px;font-size:11px;font-family:var(--mono);background:var(--chip);border:1px solid var(--border)}
.pill.ok{color:var(--ok);border-color:#238636}.pill.warn{color:var(--warn);border-color:#9e6a03}.pill.err{color:var(--err);border-color:#da3633}
.spacer{flex:1}button{background:var(--chip);color:var(--text);border:1px solid var(--border);border-radius:6px;padding:4px 10px;cursor:pointer;font-size:12px}
button:hover{border-color:var(--accent)}nav{display:flex;gap:2px;padding:0 12px;background:var(--panel);border-bottom:1px solid var(--border);overflow-x:auto}
.tab{padding:8px 12px;cursor:pointer;color:var(--muted);border-bottom:2px solid transparent;white-space:nowrap;user-select:none}
.tab:hover{color:var(--text)}.tab.active{color:var(--text);border-bottom-color:var(--accent);font-weight:600}
.badge{margin-left:5px;padding:1px 6px;border-radius:10px;background:var(--chip);font:11px var(--mono);color:var(--muted)}
main{flex:1;overflow:auto;padding:14px}.panel{display:none}.panel.active{display:block}
.grid2{display:grid;grid-template-columns:1.3fr 1fr;gap:12px}@media(max-width:900px){.grid2{grid-template-columns:1fr}}
.card{background:var(--panel);border:1px solid var(--border);border-radius:8px;padding:12px;margin-bottom:12px}
.card h3{margin:0 0 8px;font-size:12px;text-transform:uppercase;letter-spacing:.5px;color:var(--muted)}
table{width:100%;border-collapse:collapse;font:12px var(--mono)}th,td{text-align:left;padding:6px 8px;border-bottom:1px solid var(--border);vertical-align:top}
th{color:var(--muted);font-weight:600;position:sticky;top:0;background:var(--panel)}tr:hover td{background:#1c2128}
.tree-row{font:12px var(--mono);padding:3px 6px;border-radius:4px;cursor:pointer;display:flex;gap:8px;align-items:center}
.tree-row:hover,.tree-row.sel{background:#1f6feb33}.muted{color:var(--muted)}.mono{font-family:var(--mono)}
.bar-wrap{height:8px;background:var(--chip);border-radius:4px;overflow:hidden;margin:6px 0}.bar{height:100%;background:var(--accent)}
.toolbar{display:flex;gap:8px;margin-bottom:10px;align-items:center;flex-wrap:wrap}
input[type=search],select{background:var(--bg);color:var(--text);border:1px solid var(--border);border-radius:6px;padding:4px 8px;font-size:12px}
canvas{width:100%;height:180px;background:#0a0e14;border:1px solid var(--border);border-radius:6px;display:block}
.tag{display:inline-block;padding:1px 6px;border-radius:4px;font:11px var(--mono);background:var(--chip)}
.sev-error{color:var(--err)}.sev-warn{color:var(--warn)}.sev-info{color:var(--accent)}.sev-debug{color:var(--muted)}
.cards-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(260px,1fr));gap:12px}
</style>
</head>
<body>
<header>
  <span class="brand">IRONSIDE DEVTOOLS</span>
  <span id="ws-pill" class="pill warn">connecting...</span>
  <span id="reload-pill" class="pill">ready</span>
  <span id="rev-pill" class="pill">rev 0</span>
  <span id="qr-pill" class="pill" style="display:none"></span>
  <span class="spacer"></span>
  <button onclick="sendAction({action:'refresh'})">Refresh</button>
</header>
<nav id="tabs">
  <div class="tab active" data-tab="elements">Elements<span class="badge" id="b-elements">0</span></div>
  <div class="tab" data-tab="performance">Performance<span class="badge" id="b-performance">0</span></div>
  <div class="tab" data-tab="console">Console &amp; ActionLog<span class="badge" id="b-console">0</span></div>
  <div class="tab" data-tab="reactivity">Reactivity<span class="badge" id="b-reactivity">0</span></div>
  <div class="tab" data-tab="cache">Cache<span class="badge" id="b-cache">0</span></div>
  <div class="tab" data-tab="storage">Storage<span class="badge" id="b-storage">0</span></div>
  <div class="tab" data-tab="network">Network<span class="badge" id="b-network">0</span></div>
</nav>
<main>
  <section id="p-elements" class="panel active">
    <div class="grid2">
      <div class="card"><h3>LayoutTree &amp; SemanticTree</h3><div id="tree-view" class="muted">Waiting for UI snapshot...</div></div>
      <div>
        <div class="card"><h3>Selected Node / Box Model</h3><div id="node-detail" class="mono muted">Click a node to inspect &amp; highlight</div></div>
        <div class="card"><h3>Doctor &amp; WCAG Audit</h3><div id="audit-view" class="muted">No findings</div></div>
      </div>
    </div>
  </section>
  <section id="p-performance" class="panel">
    <div class="card"><h3>Frame Timeline (ms) — 8.3ms (120Hz) &amp; 16.6ms (60Hz) budgets</h3><canvas id="perf-canvas" width="960" height="180"></canvas></div>
    <div class="card"><h3>Frame Report Summary</h3><div id="perf-summary" class="mono muted">No frame samples yet</div></div>
  </section>
  <section id="p-console" class="panel">
    <div class="toolbar">
      <input id="console-filter" type="search" placeholder="Filter logs &amp; actions..." oninput="renderAll()"/>
      <select id="sev-filter" onchange="renderAll()"><option value="all">All Severities</option><option value="error">Error</option><option value="warn">Warn</option><option value="info">Info</option><option value="debug">Debug</option></select>
    </div>
    <div class="grid2">
      <div class="card"><h3>Structured Console</h3><div style="max-height:60vh;overflow:auto"><table><thead><tr><th>Seq</th><th>Level</th><th>Layer</th><th>Target</th><th>Message</th></tr></thead><tbody id="logs-body"></tbody></table></div></div>
      <div class="card"><h3>ActionLog &amp; Event Stream</h3><div style="max-height:60vh;overflow:auto"><table><thead><tr><th>Seq</th><th>Kind</th><th>Target</th><th>Detail</th><th>us</th></tr></thead><tbody id="actions-body"></tbody></table></div></div>
    </div>
  </section>
  <section id="p-reactivity" class="panel">
    <div class="toolbar">
      <span id="react-stats" class="pill">writes: 0 | recomputes: 0</span>
      <button onclick="sendAction({action:'clear_reactivity'})">Clear Graph</button>
    </div>
    <div class="grid2">
      <div class="card"><h3>Signal / Memo / Effect Hotspots</h3><table><thead><tr><th>Node</th><th>Kind</th><th>Writes</th><th>Recomputes</th><th>Subs</th></tr></thead><tbody id="react-nodes"></tbody></table></div>
      <div class="card"><h3>Dependency Edges</h3><table><thead><tr><th>Source</th><th>Target</th></tr></thead><tbody id="react-edges"></tbody></table></div>
    </div>
  </section>
  <section id="p-cache" class="panel"><div id="cache-grid" class="cards-grid"></div></section>
  <section id="p-storage" class="panel">
    <div class="toolbar"><input id="storage-filter" type="search" placeholder="Filter key / provider / scope..." oninput="renderAll()"/></div>
    <div class="card"><h3>OS &amp; Application Storage Providers</h3><table><thead><tr><th>Provider</th><th>Scope</th><th>Key</th><th>Value Preview</th><th>Bytes</th></tr></thead><tbody id="storage-body"></tbody></table></div>
  </section>
  <section id="p-network" class="panel">
    <div class="toolbar">
      <input id="net-filter" type="search" placeholder="Filter URL / protocol..." oninput="renderAll()"/>
      <button onclick="sendAction({action:'clear_network'})">Clear Network</button>
    </div>
    <div class="card"><h3>HTTP / SSE / WebSocket Waterfall</h3><table><thead><tr><th>Proto</th><th>Method</th><th>URL</th><th>Status</th><th>Time</th><th>Resp</th><th>Chunks</th></tr></thead><tbody id="net-body"></tbody></table></div>
  </section>
</main>
<script>
let snap = null, selectedNodeId = null, ws = null, reconnectDelay = 400;
const esc = s => String(s ?? '').replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const fmtBytes = b => b >= 1048576 ? (b/1048576).toFixed(2)+' MB' : b >= 1024 ? (b/1024).toFixed(1)+' KB' : b+' B';

document.querySelectorAll('.tab').forEach(t => t.onclick = () => {
  document.querySelectorAll('.tab,.panel').forEach(el => el.classList.remove('active'));
  t.classList.add('active');
  document.getElementById('p-' + t.dataset.tab).classList.add('active');
  if (t.dataset.tab === 'performance') drawPerf();
});

async function sendAction(payload) {
  if (ws && ws.readyState === 1) { ws.send(JSON.stringify(payload)); return; }
  await fetch('/api/action', { method: 'POST', headers: {'content-type':'application/json'}, body: JSON.stringify(payload) });
  await fetchSnap();
}

async function fetchSnap() {
  try {
    const r = await fetch('/api/snapshot');
    if (r.ok) { snap = await r.json(); renderAll(); }
  } catch (_) {}
}

function connectWs() {
  const pill = document.getElementById('ws-pill');
  const proto = location.protocol === 'https:' ? 'wss://' : 'ws://';
  ws = new WebSocket(proto + location.host + '/ws');
  ws.onopen = () => { reconnectDelay = 400; pill.textContent = 'live'; pill.className = 'pill ok'; };
  ws.onmessage = ev => { try { snap = JSON.parse(ev.data); renderAll(); } catch (_) {} };
  ws.onclose = () => {
    pill.textContent = 'reconnecting...'; pill.className = 'pill warn';
    setTimeout(connectWs, reconnectDelay);
    reconnectDelay = Math.min(reconnectDelay * 1.5, 3000);
  };
  ws.onerror = () => ws.close();
}

function renderAll() {
  if (!snap) return;
  const rp = document.getElementById('reload-pill');
  rp.textContent = snap.reload_state + (snap.reload_message ? ': ' + snap.reload_message : '');
  rp.className = 'pill ' + (snap.reload_state === 'rebuilding' ? 'warn' : 'ok');
  document.getElementById('rev-pill').textContent = 'rev ' + snap.server_revision;
  const qp = document.getElementById('qr-pill');
  if (snap.preview_uri) { qp.style.display = ''; qp.textContent = 'QR: ' + snap.preview_uri; } else { qp.style.display = 'none'; }

  const nodes = (snap.elements.ui_tree && snap.elements.ui_tree.nodes) ? snap.elements.ui_tree.nodes : [];
  document.getElementById('b-elements').textContent = nodes.length;
  document.getElementById('b-performance').textContent = snap.performance.frame_history_ms.length;
  document.getElementById('b-console').textContent = snap.console.logs.length + snap.console.actions.length;
  document.getElementById('b-reactivity').textContent = snap.reactivity.nodes.length;
  document.getElementById('b-cache').textContent = snap.cache.length;
  document.getElementById('b-storage').textContent = snap.storage.length;
  document.getElementById('b-network').textContent = snap.network.length;

  renderElements(nodes);
  drawPerf();
  renderConsole();
  renderReactivity();
  renderCache();
  renderStorage();
  renderNetwork();
}

function renderElements(nodes) {
  const tv = document.getElementById('tree-view');
  if (!nodes.length) { tv.innerHTML = '<div class="muted">No live UI snapshot captured yet.</div>'; }
  else {
    tv.innerHTML = nodes.map(n => {
      const sel = (n.widget_id === selectedNodeId || n.widget_id === snap.elements.highlighted_widget_id) ? ' sel' : '';
      const pad = (n.depth || 0) * 14;
      const role = n.semantic_role ? `<span class="tag">${esc(n.semantic_role)}</span>` : '';
      const key = n.semantic_key ? `<span class="muted">#${esc(n.semantic_key)}</span>` : '';
      return `<div class="tree-row${sel}" style="padding-left:${pad+6}px" onclick="selectNode(${n.widget_id})"><span>&lt;${esc(n.kind)}&gt;</span>${role}${key}<span class="muted">[${Math.round(n.x)},${Math.round(n.y)} ${Math.round(n.width)}x${Math.round(n.height)}]</span></div>`;
    }).join('');
  }
  const nd = document.getElementById('node-detail');
  const chosen = nodes.find(n => n.widget_id === selectedNodeId);
  nd.innerHTML = chosen ? `widget_id: ${chosen.widget_id}<br>kind: ${esc(chosen.kind)}<br>bounds: x=${chosen.x.toFixed(1)} y=${chosen.y.toFixed(1)} w=${chosen.width.toFixed(1)} h=${chosen.height.toFixed(1)}<br>semantic_key: ${esc(chosen.semantic_key||'-')}<br>semantic_role: ${esc(chosen.semantic_role||'-')}<br>label: ${esc(chosen.label||'-')}` : 'Click a node to inspect &amp; highlight';
  const findings = [...(snap.elements.doctor_findings||[]).map(f=>`[${f.severity}] ${f.message}`), ...(snap.elements.wcag_violations||[]).map(v=>`[WCAG ${v.rule}] ${v.message}`)];
  document.getElementById('audit-view').innerHTML = findings.length ? findings.map(f=>`<div class="sev-warn mono">${esc(f)}</div>`).join('') : '<span class="muted">Zero doctor or WCAG issues</span>';
}

function selectNode(id) { selectedNodeId = id; sendAction({action:'highlight', widget_id: id}); }

function drawPerf() {
  const c = document.getElementById('perf-canvas');
  if (!c || !snap) return;
  const ctx = c.getContext('2d'), w = c.width, h = c.height;
  ctx.clearRect(0, 0, w, h);
  const hist = snap.performance.frame_history_ms || [];
  const maxMs = Math.max(25, ...hist);
  const line = (ms, col) => { const y = h - (ms / maxMs) * (h - 20) - 10; ctx.strokeStyle = col; ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(w, y); ctx.stroke(); };
  line(8.33, '#23863688'); line(16.67, '#d2992288');
  const bw = Math.max(4, Math.min(18, (w - 20) / Math.max(hist.length, 1)));
  hist.slice(-Math.floor((w - 20) / bw)).forEach((ms, i) => {
    const bh = (ms / maxMs) * (h - 20);
    ctx.fillStyle = ms > 16.67 ? '#f85149' : ms > 8.33 ? '#d29922' : '#3fb950';
    ctx.fillRect(10 + i * bw, h - 10 - bh, Math.max(2, bw - 2), bh);
  });
  const p = snap.performance;
  const lf = p.latest_frame;
  document.getElementById('perf-summary').innerHTML = p.frame_count
    ? `frames=${p.frame_count} | p50=${(p.p50_ms||0).toFixed(2)}ms | p95=${(p.p95_ms||0).toFixed(2)}ms | p99=${(p.p99_ms||0).toFixed(2)}ms | hitches=${p.hitch_count||0}` + (lf ? `<br>latest #${lf.frame_id}: reactivity=${lf.reactivity_us}us layout=${lf.layout_us}us scene=${lf.scene_us}us render=${lf.render_us}us total=${lf.total_us}us` : '')
    : `events=${p.total_events} (waiting for FrameTiming spans)`;
}

function renderConsole() {
  const q = (document.getElementById('console-filter').value || '').toLowerCase();
  const sev = document.getElementById('sev-filter').value;
  document.getElementById('logs-body').innerHTML = (snap.console.logs||[]).filter(l => (sev==='all'||l.severity===sev) && (!q || (l.message+l.target+l.layer).toLowerCase().includes(q))).slice(-150).reverse()
    .map(l => `<tr><td>${l.seq}</td><td class="sev-${esc(l.severity)}">${esc(l.severity)}</td><td>${esc(l.layer)}</td><td>${esc(l.target)}</td><td>${esc(l.message)}</td></tr>`).join('');
  document.getElementById('actions-body').innerHTML = (snap.console.actions||[]).filter(a => !q || (a.kind+a.target+a.detail).toLowerCase().includes(q)).slice(-150).reverse()
    .map(a => `<tr><td>${a.seq}</td><td><span class="tag">${esc(a.kind)}</span></td><td>${esc(a.target)}</td><td>${esc(a.detail)}</td><td>${a.duration_us??'-'}</td></tr>`).join('');
}

function renderReactivity() {
  const r = snap.reactivity;
  document.getElementById('react-stats').textContent = `writes: ${r.total_writes} | recomputes: ${r.total_recomputes} | edges: ${r.edges.length}`;
  document.getElementById('react-nodes').innerHTML = (r.nodes||[]).map(n => `<tr><td>${esc(n.id)}</td><td><span class="tag">${esc(n.kind)}</span></td><td>${n.write_count}</td><td>${n.recompute_count}</td><td>${n.subscriber_count}</td></tr>`).join('') || '<tr><td colspan="5" class="muted">No reactive probes recorded yet</td></tr>';
  document.getElementById('react-edges').innerHTML = (r.edges||[]).map(e => `<tr><td>${esc(e.source_id)}</td><td>&rarr; ${esc(e.target_id)}</td></tr>`).join('') || '<tr><td colspan="2" class="muted">No dependency edges</td></tr>';
}

function renderCache() {
  const g = document.getElementById('cache-grid');
  g.innerHTML = (snap.cache||[]).length ? snap.cache.map(c => {
    const pct = c.capacity_bytes > 0 ? Math.min(100, (c.used_bytes / c.capacity_bytes) * 100) : 0;
    return `<div class="card"><h3>${esc(c.name)} <span class="tag">${esc(c.category)}</span></h3><div class="mono">Hit Rate: <b>${(c.hit_rate*100).toFixed(1)}%</b> (${c.hits}/${c.hits+c.misses})</div><div class="bar-wrap"><div class="bar" style="width:${pct.toFixed(1)}%"></div></div><div class="mono muted">${fmtBytes(c.used_bytes)} / ${fmtBytes(c.capacity_bytes)} | entries=${c.entries} | evictions=${c.evictions}</div></div>`;
  }).join('') : '<div class="card muted">No engine cache metrics registered yet.</div>';
}

function renderStorage() {
  const q = (document.getElementById('storage-filter').value || '').toLowerCase();
  document.getElementById('storage-body').innerHTML = (snap.storage||[]).filter(s => !q || (s.provider+s.scope+s.key+s.value_preview).toLowerCase().includes(q))
    .map(s => `<tr><td>${esc(s.provider)}</td><td><span class="tag">${esc(s.scope)}</span></td><td>${esc(s.key)}</td><td>${s.redacted ? '<span class="sev-warn">[redacted]</span> ' : ''}${esc(s.value_preview)}</td><td>${s.size_bytes}</td></tr>`).join('') || '<tr><td colspan="5" class="muted">No storage providers registered yet</td></tr>';
}

function renderNetwork() {
  const q = (document.getElementById('net-filter').value || '').toLowerCase();
  document.getElementById('net-body').innerHTML = (snap.network||[]).filter(n => !q || (n.url+n.protocol+n.method).toLowerCase().includes(q)).slice(-200).reverse()
    .map(n => `<tr><td><span class="tag">${esc(n.protocol)}</span></td><td>${esc(n.method)}</td><td>${esc(n.url)}</td><td>${n.error ? '<span class="sev-error">ERR</span>' : (n.status??'-')}</td><td>${n.duration_ms.toFixed(1)}ms</td><td>${fmtBytes(n.response_bytes)}</td><td>${n.streaming_chunks}</td></tr>`).join('') || '<tr><td colspan="7" class="muted">No network traces recorded yet</td></tr>';
}

fetchSnap();
connectWs();
</script>
</body>
</html>
"#;

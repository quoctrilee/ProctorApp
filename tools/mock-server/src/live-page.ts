/** SSE live event viewer page */
export const LIVE_PAGE_HTML = `<!DOCTYPE html>
<html lang="vi">
<head>
<meta charset="UTF-8">
<title>Mock Server Live Events</title>
<style>
body { font-family: monospace; padding: 16px; background: #0f172a; color: #e2e8f0; margin: 0; }
h1 { color: #38bdf8; font-size: 1.2em; }
#events { list-style: none; padding: 0; margin: 0; }
#events li { padding: 4px 8px; border-bottom: 1px solid #1e293b; font-size: 12px; }
.info { color: #94a3b8; }
.warning { color: #fbbf24; }
.critical { color: #f87171; }
.hash_mismatch { text-decoration: underline wavy red; }
.controls { margin-bottom: 16px; }
button { background: #1e3a5f; color: white; border: 1px solid #334155; padding: 6px 12px; border-radius: 4px; cursor: pointer; margin: 2px; }
button:hover { background: #1a56db; }
select { background: #1e293b; color: #e2e8f0; border: 1px solid #334155; padding: 6px; border-radius: 4px; }
#status { font-size: 11px; color: #64748b; margin-top: 8px; }
</style>
</head>
<body>
<h1>🔴 ProctorApp Mock Server – Live Events</h1>
<div class="controls">
  <select id="sessionSelect"><option value="">All sessions</option></select>
  <button onclick="clearEvents()">Clear</button>
  <button onclick="injectFault('ws_down', true)">WS Down</button>
  <button onclick="clearFaults()">Clear Faults</button>
</div>
<div id="status">Connecting...</div>
<ul id="events"></ul>
<script>
const es = new EventSource('/mock/live/stream');
const list = document.getElementById('events');
const status = document.getElementById('status');
let count = 0;

es.onopen = () => { status.textContent = 'Connected'; };
es.onerror = () => { status.textContent = 'Disconnected – retrying...'; };

es.addEventListener('event', (e) => {
  const data = JSON.parse(e.data);
  const li = document.createElement('li');
  li.className = data.severity + (data.hash_mismatch ? ' hash_mismatch' : '');
  const ts = new Date(data.ts).toISOString().slice(11, 23);
  const payload = JSON.stringify(data.payload).slice(0, 100);
  li.textContent = \`[\${ts}] [\${data.severity.toUpperCase().padEnd(8)}] #\${data.seq} \${data.type} \${payload}\${data.hash_mismatch ? ' ⚠ HASH_MISMATCH' : ''}\`;
  list.prepend(li);
  if (++count > 500) list.lastChild?.remove();
});

es.addEventListener('session', (e) => {
  const sessions = JSON.parse(e.data);
  const sel = document.getElementById('sessionSelect');
  sel.innerHTML = '<option value="">All sessions</option>';
  sessions.forEach(s => {
    const opt = document.createElement('option');
    opt.value = s.session_id;
    opt.textContent = \`\${s.code} – \${s.student_name} (\${s.state})\`;
    sel.appendChild(opt);
  });
});

function clearEvents() { list.innerHTML = ''; count = 0; }

async function injectFault(key, value) {
  await fetch('/mock/faults', {
    method: 'POST',
    headers: {'Content-Type':'application/json'},
    body: JSON.stringify({[key]: value})
  });
}

async function clearFaults() {
  await fetch('/mock/faults', { method: 'DELETE' });
}
</script>
</body>
</html>`;

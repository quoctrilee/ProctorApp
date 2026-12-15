(() => {
  if (window.__pcInstalled) return;
  Object.defineProperty(window, "__pcInstalled", { value: true });
  const TOKEN = "__TOKEN__";
  const CFG = __CFG__; // { blockClipboard, blockContextMenu, blockPrint, blockFileDrop, blockedKeys:[...], anomaly:{enabled,windowKeys,maxAvgIntervalMs} }
  const send = (type, payload) => {
    try {
      window.chrome.webview.postMessage(JSON.stringify({ t: TOKEN, type, ts: Date.now(), payload: payload || {} }));
    } catch (_) {}
  };
  const stop = (e) => { e.preventDefault(); e.stopImmediatePropagation(); };

  send("PAGE_READY", { href: location.href });

  document.addEventListener("visibilitychange", () => send("PAGE_VISIBILITY_CHANGED", { visible: !document.hidden }), true);

  if (CFG.blockClipboard) ["copy", "cut", "paste"].forEach((a) =>
    document.addEventListener(a, (e) => { stop(e); send("CLIPBOARD_BLOCKED", { action: a }); }, true));

  if (CFG.blockContextMenu) document.addEventListener("contextmenu", (e) => { stop(e); send("CONTEXT_MENU_BLOCKED"); }, true);
  if (CFG.blockPrint) window.addEventListener("beforeprint", () => send("PRINT_ATTEMPT"), true);

  if (CFG.blockFileDrop) {
    window.addEventListener("dragstart", (e) => {
      stop(e);
      send("DRAG_START_BLOCKED");
    }, true);
    for (const name of ["dragenter", "dragover", "drop"]) {
      window.addEventListener(name, (e) => {
        stop(e);
        if (name !== "drop") return;
        if (Array.from(e.dataTransfer?.types || []).includes("Files")) {
          send("FILE_DROP_BLOCKED", { count: e.dataTransfer.files.length });
        } else {
          send("DROP_BLOCKED");
        }
      }, true);
    }
  }

  const comboOf = (e) => [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win", e.key].filter(Boolean).join("+");
  const blocked = new Map((CFG.blockedKeys || []).map((key) => [key.toLowerCase(), key]));
  let times = [];
  document.addEventListener("keydown", (e) => {
    const combo = blocked.get(comboOf(e).toLowerCase());
    if (combo) {
      stop(e);
      if (!e.repeat) send("KEY_BLOCKED", { combo });
      return;
    }
    if (e.repeat) return;
    if (CFG.anomaly && CFG.anomaly.enabled) {
      const n = performance.now(); times.push(n);
      if (times.length > CFG.anomaly.windowKeys) times.shift();
      if (times.length === CFG.anomaly.windowKeys) {
        const avg = (times[times.length - 1] - times[0]) / (times.length - 1);
        if (avg < CFG.anomaly.maxAvgIntervalMs) {
          send("INPUT_ANOMALY", { kind: "burst", keys: times.length, avg_interval_ms: Math.round(avg) });
          times = [];
        }
      }
    }
  }, true);

  let left = 0;
  document.documentElement.addEventListener("mouseleave", () => { left = performance.now(); }, true);
  document.documentElement.addEventListener("mouseenter", () => {
    if (left) {
      send("MOUSE_LEFT_WINDOW", { away_ms: Math.round(performance.now() - left) });
      left = 0;
    }
  }, true);

  const wrap = (m) => {
    const o = history[m];
    history[m] = function () {
      const r = o.apply(this, arguments);
      send("PAGE_NAVIGATED", { href: location.href });
      return r;
    };
  };
  wrap("pushState"); wrap("replaceState");
  window.addEventListener("hashchange", () => send("PAGE_NAVIGATED", { href: location.href }), true);
})();

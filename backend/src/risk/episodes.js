import { catalog } from './rules.js'

const monitorFlags = new Map([
  ['webcam', 'webcam_enabled'], ['audio', 'enable_microphone'], ['process', 'block_processes'],
  ['display', 'monitor_guard'], ['clipboard', 'clear_clipboard'],
])

const pointRules = new Map(Object.entries({
  REMOTE_SESSION_DETECTED: 'remote_session', SYSTEM_TIME_CHANGED: 'time_changed',
  'monitor.added': 'monitor_added', 'clipboard.change': 'clipboard_change',
  DRAG_START_BLOCKED: 'drag_drop_blocked', DROP_BLOCKED: 'drag_drop_blocked',
  MOUSE_LEFT_WINDOW: 'mouse_left', PRINT_ATTEMPT: 'print_attempt',
  CLIPBOARD_BLOCKED: 'clipboard_blocked', NAVIGATION_BLOCKED: 'navigation_blocked',
  WINDOW_OPEN_BLOCKED: 'window_open_blocked', DOWNLOAD_BLOCKED: 'download_blocked',
  FILE_DROP_BLOCKED: 'file_drop_blocked', INPUT_ANOMALY: 'input_anomaly',
  PERMISSION_DENIED: 'permission_denied', CONTEXT_MENU_BLOCKED: 'context_menu_blocked',
}))
const field = value => typeof value === 'string' ? value : ''
const ms = n => Number.isSafeInteger(n) && n >= 0 ? n : 0

// Input is the immutable session log in seq order. Only subtract clocks in the same epoch.
export function episodes(events, session, flags, end) {
  const items = []
  const gaps = [...(session.risk_gaps ?? [])]
  const warnings = new Set()
  const ids = new Set()
  const seen = new Map()
  const open = new Map()
  const clips = new Map()
  const failed = new Set()
  let epoch, anchor, origin, at, previous
  const focusSources = new Set()
  const usbAttached = new Set()
  function add(id, key = '', duration = 0, merge = true) {
    const k = id + '/' + key
    const last = seen.get(k)
    if (merge && last && at - last.last <= 2000) {
      last.last = at
      last.duration = Math.max(last.duration, duration)
      return last
    }
    const item = { id, key, at, last: at, duration }
    items.push(item)
    seen.set(k, item)
    return item
  }
  function start(id, key = '') {
    const k = id + '/' + key
    if (!open.has(k)) open.set(k, add(id, key, 0, false))
    return open.get(k)
  }
  function close(id, key = '', until = at) {
    const k = id + '/' + key
    const item = open.get(k)
    if (!item) return
    open.delete(k)
    item.duration = Math.max(item.duration, until - item.at)
    if (['power_suspend','session_locked','monitor_failed','webcam_signal_lost'].includes(id)) {
      gaps.push({ from: item.at, to: until, reason: key || id })
    }
  }
  function flush(until, confirmed) {
    for (const item of open.values()) {
      if (!confirmed && ['focus_lost','blocked_process'].includes(item.id)) {
        warnings.add('Thiếu mốc kết thúc giám sát')
      } else {
        close(item.id, item.key, until)
      }
    }
    open.clear()
    seen.clear()
    focusSources.clear()
    usbAttached.clear()
  }

  for (const event of events) {
    if (event.hash_valid === false) {
      warnings.add('Đã loại sự kiện sai hash')
      continue
    }
    if (ids.has(event.id)) continue
    ids.add(event.id)
    const { type, payload: p } = event
    const clock = p._clock
    const signed = typeof clock?.epoch === 'string' && clock.ms === event.mono_ms
    const current = signed ? clock.epoch : 'legacy'
    const time = signed ? ms(clock.ms) : ms(event.ts)
    if (!signed) warnings.add('Ứng dụng cũ thiếu đồng hồ đơn điệu')
    if (epoch !== current || time < previous) {
      if (epoch !== undefined) {
        flush(at, false)
        warnings.add('Đồng hồ phiên đã khởi động lại')
      }
      epoch = current
      origin = time
      anchor = Math.max(at ?? 0, Number(event.received_at ?? session.started_at ?? time))
    }
    if (type === 'EXAM_STARTED' && session.started_at) {
      origin = time
      anchor = Number(session.started_at)
    }
    previous = time
    at = anchor + time - origin
    const processName = field(p.process).toLowerCase()
    const device = field(p.device_id)
    switch (type) {
      case 'PREFLIGHT_RESULT':
        if (Number.isFinite(p.clock_skew_ms) && Math.abs(p.clock_skew_ms) >= 60000) add('preflight_clock_skew')
        break
      case 'app.focus.lost':
      case 'app.focus.gained':
      case 'WEBVIEW_VISIBILITY_CHANGED': {
        const web = type === 'WEBVIEW_VISIBILITY_CHANGED'
        const source = web ? 'web' : 'os'
        if (web && typeof p.visible !== 'boolean') break
        if (web ? p.visible === false : type === 'app.focus.lost') {
          focusSources.add(source)
          start('focus_lost')
        } else {
          focusSources.delete(source)
          if (!focusSources.size) close('focus_lost')
        }
        break
      }
      case 'process.blacklisted':
        if (processName) start('blocked_process', processName)
        break
      case 'process.active': {
        const item = open.get('blocked_process/' + processName)
        if (item && signed) item.duration = at - item.at
        break
      }
      case 'process.exited':
        close('blocked_process', processName, signed ? at : 0)
        break
      case 'USB_DEVICE_ATTACHED':
        if (!usbAttached.has(device)) add('usb', device, 0, false)
        usbAttached.add(device)
        break
      case 'USB_DEVICE_DETACHED':
        usbAttached.delete(device)
        break
      case 'power.suspend': start('power_suspend'); break
      case 'power.resume': close('power_suspend'); break
      case 'session.locked': start('session_locked'); break
      case 'session.unlocked': close('session_locked'); break
      case 'MONITOR_FAILED': {
        const monitor = field(p.monitor) || 'unknown'
        if (flags[monitorFlags.get(monitor)] === false) break
        if (!failed.has(monitor)) start('monitor_failed', monitor)
        failed.add(monitor)
        break
      }
      case 'WEBCAM_SIGNAL_LOST':
        if (flags.webcam_enabled) start('webcam_signal_lost')
        break
      case 'WEBCAM_SIGNAL_RESTORED': close('webcam_signal_lost'); break
      case 'WEBCAM_DETECTED':
        if (typeof p.rule !== 'string' || catalog[p.rule]?.group !== 'webcam' || p.rule === 'webcam_signal_lost') break
        if (p.rule === 'webcam_no_person' ? ms(p.duration_ms) > 3000 :
          ms(p.duration_ms) >= 3000 && ms(p.frames) >= 3 && ms(p.hits) <= p.frames && p.hits >= 0.7 * p.frames) {
          add(p.rule, '', ms(p.duration_ms))
        }
        break
      case 'AUDIO_SPEECH_DETECTED':
      case 'AUDIO_SPEECH_UPDATED': {
        const key = field(p.clip_id) || event.id
        const duration = ms(p.duration_ms)
        if (!clips.has(key) && type === 'AUDIO_SPEECH_DETECTED' && duration >= 3000) {
          clips.set(key, add('audio_speech', key, duration, false))
        }
        const item = clips.get(key)
        if (item) item.duration = Math.max(duration, item.duration)
        break
      }
      case 'KEY_BLOCKED':
      case 'SHORTCUT_BLOCKED': {
        // The room switch controls only the Windows hook. WebView shortcuts stay restricted.
        if (event.source === 'os' && !flags.lock_keyboard) break
        const combo = field(p.combo)
        const printScreen = /(?:^|\+)print\s*screen$/i.test(combo)
        if (printScreen && !flags.exclude_from_capture) break
        add(printScreen || /(?:^|\+)f12$/i.test(combo) ? 'screenshot_keys' : 'shortcut_blocked', combo)
        break
      }
      case 'SESSION_ENDED': flush(at, signed); break
      default: {
        const rule = pointRules.get(type)
        if (rule) add(rule, '', ms(p.away_ms))
      }
    }
  }
  const tracking = open.size > 0
  // Only extend proven outages. Never infer a long process from a lost connection.
  for (const item of open.values()) {
    if (item.id === 'focus_lost' && !session.ended_at && epoch !== 'legacy') {
      item.duration = Math.max(0, Math.min(end, Number(session.last_seen)) - item.at)
    } else if (item.id === 'blocked_process' || item.id === 'focus_lost') {
      if (session.ended_at) warnings.add('Thiếu mốc kết thúc giám sát')
    } else close(item.id, item.key, end)
  }
  return { items, gaps, tracking, warnings: [...warnings] }
}

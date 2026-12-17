const definitions = [
  // id, label, group, base points, cap, hard flag, required policy
  ['remote_session', 'Phiên từ xa', 'system', 70, 70, true],
  ['blocked_process', 'Tiến trình cấm', 'process', 50, 70, true, 'block_processes'],
  ['monitor_added', 'Thêm màn hình', 'display', 40, 80, true, 'monitor_guard'],
  ['time_changed', 'Đổi giờ hệ thống', 'system', 25, 50, false, 'integrity_check'],
  ['monitor_failed', 'Lỗi giám sát', 'system', 20, 40],
  ['usb', 'Cắm USB', 'device', 40, 70, true, 'usb_guard'],
  ['audio_speech', 'Tiếng nói', 'audio', 30, 60, true, 'enable_microphone'],
  ['webcam_phone', 'Điện thoại', 'webcam', 40, 80],
  ['webcam_multi_person', 'Nhiều người', 'webcam', 30, 60],
  ['webcam_laptop', 'Laptop', 'webcam', 30, 60],
  ['webcam_book', 'Sách', 'webcam', 20, 40],
  ['webcam_head_turn', 'Quay đầu trái/phải', 'webcam', 5, 15],
  ['webcam_head_up', 'Ngẩng đầu', 'webcam', 5, 15],
  ['webcam_head_down', 'Cúi đầu', 'webcam', 5, 15],
  ['webcam_no_person', 'Không có người', 'webcam', 10, 30],
  ['webcam_signal_lost', 'Mất webcam', 'webcam', 10, 40],
  ['focus_lost', 'Rời cửa sổ thi', 'focus', 2, 30],
  ['power_suspend', 'Máy ngủ', 'system', 10, 30],
  ['session_locked', 'Khóa phiên', 'system', 10, 20],
  ['print_attempt', 'Yêu cầu in', 'blocked', 10, 20],
  ['screenshot_keys', 'Chụp màn hình / F12', 'blocked', 8, 24],
  ['shortcut_blocked', 'Phím tắt khác', 'blocked', 3, 15],
  ['clipboard_blocked', 'Chặn clipboard', 'blocked', 4, 20, false, 'clear_clipboard'],
  ['navigation_blocked', 'Chặn điều hướng', 'blocked', 5, 20],
  ['window_open_blocked', 'Chặn cửa sổ mới', 'blocked', 5, 20],
  ['download_blocked', 'Chặn tải xuống', 'blocked', 5, 15],
  ['file_drop_blocked', 'Chặn thả tệp', 'blocked', 5, 15],
  ['mouse_left', 'Chuột ra ngoài', 'input', 1, 15],
  ['input_anomaly', 'Nhập liệu bất thường', 'input', 3, 15],
  ['permission_denied', 'Từ chối quyền', 'blocked', 2, 6],
  ['clipboard_change', 'Thay đổi clipboard', 'blocked', 1, 5, false, 'clear_clipboard'],
  ['context_menu_blocked', 'Chặn menu chuột phải', 'blocked', 1, 5],
  ['drag_drop_blocked', 'Chặn kéo thả', 'blocked', 1, 5],
  ['preflight_clock_skew', 'Lệch giờ trước thi', 'system', 5, 5, false, 'integrity_check'],
]

export const catalog = Object.fromEntries(definitions.map(([id, label, group, base, cap, hard = false, policy]) =>
  [id, { label, group, base, cap, hard, policy: group === 'webcam' ? 'webcam_enabled' : policy }]))

export function policyFlags(p) {
  const nested = 'enforcement' in p || 'navigation' in p
  const m = p.monitoring
  return {
    webcam_enabled: 'webcam' in p ? p.webcam?.enabled === true : (p.webcam_enabled ?? true),
    enable_microphone: m && Object.hasOwn(m, 'audio') ? m.audio?.enabled === true : p.enable_microphone === true,
    usb_guard: (nested ? m?.devices?.usb : p.usb_guard) ?? true,
    integrity_check: (nested ? m?.time_integrity : p.integrity_check) ?? true,
    block_processes: (nested ? m?.process?.enabled : p.block_processes) ?? true,
    monitor_guard: (nested ? m?.display?.enabled : p.monitor_guard) ?? true,
    clear_clipboard: (nested ? p.enforcement?.block_clipboard_in_exam : p.clear_clipboard) ?? true,
    lock_keyboard: (nested ? p.enforcement?.block_shortcuts : p.lock_keyboard) ?? true,
    exclude_from_capture: (nested ? p.enforcement?.exclude_from_capture : p.exclude_from_capture) ?? true,
  }
}

function check(ok) {
  if (!ok) throw new RangeError('Cấu hình điểm không hợp lệ')
}
const object = x => x && typeof x === 'object' && !Array.isArray(x)
const positive = x => Number.isFinite(x) && x > 0 && x <= 100000

export function normalizeConfig(input = {}) {
  check(object(input))
  const config = {
    thresholds: { review: 30, mandatory: 70 },
    min_non_ai_score_for_red: 30, repeat_hard_flag_count: 2, long_hard_flag_seconds: 60,
    random_sample_rate: 0.03, stop_evidence_at_red: true, rules: {},
  }
  for (const key of Object.keys(input)) {
    // Rooms frozen under 1.3 still carry these keys. Omit them from new score runs.
    if (key === 'webcam_group_cap' || key === 'ai_group_cap') continue
    check(Object.hasOwn(config, key))
    config[key] = input[key]
  }
  const t = config.thresholds
  check(object(t) && positive(t.review) && positive(t.mandatory) && t.review < t.mandatory)
  config.thresholds = { review: t.review, mandatory: t.mandatory }
  for (const key of ['min_non_ai_score_for_red','long_hard_flag_seconds','repeat_hard_flag_count']) {
    check(positive(config[key]))
  }
  check(Number.isInteger(config.repeat_hard_flag_count) && config.repeat_hard_flag_count >= 2)
  check(Number.isFinite(config.random_sample_rate) && config.random_sample_rate >= 0 && config.random_sample_rate <= 1)
  check(typeof config.stop_evidence_at_red === 'boolean')
  check(object(config.rules) && Object.keys(config.rules).every(id => Object.hasOwn(catalog, id)))
  const rules = {}
  for (const id of Object.keys(catalog)) {
    const rule = config.rules[id] === undefined ? {} : config.rules[id]
    check(object(rule))
    const { enabled = true, weight = 1 } = rule
    check(typeof enabled === 'boolean' && Number.isFinite(weight) && weight >= 0 && weight <= 5 && Number.isInteger(weight * 2))
    rules[id] = { enabled, weight }
  }
  return { ...config, rules }
}

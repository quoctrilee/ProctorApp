const defaults = {
  webcam_enabled: true, enable_microphone: true, block_processes: true,
  monitor_guard: true, usb_guard: true, integrity_check: true, vm_detect: true,
  lock_keyboard: true, clear_clipboard: true, exclude_from_capture: true,
}

export function monitoringPolicy(input = {}) {
  if (!input || typeof input !== 'object' || Array.isArray(input) ||
      Object.entries(input).some(([key,value]) => !Object.hasOwn(defaults,key) || typeof value !== 'boolean')) {
    throw new TypeError('Invalid monitoring policy')
  }
  return { ...defaults, ...input }
}

export function publicRoom(room) {
  const data = room.toJSON()
  delete data.risk_config
  delete data.risk_locked
  data.monitoring_policy = monitoringPolicy(data.monitoring_policy ?? {})
  return data
}

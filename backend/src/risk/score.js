import { createHash } from 'node:crypto'
import { episodes } from './episodes.js'
import { catalog, policyFlags } from './rules.js'

export const algorithm = '1.4.0'
export const heartbeatMs = 5000
export const offlineMs = 3 * heartbeatMs

function points(id, rows) {
  if (id === 'blocked_process') {
    const names = new Set(rows.map(row => row.key))
    return 50 + 20 * (names.size - 1) + (rows.some(row => row.duration > 300000) ? 20 : 0)
  }
  return rows.reduce((sum, { duration: d }) => {
    switch (id) {
      case 'focus_lost': return sum + (d < 5000 ? 2 : d <= 30000 ? 5 : 10)
      case 'mouse_left': return sum + (d < 3000 ? 1 : d <= 15000 ? 3 : 6)
      case 'power_suspend': return sum + (d > 60000 ? 15 : 10)
      case 'audio_speech': return sum + (d > 5000 ? 40 : 30)
      case 'webcam_signal_lost': return sum + (d > 30000 ? 15 : 10)
      default: return sum + catalog[id].base
    }
  }, 0)
}

export function quality(session, end, gaps, warnings) {
  const start = Number(session.started_at)
  const last = Number(session.last_seen)
  if (last && end - last >= offlineMs) gaps.push({ from: last, to: end, reason: 'heartbeat' })
  if (session.finish_reason === 'connection_timeout') warnings.push('Phiên kết thúc do mất kết nối')
  if (!start || end <= start) return { coverage: null, label: 'unknown', warnings, gaps: [] }
  const clipped = gaps.map(g => ({ ...g, from: Math.max(start, g.from), to: Math.min(end, g.to) }))
    .filter(g => g.to > g.from).sort((a, b) => a.from - b.from)
  let cursor = start
  let lost = 0
  for (const gap of clipped) {
    lost += Math.max(0, gap.to - Math.max(cursor, gap.from))
    cursor = Math.max(cursor, gap.to)
  }
  const coverage = 100 * (end - start - lost) / (end - start)
  return { coverage, label: coverage >= 95 ? 'good' : coverage >= 80 ? 'fair' : 'poor', gaps: clipped, warnings }
}

export function score(events, session, config, now = Date.now()) {
  const end = Number(session.ended_at ?? now)
  const flags = policyFlags(session.policy)
  const { items, gaps, tracking, warnings } = episodes(events, session, flags, end)
  const data_quality = quality(session, end, gaps, warnings)
  const groups = new Set()
  const hard_flags = []
  const escalations = []
  const contributions = []
  const disabled = []
  let ai = 0, non_ai = 0

  for (const [id, rule] of Object.entries(catalog)) {
    const { weight, enabled } = config.rules[id]
    if (rule.policy && !flags[rule.policy]) {
      disabled.push(id)
      continue
    }
    if (!enabled || !weight) continue
    const rows = items.filter(row => row.id === id)
    if (!rows.length) continue
    const base = points(id, rows)
    const value = Math.min(base, rule.cap) * weight
    contributions.push({ id, label: rule.label, count: rows.length, base, weight, cap: rule.cap * weight, points: value })
    groups.add(rule.group)
    if (rule.group === 'webcam' || rule.group === 'audio') ai += value
    else non_ai += value
    if (!rule.hard) continue
    hard_flags.push(id)
    if (rule.group === 'audio') continue
    if (rows.length >= config.repeat_hard_flag_count) escalations.push(rule.label + ' lặp lại')
    if (id === 'blocked_process' && rows.some(r => r.duration >= config.long_hard_flag_seconds * 1000)) {
      escalations.push(rule.label + ' kéo dài')
    }
  }

  const total_score = non_ai + ai
  const { review, mandatory } = config.thresholds
  const initial = total_score >= mandatory ? 2 : total_score >= review ? 1 : 0
  let level = initial
  const reasons = []
  if (hard_flags.length || groups.size >= 4) {
    level = Math.max(level, 1)
    if (hard_flags.length) reasons.push('Cờ bắt buộc xem xét · ' + hard_flags.map(id => catalog[id].label).join(', '))
    if (groups.size >= 4) reasons.push('Có điểm từ ít nhất 4 nhóm')
  }
  if (escalations.length) {
    level = 2
    reasons.push(...escalations)
  }
  // Only counted, enabled signals can qualify. They need not overlap in time.
  const phoneAndSpeech = initial === 2 && contributions.some(c => c.id === 'webcam_phone')
    && contributions.some(c => c.id === 'audio_speech')
  if (phoneAndSpeech) {
    reasons.push('Phát hiện điện thoại và tiếng nói trong cùng phiên. Tổng điểm đạt ngưỡng Đỏ.')
  } else if (level === 2 && non_ai < config.min_non_ai_score_for_red) {
    level = 1
    reasons.push('Hạ xuống Vàng vì điểm ngoài AI dưới ' + config.min_non_ai_score_for_red)
  }
  const technical = ['unknown','poor'].includes(data_quality.label) || warnings.length > 0
  const draw = createHash('sha256').update(session.id).digest().readUInt32BE() / 2 ** 32
  const queue = level === 2 ? 'mandatory' : level === 1 ? 'review' : technical ? 'technical' :
    draw < config.random_sample_rate ? 'sample' : 'none'
  return {
    algorithm, tracking, total_score, initial, level, queue, reasons, data_quality, hard_flags, disabled,
    groups: [...groups], contributions: contributions.sort((a, b) => b.points - a.points),
    non_ai, ai, webcam_discount: 0, ai_discount: 0,
    through_seq: session.last_seq, provisional: session.state !== 'FINISHED',
  }
}

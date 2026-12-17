import { monitoringPolicy } from '../libs/monitoringPolicy.js'
import { algorithm, heartbeatMs as interval, offlineMs, quality } from '../risk/score.js'
import { finalizeMissing, freezeRoom, subscribe, updateScore } from '../risk/service.js'
import ScoreRun from '../models/ScoreRun.js'
import { Router, raw } from 'express'
import { mediaFor, validMedia, storageEnabled, storageObject } from '../libs/evidence.js'
import { createHash, randomBytes, randomUUID } from 'node:crypto'
import { Op, cast, col, fn, where } from 'sequelize'
import { sequelize } from '../config/database.js'
import ExamRoom from '../models/ExamRoom.js'
import TauriSession from '../models/TauriSession.js'
import TauriEvent from '../models/TauriEvent.js'
import { verifyHash } from '../libs/eventHash.js'

export const sessionInactivityMs = 5 * 60 * 1000

export async function expireInactiveSessions(now = new Date()) {
  const stale = {
    state: { [Op.ne]: 'FINISHED' },
    last_seen: { [Op.lt]: new Date(now.getTime() - sessionInactivityMs) },
  }
  const finished = { state: 'FINISHED', ended_at: now, messages: [] }
  await TauriSession.update({ ...finished, finish_reason: 'blocked' }, {
    where: { ...stale, started_at: null, admission: 'blocked' },
  })
  await TauriSession.update({ ...finished, finish_reason: 'cancelled' }, {
    where: { ...stale, started_at: null, admission: { [Op.ne]: 'blocked' },
      [Op.or]: [{ state: { [Op.in]: ['JOINED', 'READY'] } }, { finish_reason: 'cancelled' }] },
  })
  await TauriSession.update({ ...finished, finish_reason: 'connection_timeout' }, {
    where: { ...stale, finish_reason: null, [Op.or]: [
      { started_at: { [Op.ne]: null } },
      { state: { [Op.in]: ['IN_PROGRESS', 'FINISHING'] } },
    ] },
  })
  await finalizeMissing()
}

export const desktopRouter = Router()
export const teacherRouter = Router()
const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i
const hash = /^[0-9a-f]{64}$/
const counts = { info: 0, warning: 0, critical: 0, low: 0, medium: 0, high: 0 }
const digest = (token) => createHash('sha256').update(token).digest('hex')
const hex = () => randomBytes(32).toString('hex')
const object = (value) => value !== null && typeof value === 'object' && !Array.isArray(value)
const string = (value, max) => typeof value === 'string' && value.trim().length > 0 && value.length <= max
const number = (value) => Number.isSafeInteger(value) && value >= 0

function fail(status, code, message, extra = {}) {
  throw Object.assign(new Error(message), { status, code, extra })
}

function route(handler) {
  return async (req, res, next) => {
    try {
      const result = await handler(req, res)
      if (!res.headersSent) res.json(result)
    } catch (error) {
      if (!error.extra) return next(error)
      res.status(error.status).json({ error: { code: error.code, message: error.message }, ...error.extra })
    }
  }
}

function badInput() {
  fail(422, 'VALIDATION', 'Dữ liệu không hợp lệ')
}

function missing() {
  fail(404, 'NOT_FOUND', 'Không tìm thấy phiên thi')
}

async function student(req, transaction, lock = false) {
  const id = req.params.id
  const token = req.get('authorization')?.match(/^Bearer ([0-9a-f]{64})$/)?.[1]
  if (!uuid.test(id) || !token) fail(401, 'UNAUTHORIZED', 'Phiên thi chưa được xác thực')
  const session = await TauriSession.findOne({
    where: { id, token_hash: digest(token) }, transaction, ...(lock && { lock: transaction.LOCK.UPDATE }),
  })
  if (!session) fail(401, 'UNAUTHORIZED', 'Phiên thi chưa được xác thực')
  return session
}

desktopRouter.get('/health', route(async () => ({
  status: 'ok', server_time_ms: Date.now(), monitoring_policy_version: 1, score_algorithm: algorithm,
})))

function roomSessionPolicy(room) {
  return { ...monitoringPolicy(room.monitoring_policy ?? {}), allowed_origins: [new URL(room.exam_url).origin] }
}

// Refresh legacy waiting sessions. An attempt that has started keeps its original policy.
function waitingPolicy(session, room) {
  if (session.started_at || !['JOINED', 'READY'].includes(session.state) || !room.exam_url) return session.policy
  return roomSessionPolicy(room)
}

// The exam webview adds the start URL's origin itself. Keep it private while waiting.
function clientPolicy(session, policy = session.policy) {
  return session.started_at ? policy : { ...policy, allowed_origins: [] }
}

function canStart(session, room) {
  return session.admission !== 'blocked' && !session.end_requested && room.status !== 'ended' &&
    session.state !== 'FINISHING' && (session.start_requested || room.status === 'active')
}

desktopRouter.post('/sessions/join', route(async (req) => {
  const { code, student_id, student_name, device } = req.body ?? {}
  if (!string(code, 32) || !string(student_id, 64) || !string(student_name, 64) ||
      !string(device?.machine_id, 128)) badInput()
  return sequelize.transaction(async (transaction) => {
    const room = await ExamRoom.findOne({
      where: { code: code.trim().toUpperCase() }, transaction, lock: transaction.LOCK.UPDATE,
    })
    if (!room?.exam_url) fail(404, 'INVALID_CODE', 'Mã phòng thi Tauri không hợp lệ')
    if (room.status === 'ended') fail(410, 'SESSION_ENDED', 'Phòng thi đã kết thúc')
    const machineId = device.machine_id.trim()
    const studentId = student_id.trim()
    // The room lock serializes joins, including two first joins from the same machine.
    const matches = await TauriSession.findAll({
      where: { room_id: room.id, [Op.or]: [{ machine_id: machineId }, { student_id: studentId }] },
      order: [['createdAt', 'DESC']], transaction, lock: transaction.LOCK.UPDATE,
    })
    const machine = matches.filter(row => row.machine_id === machineId)
    if (machine.some(row => row.admission === 'blocked')) {
      fail(403, 'BLOCKED', 'Máy này đã bị chặn trong phòng thi. Hãy liên hệ giám thị.')
    }
    // Only a cancellation before the exam releases the reservation.
    const reserved = row => row.started_at || row.finish_reason !== 'cancelled'
    const ended = row => row.end_requested || ['FINISHING', 'FINISHED'].includes(row.state)
    const attempts = machine.filter(reserved)
    if (attempts.some(ended)) {
      fail(410, 'DEVICE_ATTEMPT_ENDED', 'Máy này đã kết thúc lượt thi trong phòng này. Mỗi máy chỉ được thi một lần.')
    }
    if (attempts.some(row => row.student_id !== studentId)) {
      fail(409, 'DEVICE_IN_USE', 'Máy này đã có phiên trong phòng. Hãy dùng đúng MSSV để tiếp tục phiên cũ.')
    }
    let session = matches.find(row => row.student_id === studentId && reserved(row) &&
      (row.admission !== 'blocked' || row.started_at))
    const token = hex()
    if (session) {
      if (ended(session)) fail(410, 'SESSION_ENDED', 'Thí sinh đã kết thúc phiên thi')
      if (session.machine_id !== machineId) fail(409, 'ACTIVE_ON_OTHER_DEVICE', 'Thí sinh đã tham gia trên thiết bị khác')
      const now = new Date()
      const missed = session.started_at && now - session.last_seen >= offlineMs
      await session.update({
        token_hash: digest(token), last_seen: now, policy: waitingPolicy(session, room),
        ...(missed && { risk_gaps: [...(session.risk_gaps ?? []), { from: Number(session.last_seen), to: Number(now), reason: 'heartbeat' }] }),
      }, { transaction })
      if (missed) await updateScore(session, transaction, room)
    } else {
      const seed = hex()
      session = await TauriSession.create({
        id: randomUUID(), room_id: room.id, student_id: studentId, student_name: student_name.trim(),
        machine_id: machineId, token_hash: digest(token), chain_seed: seed, last_hash: seed,
        last_seen: new Date(), messages: [], event_counts: counts,
        policy: roomSessionPolicy(room),
      }, { transaction })
    }
    return {
      session_id: session.id, token, chain_seed: session.chain_seed,
      upload_evidence: storageEnabled(),
      last_seq: session.last_seq, last_hash: session.last_hash, event_counts: session.event_counts,
      server_time_ms: Date.now(), heartbeat_interval_ms: interval,
      exam: { title: room.subject_name, url: null, starts_at: null, ends_at: null },
      student: { name: session.student_name, student_id: session.student_id }, policy: clientPolicy(session),
    }
  })
}))

desktopRouter.get('/sessions/:id/policy', route(async (req) => {
  const session = await student(req)
  const room = await ExamRoom.findByPk(session.room_id)
  return { policy: clientPolicy(session, waitingPolicy(session, room)) }
}))

desktopRouter.post('/sessions/:id/heartbeat', route(async (req) => {
  const { state, acked_messages = [] } = req.body ?? {}
  if (!['JOINED', 'READY', 'IN_PROGRESS', 'FINISHING'].includes(state) ||
      !Array.isArray(acked_messages) || acked_messages.length > 50 ||
      !acked_messages.every((id) => typeof id === 'string' && uuid.test(id))) badInput()
  return sequelize.transaction(async (transaction) => {
    const session = await student(req, transaction, true)
    if (session.state === 'FINISHED') return { end: true, admission: session.admission, messages: [] }
    const room = await ExamRoom.findByPk(session.room_id, { transaction })
    const end = session.end_requested || room.status === 'ended' || session.admission === 'blocked'
    const start = state === 'READY' && canStart(session, room)
    const messages = session.messages.filter((item) => !acked_messages.includes(item.id))
    if (!end && !session.started_at && state === 'IN_PROGRESS' && !canStart(session, room)) {
      fail(409, 'INVALID_STATE', 'Thí sinh chưa được phép bắt đầu thi')
    }
    const nextState = end || session.state === 'FINISHING' || state === 'FINISHING' ? 'FINISHING' :
      session.state === 'IN_PROGRESS' ? 'IN_PROGRESS' : state
    const now = new Date()
    const gap = session.started_at && session.last_seen && now - session.last_seen >= offlineMs
    await session.update({
      ...(gap && { risk_gaps: [...(session.risk_gaps ?? []), { from: Number(session.last_seen), to: Number(now), reason: 'heartbeat' }] }),
      last_seen: now, state: nextState, messages, policy: waitingPolicy(session, room),
      // Once the URL has been sent, this is no longer a waiting session.
      ...(start && { start_requested: true }),
      started_at: session.started_at ?? (nextState === 'IN_PROGRESS' ? new Date() : null),
    }, { transaction })
    if (session.started_at && (!session.risk_score || gap || session.risk_score.tracking ||
        session.risk_score.data_quality.coverage !== 100)) {
      await updateScore(session, transaction, room)
    }
    return { start, end, messages, admission: session.admission, ...(start && { exam_url: room.exam_url }),
      policy: clientPolicy(session), capture_evidence: !session.evidence_stopped_at }
  })
}))

function validEvent(event) {
  return object(event) && uuid.test(event.id) && number(event.seq) && event.seq > 0 &&
    string(event.type, 64) && ['app', 'webview', 'os', 'audio'].includes(event.source) &&
    Object.hasOwn(counts, event.severity) && number(event.ts) && number(event.mono_ms) &&
    object(event.payload) && (!Object.hasOwn(event.payload, '_clock') ||
      (event.payload._clock?.ms === event.mono_ms && uuid.test(event.payload._clock?.epoch))) && hash.test(event.hash) && hash.test(event.prev_hash)
}

desktopRouter.post('/sessions/:id/events', route(async (req) => {
  const events = req.body?.events
  if (!Array.isArray(events) || !events.length || events.length > 100 ||
      events.some((event) => !validEvent(event) || event.session_id !== req.params.id)) badInput()
  return sequelize.transaction(async (transaction) => {
    const session = await student(req, transaction, true)
    let lastSeq = session.last_seq
    let lastHash = session.last_hash
    const acked = []
    const inserts = []
    const eventCounts = { ...counts, ...session.event_counts }
    for (const event of [...events].sort((a, b) => a.seq - b.seq)) {
      if (event.seq <= lastSeq) {
        const recorded = inserts.find((item) => item.seq === event.seq) ??
          await TauriEvent.findOne({ where: { session_id: session.id, seq: event.seq }, transaction })
        if (recorded?.id !== event.id || recorded.event.hash !== event.hash) {
          fail(409, 'SEQ_CONFLICT', 'Số thứ tự sự kiện đã được sử dụng', { expected_seq: lastSeq + 1 })
        }
      } else {
        if (session.state === 'FINISHED' && session.finish_reason !== 'connection_timeout') {
          fail(410, 'SESSION_ENDED', 'Phiên thi đã kết thúc')
        }
        if (event.seq !== lastSeq + 1) fail(409, 'SEQ_GAP', 'Thiếu sự kiện', { expected_seq: lastSeq + 1 })
        inserts.push({
          session_id: session.id, seq: event.seq, id: event.id, event,
          hash_valid: event.prev_hash === lastHash && verifyHash(event),
        })
        lastSeq = event.seq
        lastHash = event.hash
        eventCounts[event.severity]++
      }
      acked.push({ id: event.id, seq: event.seq })
    }
    if (inserts.length) {
      // Reserve slots before this batch can trigger the red-level cutoff.
      const candidates = inserts.filter(row => row.hash_valid && mediaFor(row.event))
      if (storageEnabled() && !session.evidence_stopped_at && candidates.length) {
        let used = await TauriEvent.count({ where: { session_id: session.id, evidence_path: { [Op.ne]: null } }, transaction })
        for (const row of candidates) {
          if (session.policy[mediaFor(row.event).policy] && used < 20) {
            row.evidence_path = 'pending'
            used++
          }
        }
      }
      await TauriEvent.bulkCreate(inserts, { transaction })
      const room = await ExamRoom.findByPk(session.room_id, { transaction })
      const started = !session.started_at && canStart(session, room) &&
        inserts.some(row => row.hash_valid && row.event.type === 'EXAM_STARTED')
      const finishing = session.state !== 'FINISHED' && (session.started_at || started) &&
        inserts.some(row => row.hash_valid && row.event.source === 'app' && row.event.type === 'SESSION_ENDED')
      await session.update({
        last_seq: lastSeq, last_hash: lastHash, event_counts: eventCounts,
        ...(started && { started_at: new Date(), state: session.state === 'FINISHED' ? 'FINISHED' : 'IN_PROGRESS' }),
        ...(finishing && { state: 'FINISHING' }),
      }, { transaction })
      await updateScore(session, transaction, room)
    }
    const uploads = storageEnabled() && events.some(mediaFor) ? await TauriEvent.findAll({
      where: { session_id: session.id, seq: events.map(e => e.seq), evidence_path: 'pending' },
      attributes: ['seq'], transaction,
    }) : []
    return { up_to_seq: lastSeq, acked, rejected: [], capture_evidence: !session.evidence_stopped_at,
      upload_seqs: uploads.map(row => row.seq) }
  })
}))

const evidenceRoute = '/sessions/:id/events/:seq/evidence'
async function evidenceEvent(session, seq) {
  if (!number(Number(seq)) || Number(seq) > session.last_seq) badInput()
  const row = await TauriEvent.findOne({ where: { session_id: session.id, seq: Number(seq), hash_valid: true } })
  if (!row?.evidence_path || !mediaFor(row.event)) missing()
  if (!storageEnabled()) fail(503, 'STORAGE_DISABLED', 'Chưa cấu hình Storage')
  return row
}

desktopRouter.put(evidenceRoute, raw({ type: ['image/jpeg','audio/wav'], limit: '1mb', inflate: false }), route(async req => {
  const session = await student(req)
  const row = await evidenceEvent(session, req.params.seq)
  const media = mediaFor(row.event)
  if (!req.is(media.mime) || !validMedia(media, req.body)) badInput()
  if (row.evidence_path !== 'pending') return { saved: true }
  const path = session.room_id + '/' + session.id + '/' + row.id + '.' + media.ext
  try { await storageObject(path, media, req.body) }
  catch { fail(502, 'STORAGE_FAILED', 'Không lưu được bằng chứng') }
  await row.update({ evidence_path: path })
  return { saved: true }
}))

desktopRouter.post('/sessions/:id/finish', route(async (req) => {
  const { last_seq, reason, ended_at_ms } = req.body ?? {}
  if (!number(last_seq) || !number(ended_at_ms) || !string(reason, 64)) badInput()
  return sequelize.transaction(async (transaction) => {
    const session = await student(req, transaction, true)
    if (last_seq !== session.last_seq) {
      fail(409, 'INCOMPLETE', 'Số sự kiện chưa khớp', { expected_seq: session.last_seq + 1 })
    }
    if (session.state !== 'FINISHED') {
      const finish_reason = session.admission === 'blocked' ? 'blocked' : session.finish_reason === 'cancelled' ? 'cancelled' :
        reason === 'cancelled' && session.started_at ? 'student_finish' : reason
      await session.update({ state: 'FINISHED', ended_at: new Date(), finish_reason, messages: [] }, { transaction })
      await updateScore(session, transaction)
    }
    return { status: 'finished', received_up_to_seq: session.last_seq }
  })
}))

teacherRouter.use((req, res, next) => {
  if (req.user.role !== 'admin') return res.status(403).json({ error: { code: 'FORBIDDEN', message: 'Cần quyền giáo viên' } })
  next()
})

const roomScope = (req) => ({
  model: ExamRoom, as: 'room', attributes: ['id', 'code', 'subject_name', 'status'],
  where: { teacher_id: req.user.id },
})

async function ownedSession(req, transaction, lock = Boolean(transaction)) {
  if (!uuid.test(req.params.id)) missing()
  const session = await TauriSession.findOne({
    where: { id: req.params.id }, include: roomScope(req), transaction,
    ...(lock && { lock: transaction.LOCK.UPDATE }),
  })
  if (!session) missing()
  return session
}

// Reflect ongoing disconnection in the live list without writing a row every second.
function teacherScore(score) {
  if (!score) return null
  const { config_version, algorithm, disabled, contributions, ...result } = score
  return {
    ...result,
    contributions: contributions.map(({ id, label, count, points }) => ({ id, label, count, points })),
  }
}

function displayedScore(session) {
  const current = session.risk_score
  const now = Date.now()
  if (!current?.provisional || !session.last_seen || now - session.last_seen < offlineMs) return current
  const gaps = current.data_quality.gaps.filter(gap => gap.reason !== 'heartbeat' || gap.from !== Number(session.last_seen))
  const data_quality = quality(session, now, gaps, [...current.data_quality.warnings])
  const technical = current.level === 0 && data_quality.label === 'poor'
  return { ...current, data_quality, queue: technical ? 'technical' : current.queue }
}

teacherRouter.get('/sessions', route(async (req) => {
  const where = {}
  if (req.query.room_id !== undefined) {
    const id = Number(req.query.room_id)
    if (!number(id) || id < 1 || id > 2_147_483_647) badInput()
    where.room_id = id
    where.finish_reason = { [Op.or]: [null, { [Op.ne]: 'cancelled' }] }
  }
  if (req.query.finished === 'true') {
    where.state = 'FINISHED'
    where.started_at = { [Op.ne]: null }
    where.finish_reason = { [Op.or]: [null, { [Op.ne]: 'cancelled' }] }
  }
  const sessions = await TauriSession.findAll({ where, include: roomScope(req), order: [['createdAt', 'DESC']] })
  return { sessions: sessions.map((session) => ({
    id: session.id, code: session.room.code, exam_title: session.room.subject_name,
    student_name: session.student_name, student_id: session.student_id,
    ...(where.room_id && { device_label: digest(session.room_id + ':' + session.machine_id).slice(0, 8).toUpperCase() }),
    admission: session.admission === 'blocked' ? 'blocked' : 'approved', start_requested: session.start_requested,
    state: session.state !== 'FINISHED' && (session.end_requested || session.room.status === 'ended') ? 'FINISHING' : session.state,
    connection_status: session.state !== 'FINISHED' && Date.now() - Number(session.last_seen) < interval * 3 ? 'ONLINE' : 'OFFLINE',
    risk_score: teacherScore(displayedScore(session)), evidence_stopped_at: session.evidence_stopped_at,
    last_seq: session.last_seq, event_counts: session.event_counts,
    joined_at: session.createdAt, started_at: session.started_at, ended_at: session.ended_at,
  })) }
}))

const eventType = fn('jsonb_extract_path_text', col('event'), 'type')
const eventTime = cast(fn('jsonb_extract_path_text', col('event'), 'ts'), 'BIGINT')

teacherRouter.get('/sessions/:id/event-groups', route(async (req) => {
  const session = await ownedSession(req)
  const throughSeq = Number(session.last_seq)
  const groups = await TauriEvent.findAll({
    attributes: [[eventType, 'type'], [fn('COUNT', col('seq')), 'count'], [fn('MAX', col('seq')), 'last_seq']],
    where: { session_id: session.id, seq: { [Op.lte]: throughSeq } },
    group: [eventType],
    raw: true,
  })
  groups.sort((a, b) => Number(b.last_seq) - Number(a.last_seq))
  return { through_seq: throughSeq, groups: groups.map(({ type, count }) => ({ type, count: Number(count) })) }
}))

teacherRouter.get(evidenceRoute, route(async (req, res) => {
  const row = await evidenceEvent(await ownedSession(req), req.params.seq)
  if (row.evidence_path === 'pending') fail(409, 'PENDING', 'Chưa nhận được tệp')
  const media = mediaFor(row.event)
  let bytes
  try { bytes = await storageObject(row.evidence_path, media) }
  catch { fail(502, 'STORAGE_FAILED', 'Không tải được bằng chứng') }
  if (!validMedia(media, bytes)) fail(502, 'HASH_MISMATCH', 'Tệp không khớp với sự kiện')
  res.set({ 'Cache-Control': 'private, no-store', 'X-Content-Type-Options': 'nosniff' }).type(media.mime).send(bytes)
}))

teacherRouter.get('/sessions/:id/events', route(async (req) => {
  const session = await ownedSession(req)
  const since = Number(req.query.since_seq ?? 0)
  const limit = Number(req.query.limit ?? 100)
  if (!number(since) || !number(limit) || limit < 1 || limit > 100) badInput()
  const { type } = req.query
  const query = {
    where: { session_id: session.id, seq: { [Op.gt]: since } }, order: [['seq', 'ASC']], limit,
  }
  if (req.query.order === 'recent') {
    const before = Number(req.query.before_seq ?? Number(session.last_seq) + 1)
    if (!number(before) || !before) badInput()
    query.where.seq[Op.lt] = before
    query.order = [['seq', 'DESC']]
    if (req.query.alerts === 'true') {
      const severity = fn('jsonb_extract_path_text', col('event'), 'severity')
      query.where[Op.and] = where(severity, { [Op.ne]: 'info' })
    }
    if (type !== undefined) {
      if (!string(type, 128)) badInput()
      query.where[Op.and] = [query.where[Op.and], where(eventType, type)].filter(Boolean)
    }
  } else if (type !== undefined) {
    const through = Math.min(Number(req.query.through_seq ?? session.last_seq), Number(session.last_seq))
    const offset = Number(req.query.offset ?? 0)
    if (!string(type, 128) || !number(through) || !number(offset)) badInput()
    query.where.seq[Op.lte] = through
    query.where[Op.and] = where(eventType, type)
    query.order = [[eventTime, 'DESC'], ['seq', 'DESC']]
    query.offset = offset
  }
  const rows = await TauriEvent.findAll(query)
  return { events: rows.map(row => ({ ...row.event, hash_valid: row.hash_valid, received_at: row.createdAt,
    evidence: row.evidence_path ? mediaFor(row.event)?.ext : undefined })) }
}))


async function ownedRoom(req) {
  const id = Number(req.params.room)
  if (!number(id) || id > 2147483647) badInput()
  const room = await ExamRoom.findOne({
    where: { id, teacher_id: req.user.id },
  })
  if (!room) missing()
  return room
}

teacherRouter.all('/rooms/:room/risk', route(async req => {
  await ownedRoom(req)
  fail(403, 'SYSTEM_MANAGED', 'Hệ thống quản lý cấu hình chấm điểm')
}))

teacherRouter.get('/sessions/:id/runs', route(async req => {
  const session = await ownedSession(req)
  const runs = await ScoreRun.findAll({
    where: { session_id: session.id }, order: [['createdAt', 'DESC']],
    attributes: ['id', 'createdAt', 'created_by', 'result', 'decision'],
  })
  return { runs: runs.map(run => ({ ...run.toJSON(), result: teacherScore(run.result) })) }
}))

teacherRouter.post('/sessions/:id/runs/:run/decision', route(req => sequelize.transaction(async transaction => {
  const session = await ownedSession(req, transaction)
  const { outcome, note = '' } = req.body ?? {}
  if (!uuid.test(req.params.run) || !['clear','follow_up','insufficient'].includes(outcome) ||
      typeof note !== 'string' || note.length > 2000) badInput()
  if (session.risk_score?.run_id !== req.params.run) fail(409, 'STALE', 'Phiên đã có lần chấm mới')
  const run = await ScoreRun.findOne({ where: { session_id: session.id, id: req.params.run }, transaction })
  if (!run) missing()
  if (run.decision) fail(409, 'REVIEWED', 'Đã ghi nhận kết quả rà soát')
  const decision = { outcome, note: note.trim(), by: req.user.id, at: new Date() }
  await run.update({ decision }, { transaction })
  return { decision }
})))

teacherRouter.get('/rooms/:room/stream', async (req, res, next) => {
  try {
    const room = await ownedRoom(req)
    const pending = new Map()
    const unsubscribe = subscribe(room.id, patch => pending.set(patch.id, patch))
    let timer
    res.on('close', () => { unsubscribe(); clearInterval(timer) })
    if (res.destroyed) return unsubscribe()
    const rows = await TauriSession.findAll({
      where: { room_id: room.id }, attributes: ['id','risk_score','last_seq','evidence_stopped_at'],
    })
    if (res.destroyed) return
    res.set({ 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache, no-transform', 'X-Accel-Buffering': 'no' })
    const send = data => {
      const visible = data.map(({ id, last_seq, evidence_stopped_at, risk_score }) => ({
        id, last_seq, evidence_stopped_at, risk_score: teacherScore(risk_score),
      }))
      return res.write('data: ' + JSON.stringify(visible) + '\n\n')
    }
    send(rows)
    let ticks = 0
    timer = setInterval(() => {
      if (++ticks >= 60) return res.end() // reconnect through authentication
      if (res.writableNeedDrain) return
      if (pending.size) {
        send([...pending.values()])
        pending.clear()
      } else if (ticks % 15 === 0) res.write(': heartbeat\n\n')
    }, 1000)
  } catch (error) {
    if (error.extra) return res.status(error.status).json({ error: { code: error.code, message: error.message } })
    next(error)
  }
})

async function changeDeviceBlock(req, transaction) {
  // Join takes the room lock first. Use the same order before updating multiple sessions.
  const target = await ownedSession(req, transaction, false)
  const room = await ExamRoom.findOne({
    where: { id: target.room_id, teacher_id: req.user.id }, transaction, lock: transaction.LOCK.UPDATE,
  })
  if (!room) missing()
  if (room.status === 'ended') fail(409, 'INVALID_STATE', 'Phòng thi đã kết thúc')
  const session = await TauriSession.findByPk(target.id, { transaction, lock: transaction.LOCK.UPDATE })
  if (!session || session.room_id !== room.id) missing()
  const device = { room_id: room.id, machine_id: session.machine_id }
  if (req.params.action === 'unblock') {
    if (session.admission !== 'blocked') fail(409, 'INVALID_STATE', 'Phiên này không bị chặn')
    // Only a waiting reservation is released. A started attempt remains spent.
    const blocked = { ...device, admission: 'blocked' }
    await TauriSession.update({ admission: 'approved', end_requested: true, finish_reason: 'cancelled' }, {
      where: { ...blocked, started_at: null }, transaction,
    })
    await TauriSession.update({ admission: 'approved', end_requested: true }, {
      where: { ...blocked, started_at: { [Op.ne]: null } }, transaction,
    })
    return { status: 'ok' }
  }
  const blockable = ['JOINED', 'READY', 'IN_PROGRESS']
  if (!blockable.includes(session.state) || session.end_requested || session.admission === 'blocked') {
    fail(409, 'INVALID_STATE', 'Chỉ chặn được máy đang chờ hoặc đang thi')
  }
  const [affected] = await TauriSession.update({ admission: 'blocked', end_requested: true }, {
    where: { ...device, state: { [Op.in]: blockable }, end_requested: false, admission: { [Op.ne]: 'blocked' } },
    transaction,
  })
  return { status: 'ok', affected }
}

teacherRouter.post('/sessions/:id/:action', route(async (req) => sequelize.transaction(async (transaction) => {
  const action = req.params.action
  if (action === 'block' || action === 'unblock') return changeDeviceBlock(req, transaction)
  const session = await ownedSession(req, transaction)
  if (session.state === 'FINISHED' || (action !== 'end' &&
      (session.end_requested || session.room.status === 'ended' || session.state === 'FINISHING'))) {
    fail(409, 'INVALID_STATE', 'Phiên thi đang kết thúc hoặc đã kết thúc')
  }
  const update = {}
  switch (action) {
    case 'start-exam':
      if (session.state !== 'READY') fail(409, 'INVALID_STATE', 'Thí sinh chưa ở phòng chờ')
      await freezeRoom(await ExamRoom.findByPk(session.room_id, { transaction, lock: transaction.LOCK.UPDATE }), transaction)
      update.start_requested = true
      break
    case 'end':
      update.end_requested = true
      break
    case 'message': {
      const { text, level = 'message' } = req.body ?? {}
      if (!string(text, 1000) || !['message', 'warn'].includes(level)) badInput()
      if (session.messages.length >= 50) fail(409, 'QUEUE_FULL', 'Còn 50 thông báo chưa được nhận')
      update.messages = [...session.messages, { id: randomUUID(), text: text.trim(), level }]
      break
    }
    case 'policy':
      fail(403, 'ROOM_POLICY', 'Quy tắc giám sát được áp dụng chung cho phòng thi')
    default:
      missing()
  }
  await session.update(update, { transaction })
  return { status: 'ok' }
})))

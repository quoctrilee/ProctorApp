import { randomUUID, createHash } from 'node:crypto'
import { Op, literal } from 'sequelize'
import { sequelize } from '../config/database.js'
import ExamRoom from '../models/ExamRoom.js'
import TauriEvent from '../models/TauriEvent.js'
import TauriSession from '../models/TauriSession.js'
import ScoreRun from '../models/ScoreRun.js'
import { canonicalize } from '../libs/eventHash.js'
import { normalizeConfig } from './rules.js'
import { algorithm, score } from './score.js'

// Bounded per-process cache. Only publish committed prefixes, never a pending batch.
const logs = new Map()
const streams = new Map()
export function subscribe(roomId, send) {
  const clients = streams.get(roomId) ?? new Set()
  streams.set(roomId, clients)
  clients.add(send)
  return () => {
    clients.delete(send)
    if (!clients.size) streams.delete(roomId)
  }
}

async function loadLog(session, transaction) {
  const cached = logs.get(session.id) ?? []
  const through = cached.at(-1)?.seq ?? 0
  if (through === session.last_seq) return cached
  const rows = await TauriEvent.findAll({
    where: { session_id: session.id, seq: { [Op.gt]: through, [Op.lte]: session.last_seq } },
    order: [['seq', 'ASC']], transaction,
  })
  const log = cached.concat(rows.map(row => ({ ...row.event, received_at: row.createdAt, hash_valid: row.hash_valid })))
  if (session.state !== 'FINISHED' && log.length < 5000) {
    transaction.afterCommit(() => {
      if (logs.size >= 500) logs.delete(logs.keys().next().value)
      logs.set(session.id, log)
    })
  }
  return log
}

export async function freezeRoom(room, transaction) {
  if (!room.risk_locked) {
    await room.update({ risk_config: room.risk_config ?? normalizeConfig(), risk_locked: true }, { transaction })
  }
}

export async function calculate(session, config, transaction) {
  return score(await loadLog(session, transaction), session, config)
}

export async function persist(session, config, result, transaction, user = null) {
  const version = (session.risk_score?.version ?? 0) + 1
  const config_version = createHash('sha256').update(canonicalize(config)).digest('hex')
  const current = { ...result, version, config_version }
  if (!result.provisional) {
    current.run_id = randomUUID()
    const inputs = {
      policy: session.policy, last_hash: session.last_hash, through_seq: session.last_seq,
      started_at: session.started_at, ended_at: session.ended_at, gaps: session.risk_gaps,
      last_seen: session.last_seen, finish_reason: session.finish_reason,
    }
    await ScoreRun.create({
      id: current.run_id, session_id: session.id, created_by: user, result: current, config, inputs,
    }, { transaction })
  }
  const stop = result.provisional && result.level === 2 && config.stop_evidence_at_red
  const stopped = session.evidence_stopped_at ?? (stop ? new Date() : null)
  await session.update({ risk_score: current, evidence_stopped_at: stopped }, { transaction })
  transaction.afterCommit(() => {
    if (!result.provisional) logs.delete(session.id)
    const patch = { id: session.id, risk_score: current, last_seq: session.last_seq, evidence_stopped_at: stopped }
    streams.get(session.room_id)?.forEach(send => send(patch))
  })
}

export async function updateScore(session, transaction, room) {
  if (!session.started_at || session.finish_reason === 'cancelled') return
  room ??= await ExamRoom.findByPk(session.room_id, { transaction })
  let config = normalizeConfig(room.risk_config ?? {})
  // Late events after a timeout must not silently undo an administrator's rescore.
  if (session.risk_score?.run_id) {
    const prior = await ScoreRun.findByPk(session.risk_score.run_id, { transaction })
    if (prior) config = normalizeConfig(prior.config)
  }
  const result = await calculate(session, config, transaction)
  const { version, config_version, ...previous } = session.risk_score ?? {}
  if (result.provisional && canonicalize(result) === canonicalize(previous)) return
  await persist(session, config, result, transaction)
}

export async function finalizeMissing() {
  const pending = await TauriSession.findAll({
    attributes: ['id'], limit: 50,
    where: { state: 'FINISHED', finish_reason: 'connection_timeout', started_at: { [Op.ne]: null }, [Op.and]: literal(`risk_score->>'provisional' = 'true'`) },
  })
  for (const { id } of pending) {
    await sequelize.transaction(async transaction => {
      const session = await TauriSession.findByPk(id, { transaction, lock: transaction.LOCK.UPDATE })
      if (session && (!session.risk_score || session.risk_score.provisional)) await updateScore(session, transaction)
    })
  }
}

export function preview(config, records) {
  const before = [0, 0, 0], after = [0, 0, 0]
  const versions = []
  for (const { session, result } of records) {
    if (session.risk_score) before[session.risk_score.level]++
    after[result.level]++
    versions.push([session.id, session.risk_score?.version ?? 0, session.last_seq, result.level, result.total_score])
  }
  const token = createHash('sha256').update(canonicalize({ algorithm, config, versions })).digest('hex')
  const points = records.length === 1 ? {
    before: records[0].session.risk_score?.total_score ?? null,
    after: records[0].result.total_score,
  } : undefined
  return { before, after, token, count: records.length, points }
}

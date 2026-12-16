import { monitoringPolicy, publicRoom } from '../libs/monitoringPolicy.js'
import { normalizeConfig } from '../risk/rules.js'
import { randomBytes } from 'node:crypto'
import { Op, UniqueConstraintError } from 'sequelize'
import { sequelize } from '../config/database.js'
import ExamRoom from '../models/ExamRoom.js'
import TauriSession from '../models/TauriSession.js'

function roomInput(body) {
  const title = typeof body?.subject_name === 'string' ? body.subject_name.trim() : ''
  if (!title || title.length > 100 || typeof body.exam_url !== 'string' || body.exam_url.length > 2048) return
  try {
    const url = new URL(body.exam_url)
    if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password) return
    return { subject_name: title, exam_url: url.href,
      ...(body.monitoring_policy !== undefined && { monitoring_policy: monitoringPolicy(body.monitoring_policy) }) }
  } catch {
    return undefined
  }
}

export async function createExamRoom(req, res) {
  const input = roomInput(req.body)
  if (!input) return res.status(422).json({ message: 'Nhập tên môn học và URL bài thi HTTP hoặc HTTPS hợp lệ' })
  for (let attempt = 0; attempt < 5; attempt++) {
    try {
      const room = await ExamRoom.create({ ...input, teacher_id: req.user.id, code: 'EXAM-' + randomBytes(3).toString('hex').slice(0, 5).toUpperCase() })
      return res.status(201).json({ room: publicRoom(room) })
    } catch (error) {
      if (!(error instanceof UniqueConstraintError)) throw error
    }
  }
  return res.status(503).json({ message: 'Chưa thể cấp mã phòng thi, vui lòng thử lại' })
}

function parseRoomId(rawId) {
  if (typeof rawId !== 'string' || !/^\d+$/.test(rawId)) return null
  const id = Number(rawId)
  return Number.isSafeInteger(id) && id > 0 && id <= 2_147_483_647 ? id : null
}

function changeRoom(change) {
  return async (req, res) => {
    const roomId = parseRoomId(req.params.id)
    if (!roomId) return res.status(404).json({ message: 'Không tìm thấy phòng thi' })
    const result = await sequelize.transaction(async (transaction) => {
      const room = await ExamRoom.findOne({
        where: { id: roomId, teacher_id: req.user.id }, transaction, lock: transaction.LOCK.UPDATE,
      })
      if (!room) return { status: 404, message: 'Không tìm thấy phòng thi' }
      const response = await change(room, transaction, req)
      if (response.room) response.room = publicRoom(response.room)
      return response
    })
    return res.status(result.status ?? 200).json(result)
  }
}

export const updateExamRoom = changeRoom(async (room, transaction, req) => {
  const input = roomInput(req.body)
  if (!input) return { status: 422, message: 'Tên môn học hoặc URL bài thi không hợp lệ' }
  if (room.status !== 'pending' || await TauriSession.count({ where: { room_id: room.id }, transaction })) {
    return { status: 409, message: 'Chỉ sửa được phòng chờ chưa có thí sinh' }
  }
  await room.update(input, { transaction })
  return { room }
})

export const startExamRoom = changeRoom(async (room, transaction) => {
  if (!room.exam_url || room.status !== 'pending') return { status: 409, message: 'Phòng cần URL bài thi và phải đang ở trạng thái chờ' }
  await room.update({ status: 'active', started_at: new Date(), risk_locked: true, risk_config: room.risk_config ?? normalizeConfig() }, { transaction })
  return { room }
})

export const endExamRoom = changeRoom(async (room, transaction) => {
  if (room.status === 'ended') return { room }
  await room.update({ status: 'ended', ended_at: new Date() }, { transaction })
  return { room }
})

export const deleteExamRoom = changeRoom(async (room, transaction) => {
  const live = await TauriSession.count({ where: { room_id: room.id, state: { [Op.ne]: 'FINISHED' } }, transaction })
  if (room.status === 'active' || live) return { status: 409, message: 'Phòng còn phiên thi chưa kết thúc' }
  await room.destroy({ transaction })
  return { message: 'Đã xóa phòng thi' }
})

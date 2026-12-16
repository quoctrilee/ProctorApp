import { publicRoom } from '../libs/monitoringPolicy.js'
import { QueryTypes } from 'sequelize'
import { sequelize } from '../config/database.js'
import ExamRoom from '../models/ExamRoom.js'

// No room codes, names, student identifiers or event payloads leave this endpoint.
export async function getStats(req, res) {
  const [stats] = await sequelize.query(`
    WITH rooms AS (
      SELECT id, status FROM exam_rooms WHERE teacher_id = $1
    ), sessions AS (
      SELECT (s."createdAt" AT TIME ZONE 'Asia/Ho_Chi_Minh')::date AS day,
        s.risk_score->>'level' AS level, s.event_counts AS counts
      FROM tauri_sessions s JOIN rooms r ON r.id = s.room_id
      WHERE s.finish_reason IS DISTINCT FROM 'cancelled'
    ), days AS (
      SELECT (now() AT TIME ZONE 'Asia/Ho_Chi_Minh')::date - n AS day
      FROM generate_series(0, 6) AS n
    ), activity AS (
      SELECT to_char(d.day, 'YYYY-MM-DD') AS day, count(s.day)::int AS total,
        count(*) FILTER (WHERE s.level IN ('1','2'))::int AS flagged
      FROM days d LEFT JOIN sessions s USING (day)
      GROUP BY d.day
    )
    SELECT (SELECT count(*)::int FROM rooms) AS "totalRooms",
      (SELECT count(*)::int FROM rooms WHERE status = 'active') AS "activeRooms",
      (SELECT count(*)::int FROM rooms WHERE status = 'ended') AS "endedRooms",
      count(*)::int AS "totalParticipants",
      coalesce(sum(coalesce((counts->>'warning')::int,0) + coalesce((counts->>'critical')::int,0)
        + coalesce((counts->>'low')::int,0) + coalesce((counts->>'medium')::int,0)
        + coalesce((counts->>'high')::int,0)),0)::int AS "totalWarnings",
      json_build_array(count(*) FILTER (WHERE level='0'), count(*) FILTER (WHERE level='1'),
        count(*) FILTER (WHERE level='2')) AS levels,
      (SELECT json_agg(activity ORDER BY day) FROM activity) AS activity
    FROM sessions
  `, { bind: [req.user.id], type: QueryTypes.SELECT })
  res.json(stats)
}

export async function getExamRooms(req, res) {
  const rooms = await sequelize.query(`
    SELECT r.id, r.code, r.subject_name, r.status, r.exam_url, r."createdAt",
      count(s.id)::int AS participants,
      count(*) FILTER (WHERE s.risk_score->>'level' IN ('1','2'))::int AS flagged
    FROM exam_rooms r LEFT JOIN tauri_sessions s
      ON s.room_id = r.id AND s.finish_reason IS DISTINCT FROM 'cancelled'
    WHERE r.teacher_id = $1
    GROUP BY r.id ORDER BY r."createdAt" DESC
  `, { bind: [req.user.id], type: QueryTypes.SELECT })
  res.json({ rooms })
}

export async function getExamRoom(req, res) {
  if (typeof req.params.id !== 'string' || !/^\d+$/.test(req.params.id)) {
    return res.status(404).json({ message: 'Không tìm thấy phòng thi' })
  }
  const id = Number(req.params.id)
  if (!Number.isSafeInteger(id) || id < 1 || id > 2_147_483_647) {
    return res.status(404).json({ message: 'Không tìm thấy phòng thi' })
  }
  const room = await ExamRoom.findOne({ where: { id, teacher_id: req.user.id } })
  if (!room) return res.status(404).json({ message: 'Không tìm thấy phòng thi' })
  return res.json({ room: publicRoom(room) })
}

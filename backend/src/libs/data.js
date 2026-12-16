import { DataTypes } from 'sequelize'
import { sequelize } from '../config/database.js'
import '../models/User.js'
import '../models/Session.js'
import '../models/ExamRoom.js'
import '../models/TauriSession.js'
import '../models/TauriEvent.js'
import '../models/ScoreRun.js'

export async function connectDB() {
  await sequelize.authenticate()
  await sequelize.sync()
  await sequelize.query(`
ALTER TABLE public.exam_rooms ADD COLUMN IF NOT EXISTS monitoring_policy JSONB;
ALTER TABLE exam_rooms ADD COLUMN IF NOT EXISTS risk_config JSONB;
ALTER TABLE exam_rooms ADD COLUMN IF NOT EXISTS risk_locked BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE tauri_sessions ADD COLUMN IF NOT EXISTS risk_score JSONB;
ALTER TABLE tauri_sessions ADD COLUMN IF NOT EXISTS risk_gaps JSONB;
ALTER TABLE tauri_sessions ADD COLUMN IF NOT EXISTS evidence_stopped_at TIMESTAMPTZ;
ALTER TABLE score_runs ENABLE ROW LEVEL SECURITY;
  `)
  const schema = sequelize.getQueryInterface()
  const columns = await schema.describeTable('exam_rooms')
  if (!columns.exam_url) {
    await schema.addColumn('exam_rooms', 'exam_url', { type: DataTypes.TEXT, allowNull: true })
  }
}

import { DataTypes } from 'sequelize'
import { jsonColumn, sequelize } from '../config/database.js'
import ExamRoom from './ExamRoom.js'

const TauriSession = sequelize.define('TauriSession', {
  id: { type: DataTypes.UUID, primaryKey: true },
  room_id: { type: DataTypes.INTEGER, allowNull: false },
  student_id: { type: DataTypes.STRING(64), allowNull: false },
  student_name: { type: DataTypes.STRING(64), allowNull: false },
  machine_id: { type: DataTypes.STRING(128), allowNull: false },
  token_hash: { type: DataTypes.CHAR(64), allowNull: false },
  chain_seed: { type: DataTypes.CHAR(64), allowNull: false },
  last_hash: { type: DataTypes.CHAR(64), allowNull: false },
  last_seq: { type: DataTypes.INTEGER, allowNull: false, defaultValue: 0, validate: { min: 0 } },
  state: { type: DataTypes.ENUM('JOINED', 'READY', 'IN_PROGRESS', 'FINISHING', 'FINISHED'), defaultValue: 'JOINED', allowNull: false },
  last_seen: DataTypes.DATE,
  started_at: DataTypes.DATE,
  ended_at: DataTypes.DATE,
  finish_reason: DataTypes.STRING(64),
  admission: { type: DataTypes.STRING(16), allowNull: false, defaultValue: 'approved', validate: { isIn: [['approved', 'blocked']] } },
  start_requested: { type: DataTypes.BOOLEAN, defaultValue: false, allowNull: false },
  end_requested: { type: DataTypes.BOOLEAN, defaultValue: false, allowNull: false },
  risk_score: DataTypes.JSONB,
  risk_gaps: DataTypes.JSONB,
  evidence_stopped_at: DataTypes.DATE,
  policy: jsonColumn('policy'),
  messages: jsonColumn('messages'),
  event_counts: jsonColumn('event_counts'),
}, {
  tableName: 'tauri_sessions',
  indexes: [{ fields: ['room_id', 'student_id'] }, { fields: ['room_id', 'machine_id'] }],
})

TauriSession.belongsTo(ExamRoom, { as: 'room', foreignKey: 'room_id', onDelete: 'CASCADE' })
export default TauriSession

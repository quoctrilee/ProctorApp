import { DataTypes } from 'sequelize'
import { jsonColumn, sequelize } from '../config/database.js'
import TauriSession from './TauriSession.js'

const TauriEvent = sequelize.define('TauriEvent', {
  session_id: { type: DataTypes.UUID, primaryKey: true },
  seq: { type: DataTypes.INTEGER, primaryKey: true, validate: { min: 0 } },
  id: { type: DataTypes.UUID, allowNull: false },
  event: jsonColumn('event'),
  hash_valid: { type: DataTypes.BOOLEAN, allowNull: false },
  evidence_path: DataTypes.TEXT,
}, { tableName: 'tauri_events', updatedAt: false })

TauriEvent.belongsTo(TauriSession, { foreignKey: 'session_id', onDelete: 'CASCADE' })
export default TauriEvent

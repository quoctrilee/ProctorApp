import { DataTypes } from 'sequelize'
import { sequelize } from '../config/database.js'
import TauriSession from './TauriSession.js'

const ScoreRun = sequelize.define('ScoreRun', {
  id: { type: DataTypes.UUID, primaryKey: true },
  session_id: { type: DataTypes.UUID, allowNull: false },
  created_by: DataTypes.INTEGER,
  config: { type: DataTypes.JSONB, allowNull: false },
  inputs: { type: DataTypes.JSONB, allowNull: false },
  result: { type: DataTypes.JSONB, allowNull: false },
  decision: DataTypes.JSONB,
}, { tableName: 'score_runs', updatedAt: false, indexes: [{ fields: ['session_id','createdAt'] }] })

ScoreRun.belongsTo(TauriSession, { foreignKey: 'session_id', onDelete: 'CASCADE' })
export default ScoreRun

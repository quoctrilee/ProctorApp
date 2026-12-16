import { DataTypes } from 'sequelize'
import { sequelize } from '../config/database.js'
import User from './User.js'

const ExamRoom = sequelize.define('ExamRoom', {
  id: {
    type: DataTypes.INTEGER,
    primaryKey: true,
    autoIncrement: true,
  },
  code: {
    type: DataTypes.STRING(10),
    allowNull: false,
    unique: true,
  },
  subject_name: {
    type: DataTypes.STRING(100),
    allowNull: false,
    validate: {
      notEmpty: { msg: 'Tên môn học không được để trống' },
    },
  },
  teacher_id: {
    type: DataTypes.INTEGER,
    allowNull: false,
    references: {
      model: User,
      key: 'id',
    },
  },
  status: {
    type: DataTypes.ENUM('pending', 'active', 'ended'),
    allowNull: false,
    defaultValue: 'pending',
  },
  started_at: {
    type: DataTypes.DATE,
    allowNull: true,
  },
  monitoring_policy: DataTypes.JSONB,
  risk_config: DataTypes.JSONB,
  risk_locked: { type: DataTypes.BOOLEAN, allowNull: false, defaultValue: false },
  exam_url: { type: DataTypes.TEXT, allowNull: true },
  ended_at: {
    type: DataTypes.DATE,
    allowNull: true,
  },
}, {
  tableName: 'exam_rooms',
  timestamps: true,
})

ExamRoom.belongsTo(User, { foreignKey: 'teacher_id', as: 'teacher' })

export default ExamRoom

import { DataTypes, Sequelize } from 'sequelize'
import { fileURLToPath } from 'node:url'
import dotenv from 'dotenv'

dotenv.config({ path: fileURLToPath(new URL('../../.env', import.meta.url)), quiet: true })

function parsePositiveInt(value, fallback) {
  const num = Number(value)
  return Number.isInteger(num) && num > 0 ? num : fallback
}

function isLocalHost(host) {
  return ['localhost', '127.0.0.1', '::1'].includes((host || '').toLowerCase())
}

function resolveSslOption(host, sslMode) {
  if (process.env.DB_SSL === 'false' || sslMode === 'disable') return false
  const shouldUseSsl =
    process.env.DB_SSL === 'true' ||
    ['require', 'verify-ca', 'verify-full', 'prefer'].includes(sslMode) ||
    !isLocalHost(host)
  if (!shouldUseSsl) return false
  return {
    rejectUnauthorized: process.env.DB_SSL_REJECT_UNAUTHORIZED === 'true',
  }
}

function buildSequelizeConfig() {
  const databaseUrl = process.env.DATABASE_URL?.trim()

  let database
  let username
  let password
  let host
  let port
  let sslMode

  if (databaseUrl) {
    const parsed = new URL(databaseUrl)
    database = decodeURIComponent(parsed.pathname.replace(/^\//, '')) || 'postgres'
    username = decodeURIComponent(parsed.username || 'postgres')
    password = decodeURIComponent(parsed.password || '')
    host = parsed.hostname
    port = parsePositiveInt(parsed.port, 5432)
    sslMode = parsed.searchParams.get('sslmode')?.toLowerCase()
  } else {
    database = process.env.DB_NAME || 'postgres'
    username = process.env.DB_USER || 'postgres'
    password = process.env.DB_PASS ?? ''
    host = process.env.DB_HOST || 'localhost'
    port = parsePositiveInt(process.env.DB_PORT, 5432)
  }

  const ssl = resolveSslOption(host, sslMode)
  const dialectOptions = ssl ? { ssl } : {}

  return {
    database,
    username,
    password,
    options: {
      host,
      port,
      dialect: 'postgres',
      logging: false,
      dialectOptions,
      pool: {
        max: parsePositiveInt(process.env.DB_POOL_MAX, 10),
        min: 0,
        acquire: 30_000,
        idle: 10_000,
      },
    },
  }
}

const { database, username, password, options } = buildSequelizeConfig()

export const sequelize = new Sequelize(database, username, password, options)

export function jsonColumn(field) {
  return {
    type: DataTypes.JSONB,
    allowNull: false,
    get() {
      const value = this.getDataValue(field)
      return typeof value === 'string' ? JSON.parse(value) : value
    },
  }
}

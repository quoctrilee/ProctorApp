import { setTimeout as delay } from 'node:timers/promises'
import { QueryTypes } from 'sequelize'
import { sequelize } from '../config/database.js'
import '../models/User.js'
import '../models/Session.js'
import '../models/ExamRoom.js'
import '../models/TauriSession.js'
import '../models/TauriEvent.js'
import '../models/ScoreRun.js'

const additions = {
  tauri_events: { evidence_path: 'TEXT' },
  exam_rooms: {
    monitoring_policy: 'JSONB',
    risk_config: 'JSONB',
    risk_locked: 'BOOLEAN NOT NULL DEFAULT FALSE',
    exam_url: 'TEXT',
  },
  tauri_sessions: {
    risk_score: 'JSONB',
    risk_gaps: 'JSONB',
    evidence_stopped_at: 'TIMESTAMPTZ',
    admission: "VARCHAR(16) NOT NULL DEFAULT 'approved'",
  },
}

// Even ADD COLUMN IF NOT EXISTS takes an exclusive lock. Check the catalog first
// and release each table's lock before touching the next one.
async function upgradeSchema() {
  const columns = await sequelize.query(`
    SELECT c.relname, a.attname, c.relrowsecurity
    FROM pg_class c JOIN pg_attribute a ON a.attrelid = c.oid
    WHERE c.relnamespace = 'public'::regnamespace
      AND c.relname IN ('exam_rooms', 'tauri_sessions', 'tauri_events', 'score_runs')
      AND a.attnum > 0 AND NOT a.attisdropped
  `, { type: QueryTypes.SELECT })

  for (const [table, definitions] of Object.entries(additions)) {
    const existing = new Set(columns.filter(row => row.relname === table).map(row => row.attname))
    const missing = Object.keys(definitions).filter(name => !existing.has(name))
    if (!missing.length) continue
    const clauses = missing.map(name => `ADD COLUMN IF NOT EXISTS ${name} ${definitions[name]}`)
    await sequelize.transaction(async transaction => {
      await sequelize.query("SET LOCAL lock_timeout = '2s'", { transaction })
      await sequelize.query(`ALTER TABLE public.${table} ${clauses.join(', ')}`, { transaction })
    })
  }
  if (!columns.some(row => row.relname === 'score_runs' && row.relrowsecurity)) {
    await sequelize.query('ALTER TABLE public.score_runs ENABLE ROW LEVEL SECURITY')
  }
}

export async function connectDB() {
  await sequelize.authenticate()
  for (let attempt = 1; ; attempt++) {
    try {
      await sequelize.sync()
      await upgradeSchema()
      return
    } catch (error) {
      const code = error.original?.code ?? error.parent?.code ?? error.code
      if (attempt >= 4 || !['40P01', '55P03'].includes(code)) throw error
      console.warn(`PostgreSQL lock conflict (${code}). Retrying schema initialization (${attempt}/3).`)
      await delay(200 * 2 ** (attempt - 1) + Math.random() * 200)
    }
  }
}

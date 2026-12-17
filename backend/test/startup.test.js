import { test } from 'node:test'
import assert from 'node:assert/strict'
import { pathToFileURL } from 'node:url'
import { sequelize } from '../src/config/database.js'
import { connectDB } from '../src/libs/data.js'

test('startup retries lock conflicts only and stops after four attempts', async t => {
  t.mock.method(sequelize, 'authenticate', async () => {})
  const sync = t.mock.method(sequelize, 'sync', async () => {
    throw Object.assign(new Error('locked'), { original: { code: '55P03' } })
  })
  await assert.rejects(connectDB(), /locked/)
  assert.equal(sync.mock.callCount(), 4)
  sync.mock.mockImplementation(async () => { throw new Error('invalid configuration') })
  await assert.rejects(connectDB(), /invalid configuration/)
  assert.equal(sync.mock.callCount(), 5)
})

test('startup upgrades legacy tables separately, recovers from deadlock and skips DDL on restart', {
  skip: !process.env.PGLITE_MODULE, timeout: 30000,
}, async t => {
  const { PGlite } = await import(pathToFileURL(process.env.PGLITE_MODULE))
  const db = new PGlite()
  t.after(() => db.close())
  await db.exec(`
    CREATE TABLE exam_rooms (id int);
    CREATE TABLE tauri_events (seq int);
    CREATE TABLE tauri_sessions (id int, started_at timestamptz, start_requested boolean);
    INSERT INTO tauri_sessions VALUES (1, now(), false), (2, null, true), (3, null, false);
    CREATE TABLE score_runs (id int);
  `)
  const statements = []
  let injectDeadlock = true
  const client = {
    query(sql, args, callback) {
      if (typeof args === 'function') { callback = args; args = [] }
      statements.push(sql.trim())
      if (injectDeadlock && sql.includes('ALTER TABLE public.tauri_sessions')) {
        injectDeadlock = false
        return callback(Object.assign(new Error('deadlock detected'), { code: '40P01' }))
      }
      db.query(sql, args).then(result => callback(null, result), callback)
    },
  }
  t.mock.method(sequelize.connectionManager, 'getConnection', async () => client)
  t.mock.method(sequelize.connectionManager, 'releaseConnection', async () => {})
  t.mock.method(sequelize, 'sync', async () => {})

  await connectDB()
  assert.equal(injectDeadlock, false)
  assert.equal(statements.filter(sql => sql.startsWith('ALTER TABLE public.exam_rooms')).length, 1)
  assert.equal(statements.filter(sql => sql.startsWith('ALTER TABLE public.tauri_sessions')).length, 2)
  assert.ok(statements.some(sql => sql.startsWith('ROLLBACK')))
  const sessions = await db.query('SELECT admission FROM tauri_sessions ORDER BY id')
  assert.deepEqual(sessions.rows.map(row => row.admission), ['approved', 'approved', 'approved'])
  const security = await db.query("SELECT relrowsecurity FROM pg_class WHERE relname = 'score_runs'")
  assert.equal(security.rows[0].relrowsecurity, true)

  statements.length = 0
  await connectDB()
  assert.ok(!statements.some(sql => /^(ALTER|UPDATE)/i.test(sql)))
})

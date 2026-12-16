import { test } from 'node:test'
import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { once } from 'node:events'
import { readFile, mkdtemp } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { pathToFileURL } from 'node:url'
import express from 'express'
import roomRouter from '../src/routes/examRoomRoute.js'
import { sequelize } from '../src/config/database.js'
import { computeHash } from '../src/libs/eventHash.js'
import { desktopRouter, teacherRouter, expireInactiveSessions } from '../src/routes/tauriRoute.js'

// Optional local PostgreSQL WASM integration. Never open the configured production DB.
test('room ownership, snapshot, retry, SSE, finish, review and rescore', {
  skip: !process.env.PGLITE_MODULE, timeout: 60000,
}, async t => {
  const { PGlite } = await import(pathToFileURL(process.env.PGLITE_MODULE))
  const db = new PGlite()
  t.after(() => db.close())
  const sql = await readFile(new URL('../supabase/schema.sql', import.meta.url), 'utf8')
  await db.exec('CREATE ROLE anon; CREATE ROLE authenticated;')
  await db.exec(sql)
  await db.exec(sql)
  await db.exec(`
    INSERT INTO users (username,email,password_hash,first_name,last_name) VALUES ('test','test@local','test','A','B');
    INSERT INTO exam_rooms(code,subject_name,teacher_id,exam_url) VALUES ('TEST','Test',1,'https://example.org');
  `)
  const client = {
    query(sql, args, callback) {
      if (typeof args === 'function') { callback = args; args = [] }
      db.query(sql, args).then(result => callback(null, { ...result, rowCount: result.affectedRows || result.rows.length }), callback)
    },
  }
  sequelize.connectionManager.getConnection = async () => client
  sequelize.connectionManager.releaseConnection = async () => {}
  const app = express()
  app.use(express.json())
  app.use('/t', (req, res, next) => { req.user = {id:Number(req.get('teacher') || 1),role:'admin'};next() }, teacherRouter)
  app.use('/api/exam-rooms', (req, res, next) => { req.user = {id:Number(req.get('teacher') || 1),role:'admin'};next() }, roomRouter)
  app.use(desktopRouter)
  app.use('/api/v1', desktopRouter)
  if (process.env.RISK_BROWSER) {
    const dist = fileURLToPath(new URL('../../frontend/dist/',import.meta.url))
    app.use(express.static(dist,{index:false}))
    app.get(['/','/rooms','/rooms/1'],async (req,res) => {
      const html = await readFile(join(dist,'index.html'),'utf8')
      res.send(html.replace('<head>', `<head><script>
        localStorage.setItem('auth-storage',JSON.stringify({version:0,state:{accessToken:'test',user:{role:'admin',first_name:'A',last_name:'B'}}}))
        const local = url => {
          const parsed = new URL(url, location.href)
          if (location.pathname === '/' && parsed.pathname !== '/api/exam-rooms/stats') {
            document.body.dataset.unexpected = parsed.pathname
          }
          return parsed.pathname.replace('/api/v1/teacher','/t') + parsed.search
        }
        const open = XMLHttpRequest.prototype.open
        XMLHttpRequest.prototype.open = function(method,url,...args) { return open.call(this,method,local(url),...args) }
        window.fetch = () => Promise.reject(Error('test polling fallback'))
        let stage = 0
        const tick = setInterval(() => {
          const find = label => [...document.querySelectorAll('button')].find(b => b.textContent.includes(label))
          if (stage === 0 && document.body.innerText.includes('Phân bố mức rà soát') && !document.body.dataset.unexpected) {
            if (!find('Phòng thi')) {
              document.querySelector('[aria-label="Mở menu"]')?.click()
              return
            }
            document.body.dataset.overview = 'aggregate'
            find('Phòng thi')?.click()
            stage++
          }
          if (stage === 1 && document.querySelector('a[href="/rooms/1"]')) {
            find('Tạo phòng thi').click()
            stage = 11
          } else if (stage === 11 && document.querySelector('#room-info')) {
            for (const input of document.querySelectorAll('#room-info input')) {
              Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,input.type === 'url' ? 'https://example.org' : 'Browser policy')
              input.dispatchEvent(new Event('input',{bubbles:true}))
            }
            stage = 12
          } else if (stage === 12) {
            find('Tiếp tục · Quy tắc').click()
            stage = 13
          } else if (stage === 13 && document.querySelectorAll('[role=switch]').length === 10) {
            document.querySelector('[role=switch]').click()
            stage = 14
          } else if (stage === 14 && document.querySelector('[role=switch]').getAttribute('aria-checked') === 'false') {
            const dialog = document.querySelector('[role=dialog]')
            const footer = dialog.querySelector('footer')
            const switches = [...dialog.querySelectorAll('[role=switch]')]
            for (const item of switches) {
              item.scrollIntoView({block:'center',behavior:'instant'})
              const rect = item.getBoundingClientRect()
              const bottom = footer.getBoundingClientRect()
              const belowHeader = rect.top >= dialog.querySelector('header').getBoundingClientRect().bottom - 1
              const clickable = [rect.left + 20, rect.right - 20].every(x =>
                item.contains(document.elementFromPoint(x, rect.top + rect.height / 2)))
              if (!belowHeader || rect.bottom > bottom.top + 1 || bottom.bottom > innerHeight || !clickable) {
                document.body.dataset.overlap = item.getAttribute('aria-label')
                return
              }
            }
            dialog.querySelector('[aria-label="Đồng hồ hệ thống"]').click()
            stage = 16
          } else if (stage === 16 && document.querySelector('[aria-label="Đồng hồ hệ thống"]').getAttribute('aria-checked') === 'false') {
            document.body.dataset.policy = 'verified'
            document.querySelector('[role=dialog] footer button:last-child').click()
            stage = 15
          } else if (stage === 15 && !document.querySelector('[role=dialog]')) {
            document.querySelector('a[href="/rooms/1"]').click()
            stage = 2
          }
          const view = document.querySelector('button[aria-label="Nhật ký của Late"]')
          if (!view) return
          if (stage === 2) {
            const summary = [...document.querySelectorAll('summary')].find(s => s.textContent.includes('Quy tắc giám sát'))
            if (!summary?.parentElement.textContent.includes('10/10')) return
            summary.click()
            document.body.dataset.rules = 'loaded'
            view.click()
            stage++
          } else if (stage === 3 && view.closest('tr').nextElementSibling?.innerText.includes('Phát hiện phiên điều khiển từ xa')) {
            document.body.dataset.inline = 'verified'
            view.click()
            stage++
          } else if (stage === 4 && view.getAttribute('aria-expanded') === 'false' && !document.querySelector('tr[id^="detail-"]')) {
            document.body.dataset.closed = 'verified'
            view.click()
            stage++
          } else if (stage === 5 && find('Điểm và rà soát')) {
            find('Điểm và rà soát').click()
            stage++
          } else if (stage === 6 && document.body.innerText.includes('Lịch sử chấm (2)')) {
            document.body.dataset.history = 'verified'
            document.querySelector('button[aria-label="Nhật ký của Visual"]').click()
            stage++
          } else if (stage === 7 && document.body.innerText.includes('Lần chấm cũ đã trừ 50 điểm')) {
            if (document.querySelector('[aria-label="Phạm vi chấm lại"]')?.value !== 'one') return
            const preview = find('Xem trước chấm lại')
            preview.closest('details').open = true
            preview.click()
            stage++
          } else if (stage === 8 && document.body.innerText.includes('60 → 110 điểm') && document.body.innerText.includes('Vàng → Đỏ')) {
            document.body.dataset.preview = 'verified'
            document.body.dataset.fits = String(document.documentElement.scrollWidth <= window.innerWidth)
            clearInterval(tick)
          }
        }, 100)
      </script>`))
    })
  }
  app.use((err,req,res,next) => res.status(500).json({error:err.message,sql:err.sql}))
  const server = app.listen(0, '127.0.0.1')
  await once(server,'listening')
  t.after(() => { server.closeAllConnections();server.close() })
  const url = 'http://127.0.0.1:' + server.address().port
  let token
  async function request(path, data, status=200, teacher=1, method=data?'POST':'GET') {
    const res = await fetch(url+path, {method,headers:{teacher,authorization:'Bearer '+token,'content-type':'application/json'},
      body:data && JSON.stringify(data)})
    const body = await res.json()
    assert.equal(res.status,status,path + ' ' + JSON.stringify(body.error) + ' ' + (body.sql ?? ''))
    return body
  }
  const room = '/t/rooms/1'
  assert.equal((await request('/api/v1/health')).monitoring_policy_version, 1)
  const legacy = (await request('/api/exam-rooms/1')).room.monitoring_policy
  assert.equal(Object.keys(legacy).length, 10)
  assert.ok(Object.values(legacy).every(flag => flag === true))
  await request(room+'/risk',undefined,404,2)
  await request(room+'/stream',undefined,404,2)
  const config = {rules:{usb:{enabled:false}}}
  await request(room+'/risk',undefined,403)
  await request(room+'/risk',{config},403,1,'PUT')
  const joined = await request('/sessions/join',{code:'TEST',student_id:'s1',student_name:'Name',device:{machine_id:'m'}})
  token = joined.token
  const path = '/sessions/'+joined.session_id
  await request(path+'/heartbeat',{state:'READY'})
  await request('/t'+path+'/start-exam',{})
  await request(room+'/risk',{config},403,1,'PUT')
  await request(path+'/heartbeat',{state:'IN_PROGRESS'})
  const stream = await fetch(url+room+'/stream')
  const reader = stream.body.pipeThrough(new TextDecoderStream()).getReader()
  assert.match((await reader.read()).value,/total_score/)
  function eventChain(owner) {
    let prev = owner.chain_seed
    const epoch = randomUUID()
    return (type, seq, extra = {}, ms = seq*100) => {
      const id = randomUUID(), ts = Date.now(), payload = {...extra, _clock:{epoch,ms}}
      const hash = computeHash({prevHash:prev,id,sessionId:owner.session_id,seq,eventType:type,ts,payload})
      const row = {seq, type, id, ts, mono_ms:ms, source:'os', severity:'warning', payload,
        session_id:owner.session_id,prev_hash:prev,hash}
      prev = hash
      return row
    }
  }
  const event = eventChain(joined)
  const events = [event('USB_DEVICE_ATTACHED',1),event('AUDIO_SPEECH_DETECTED',2,{duration_ms:3100})]
  assert.equal((await request(path+'/events',{events})).capture_evidence,false)
  await request(path+'/events',{events})
  assert.match((await reader.read()).value,/"total_score":70/)
  await reader.cancel()
  const finish = {last_seq:2,ended_at_ms:Date.now(),reason:'student_finish'}
  await request(path+'/finish',finish)
  await request(path+'/finish',finish)
  const history = '/t'+path+'/runs'
  await request(history,undefined,404,2)
  const {runs} = await request(history)
  assert.equal(runs.length,1)
  assert.equal(runs[0].result.level,2)
  await request(history+'/'+runs[0].id+'/decision',{outcome:'clear'})
  assert.ok(!('config' in runs[0]))
  assert.ok(!('weight' in runs[0].result.contributions[0]))
  assert.ok(!('config_version' in runs[0].result))
  await request(room+'/rescore',{config},422)
  const summary = await request(room+'/rescore',{})
  assert.deepEqual(summary.points, {before:70, after:70})
  assert.deepEqual(summary.after,[0,0,1])
  await request(room+'/rescore',{confirm:summary.token})
  await request(room+'/rescore',{confirm:summary.token},409)
  const after = (await request(history)).runs
  assert.equal(after.length,2)
  assert.equal(after[1].decision.outcome,'clear')
  assert.equal(after[0].result.total_score,70)
  const late = await request('/sessions/join',{code:'TEST',student_id:'s2',student_name:'Late',device:{machine_id:'m2'}})
  token = late.token
  const second = '/sessions/' + late.session_id
  await request(second+'/heartbeat',{state:'IN_PROGRESS'},409)
  await request(second+'/heartbeat',{state:'READY'})
  await request('/t'+second+'/start-exam',{})
  await request(second+'/heartbeat',{state:'IN_PROGRESS'})
  await expireInactiveSessions(new Date(Date.now()+310000))
  const runs2 = '/t'+second+'/runs'
  const timedOut = (await request(runs2)).runs
  assert.equal(timedOut.length,1)
  assert.equal(timedOut[0].result.queue,'technical')
  const id = randomUUID(), ts = Date.now(), payload = { _clock:{ epoch:randomUUID(),ms:1 } }
  const type = 'REMOTE_SESSION_DETECTED'
  const hash = computeHash({prevHash:late.chain_seed,id,sessionId:late.session_id,seq:1,eventType:type,ts,payload})
  const lateEvent = {id,session_id:late.session_id,seq:1,type,source:'os',severity:'critical',ts,mono_ms:1,
    payload,prev_hash:late.chain_seed,hash}
  await request(second+'/events',{events:[lateEvent]})
  await request(second+'/events',{events:[lateEvent]})
  const updated = (await request(runs2)).runs
  assert.equal(updated.length,2)
  assert.equal(updated[0].result.level,2)
  assert.equal(updated[1].result.level,0)
  assert.equal((await request('/t/sessions?room_id=1')).sessions.length,2)
  const stats = await request('/api/exam-rooms/stats')
  assert.deepEqual(stats.levels,[0,0,2])
  assert.equal(stats.activity.length,7)
  assert.equal(stats.activity.at(-1).total,2)
  assert.equal(stats.totalWarnings,3)
  assert.equal(stats.totalRooms,1)
  assert.ok(!('rooms' in stats) && !('sessions' in stats))
  assert.equal((await request('/api/exam-rooms/stats',undefined,200,2)).totalParticipants,0)
  assert.equal((await request('/api/exam-rooms')).rooms[0].flagged,2)
  const recent = '/t'+path+'/events?order=recent&alerts=true'
  assert.deepEqual((await request(recent)).events.map(e=>e.seq),[2,1])
  assert.deepEqual((await request(recent+'&before_seq=2')).events.map(e=>e.seq),[1])
  assert.deepEqual((await request(recent+'&type=USB_DEVICE_ATTACHED')).events.map(e=>e.seq),[1])
  assert.equal((await request('/t'+path+'/event-groups')).groups.length,2)
  await request(recent,undefined,404,2)
  // Simulate a room with a frozen 1.3 configuration and an existing capped score.
  await db.exec(`UPDATE exam_rooms SET risk_config = risk_config || '{"ai_group_cap":60,"webcam_group_cap":60}'::jsonb WHERE id=1`)
  const visual = await request('/sessions/join',{code:'TEST',student_id:'s3',student_name:'Visual',device:{machine_id:'m3'}})
  token = visual.token
  const visualPath = '/sessions/'+visual.session_id
  await request(visualPath+'/heartbeat',{state:'READY'})
  await request('/t'+visualPath+'/start-exam',{})
  await request(visualPath+'/heartbeat',{state:'IN_PROGRESS'})
  const record = eventChain(visual)
  const phone = {rule:'webcam_phone',frames:10,hits:8,duration_ms:3000}
  const observations = [
    record('WEBCAM_DETECTED',1,phone,3000),
    record('AUDIO_SPEECH_DETECTED',2,{duration_ms:6000,clip_id:'c1'},7000),
    record('WEBCAM_DETECTED',3,phone,10000),
    record('WEBCAM_SIGNAL_LOST',4,{},12000),
    record('WEBCAM_SIGNAL_RESTORED',5,{},16000),
  ]
  await request(visualPath+'/events',{events:observations})
  const currentScore = async () => (await request('/t/sessions?room_id=1')).sessions.find(s=>s.id===visual.session_id).risk_score
  const live = await currentScore()
  assert.deepEqual([live.provisional,live.total_score,live.level,live.queue],[true,110,2,'mandatory'])
  await request(visualPath+'/finish',{...finish,last_seq:5,ended_at_ms:Date.now()})
  const final = await currentScore()
  assert.deepEqual([final.provisional,final.total_score,final.level],[false,110,2])
  await db.query(`UPDATE tauri_sessions SET risk_score = risk_score || '{"total_score":60,"level":1,"ai":60,"ai_discount":40,"webcam_discount":10}'::jsonb WHERE id=$1`, [visual.session_id])
  const check = await request(room+'/rescore',{session_ids:[visual.session_id]})
  assert.deepEqual(check.points,{before:60,after:110})
  assert.deepEqual(check.before,[0,1,0])
  assert.deepEqual(check.after,[0,0,1])
  assert.equal((await currentScore()).total_score,60)
  assert.equal((await request('/t'+visualPath+'/runs')).runs.length,1)
  const input = {subject_name:'Policy test',exam_url:'https://example.org/',monitoring_policy:{webcam_enabled:false,usb_guard:false}}
  await request('/api/exam-rooms',{...input,monitoring_policy:{allowed_origins:[]}},422)
  const created = (await request('/api/exam-rooms',input,201)).room
  assert.equal(created.monitoring_policy.webcam_enabled,false)
  assert.equal(created.monitoring_policy.enable_microphone,true)
  assert.ok(!('risk_config' in created))
  const saved = await request('/api/exam-rooms/'+created.id,{...input,monitoring_policy:{...input.monitoring_policy,enable_microphone:false}},200,1,'PUT')
  const stored = (await request('/api/exam-rooms/'+created.id)).room.monitoring_policy
  assert.deepEqual(stored, {...legacy, webcam_enabled:false, usb_guard:false, enable_microphone:false})
  assert.deepEqual(stored, saved.room.monitoring_policy)
  const identity = {code:created.code,student_id:'demo',student_name:'Demo',device:{machine_id:'demo'}}
  const student = await request('/sessions/join',identity)
  const expected = {...stored, allowed_origins:['https://example.org']}
  assert.deepEqual(student.policy, expected)
  token = student.token
  const studentPath = '/sessions/'+student.session_id
  const stalePolicy = () => db.query("UPDATE tauri_sessions SET policy = '{}' WHERE id = $1", [student.session_id])
  await stalePolicy()
  assert.deepEqual((await request(studentPath+'/policy')).policy, expected)
  assert.deepEqual((await request(studentPath+'/heartbeat',{state:'JOINED'})).policy, expected)
  await stalePolicy()
  const rejoined = await request('/sessions/join',identity)
  token = rejoined.token
  assert.equal(rejoined.session_id,student.session_id)
  assert.deepEqual(rejoined.policy, expected)
  await request('/api/exam-rooms/'+created.id,input,409,1,'PUT')
  await request('/t/sessions/'+student.session_id+'/policy',{policy:{usb_guard:true}},403)
  await request('/api/exam-rooms/'+created.id+'/start',{},200,1,'PATCH')
  await request(studentPath+'/heartbeat',{state:'IN_PROGRESS'})
  await db.query("UPDATE exam_rooms SET monitoring_policy = '{}' WHERE id = $1", [created.id])
  assert.deepEqual((await request(studentPath+'/heartbeat',{state:'IN_PROGRESS'})).policy, expected)
  assert.deepEqual((await request('/sessions/join',identity)).policy, expected)
  await expireInactiveSessions()
  if (process.env.RISK_BROWSER) {
    for (const windowSize of ['1440,980','1280,650','390,844']) {
      const profile = await mkdtemp(join(tmpdir(),'proctor-ui-'))
      const {stdout} = await promisify(execFile)(process.env.RISK_BROWSER, [
        '--headless','--disable-gpu','--disable-background-networking','--no-first-run','--no-default-browser-check',
        '--user-data-dir='+profile,'--window-size='+windowSize,'--virtual-time-budget=10000','--dump-dom',url+'/',
      ], {windowsHide:true,timeout:30000,maxBuffer:2000000})
      assert.ok(!stdout.includes('data-overlap='), windowSize + ' ' + stdout.match(/data-overlap="[^"]*"/)?.[0])
      for (const label of ['data-policy="verified"','data-rules="loaded"','data-overview="aggregate"','data-inline="verified"','data-closed="verified"','data-fits="true"','Đỏ · 70','Quy tắc giám sát','Ưu tiên rà soát','data-history="verified"','data-preview="verified"','Xem trước chấm lại']) {
        assert.ok(stdout.includes(label),windowSize + ' ' + label + ' missing in ' + stdout.replace(/<[^>]+>/g,' ').slice(-1800))
      }
      const latest = await db.query("SELECT monitoring_policy FROM exam_rooms WHERE subject_name = 'Browser policy' ORDER BY id DESC LIMIT 1")
      assert.deepEqual(latest.rows[0]?.monitoring_policy, {...legacy, webcam_enabled:false, integrity_check:false})
    }
  }
})

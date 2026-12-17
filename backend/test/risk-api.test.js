import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash, randomUUID } from 'node:crypto'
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
test('room ownership, snapshot, retry, SSE, finish, review and device blocking', {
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
  app.use('/t', (req, res, next) => { req.user = {id:Number(req.get('teacher') || 1),role:req.get('role') || 'admin'};next() }, teacherRouter)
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
            find('Lịch sử thi').click()
            stage = 30
          }
          if (stage >= 30 && document.querySelectorAll('thead th button').length === 5) {
            const headers = document.querySelectorAll('thead th button')
            const counts = [...document.querySelectorAll('tbody tr')].map(row => parseInt(row.cells[2].textContent))
            if (stage === 30) {
              headers[2].click()
              stage = 31
            } else if (stage === 31 && document.querySelector('th[aria-sort="ascending"]')) {
              if (!counts.every((n,i) => !i || n >= counts[i-1])) return
              headers[2].click()
              stage = 32
            } else if (stage === 32 && document.querySelector('th[aria-sort="descending"]')) {
              if (!counts.every((n,i) => !i || n <= counts[i-1])) return
              headers[4].click()
              stage = 33
            } else if (stage === 33 && headers[4].closest('th').getAttribute('aria-sort') === 'ascending') {
              const rooms = [...document.querySelectorAll('button')].find(b => !b.closest('th') && b.textContent.includes('Phòng thi'))
              if (!rooms) {
                document.querySelector('[aria-label="Mở menu"]')?.click()
                return
              }
              document.body.dataset.historySort = 'verified'
              rooms.click()
              stage = 1
            }
          }
          if (stage === 1 && document.querySelector('a[href="/rooms/1"]')) {
            if (document.querySelector('[aria-label="Tìm phòng thi"]') || find('Kết thúc')?.querySelector('svg')) return
            find('Môn học').click()
            stage = 20
          } else if (stage === 20 && document.querySelector('th[aria-sort="ascending"]')) {
            if (document.querySelector('tbody tr a').getAttribute('href') === '/rooms/1') return
            find('Môn học').click()
            stage = 21
          } else if (stage === 21 && document.querySelector('th[aria-sort="descending"]')) {
            if (document.querySelector('tbody tr a').getAttribute('href') !== '/rooms/1') return
            document.querySelector('[aria-label="Lọc theo Mã phòng"]').click()
            stage = 22
          } else if (stage === 22 && document.querySelector('input[type=search]')) {
            const input = document.querySelector('input[type=search]')
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,'test')
            input.dispatchEvent(new Event('input',{bubbles:true}))
            stage = 23
          } else if (stage === 23 && document.querySelectorAll('tbody tr').length === 1) {
            find('Xong').click()
            stage = 24
          } else if (stage === 24 && !document.querySelector('[role=dialog]')) {
            document.body.dataset.columns = 'verified'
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
            if (document.querySelector('[aria-label="Tìm thí sinh"]') || find('Kết thúc phòng').querySelector('svg')) return
            if (find('Duyệt') || document.body.innerText.includes('chờ duyệt')) return
            const titles = [...document.querySelectorAll('thead th')].map(th => th.textContent.trim())
            if (titles.includes('Dữ liệu') || !titles.includes('Thao tác')) return
            const block = document.querySelector('button[aria-label^="Chặn máy của Browser"]')
            if (!block || !block.closest('tr').innerText.includes('Đang thi')) return
            block.scrollIntoView({block:'center',behavior:'instant'})
            const rect = block.getBoundingClientRect()
            if (!block.contains(document.elementFromPoint(rect.left + rect.width/2, rect.top + rect.height/2))) return
            document.querySelector('button[aria-label="Nhật ký của Browser"]').click()
            stage = 27
          } else if (stage === 27 && find('Quản lý phiên')) {
            find('Quản lý phiên').click()
            stage = 28
          } else if (stage === 28 && find('Kết thúc phiên')) {
            const block = find('Kết thúc phiên').parentElement.querySelector('button[aria-label^="Chặn máy của Browser"]')
            if (!block || block.disabled || !block.getClientRects().length) return
            window.confirm = text => text.includes('Chặn máy') && text.includes('Browser')
            block.click()
            stage = 25
          } else if (stage === 25 && document.querySelector('button[aria-label^="Bỏ chặn của Browser"]')) {
            find('Mã số').click()
            stage = 26
          } else if (stage === 26 && document.querySelector('th[aria-sort="ascending"]')) {
            document.body.dataset.admission = 'verified'
            const summary = [...document.querySelectorAll('summary')].find(s => s.textContent.includes('Quy tắc giám sát'))
            if (!summary?.parentElement.textContent.includes('10/10')) return
            summary.click()
            document.body.dataset.rules = 'loaded'
            view.click()
            stage = 3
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
            if (document.body.innerText.includes('chấm lại')) return
            document.body.dataset.log = 'verified'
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
  async function request(path, data, status=200, teacher=1, method=data?'POST':'GET', headers={}) {
    const res = await fetch(url+path, {method,headers:{teacher,authorization:'Bearer '+token,'content-type':'application/json',...headers},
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
  assert.equal(joined.exam.url, null)
  assert.equal((await request(path+'/heartbeat',{state:'READY'})).start, false)
  await request('/t'+path+'/approve',{},404)
  await request('/t'+path+'/block',{},403,1,'POST',{role:'student'})
  await request('/t'+path+'/start-exam',{})
  assert.equal((await request(path+'/heartbeat',{state:'READY'})).exam_url,'https://example.org')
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
  const resumed = await request('/sessions/join',{code:'TEST',student_id:'s1',student_name:'Name',device:{machine_id:'m'}})
  token = resumed.token
  assert.equal(resumed.last_seq, 2)
  assert.equal(resumed.event_counts.warning, 2)
  const repeat = {code:' test ',student_id:'s1',student_name:'Other name',device:{machine_id:'m'}}
  const ended = {...event('SESSION_ENDED',3),source:'app',severity:'info'}
  await request(path+'/events',{events:[ended]})
  assert.equal((await request('/sessions/join',repeat,410)).error.code,'DEVICE_ATTEMPT_ENDED')
  const finish = {last_seq:3,ended_at_ms:Date.now(),reason:'student_finish'}
  await request(path+'/finish',finish)
  await request(path+'/finish',finish)
  for (const student_id of ['s1','different']) {
    assert.equal((await request('/sessions/join',{...repeat,student_id},410)).error.code,'DEVICE_ATTEMPT_ENDED')
  }
  assert.equal((await request('/sessions/join',{...repeat,device:{machine_id:'other'}},410)).error.code,'SESSION_ENDED')
  const history = '/t'+path+'/runs'
  await request(history,undefined,404,2)
  const {runs} = await request(history)
  assert.equal(runs.length,1)
  assert.equal(runs[0].result.level,2)
  await request(history+'/'+runs[0].id+'/decision',{outcome:'clear'})
  assert.ok(!('config' in runs[0]))
  assert.ok(!('weight' in runs[0].result.contributions[0]))
  assert.ok(!('config_version' in runs[0].result))
  assert.equal((await fetch(url+room+'/rescore',{method:'POST'})).status,404)
  const after = (await request(history)).runs
  assert.equal(after.length,1)
  assert.equal(after[0].decision.outcome,'clear')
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
  assert.equal((await request('/t'+path+'/event-groups')).groups.length,3)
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
  const jpeg = Buffer.from('ffd8ffe00002ffd9','hex')
  const wav = Buffer.from('524946462600000057415645666d74201000000001000100803e0000007d00000200100064617461020000000000','hex')
  const sha = data => createHash('sha256').update(data).digest('hex')
  const objects = new Map()
  const realFetch = globalThis.fetch
  process.env.SUPABASE_URL = 'https://test-project.supabase.co'
  process.env.SUPABASE_SECRET_KEY = 'sb_secret_test'
  t.mock.method(globalThis, 'fetch', async (target, options) => {
    if (!String(target).startsWith('https://test-project.supabase.co/')) return realFetch(target,options)
    assert.equal(options.headers.apikey,'sb_secret_test')
    const key = target.split('exam-evidence/')[1]
    if (options.method === 'POST') objects.set(key,options.body)
    return new Response(objects.get(key))
  })
  const observations = [
    {...record('WEBCAM_DETECTED',1,{...phone,image_sha256:sha(jpeg)},3000),source:'app'},
    {...record('AUDIO_SPEECH_DETECTED',2,{duration_ms:6000,clip_id:'c1',clip_sha256:sha(wav),upload_evidence:true},7000),source:'audio'},
    record('WEBCAM_DETECTED',3,phone,10000),
    record('WEBCAM_SIGNAL_LOST',4,{},12000),
    record('WEBCAM_SIGNAL_RESTORED',5,{},16000),
  ]
  const accepted = await request(visualPath+'/events',{events:observations})
  assert.deepEqual(accepted.upload_seqs.sort(),[1,2])
  for (const [seq,body,mime] of [[1,jpeg,'image/jpeg'],[2,wav,'audio/wav']]) {
    const path = visualPath+'/events/'+seq+'/evidence'
    const headers = {authorization:'Bearer '+token,'content-type':mime}
    assert.equal((await fetch(url+path,{method:'PUT',headers,body:Buffer.from('bad')})).status,422)
    assert.equal((await fetch(url+path,{method:'PUT',headers,body})).status,200)
    await request('/t'+path,undefined,404,2)
    const response = await fetch(url+'/t'+path)
    assert.equal(response.status,200)
    assert.deepEqual(Buffer.from(await response.arrayBuffer()),body)
  }
  assert.equal(objects.size,2)
  assert.deepEqual((await request(visualPath+'/events',{events:observations})).upload_seqs,[])
  assert.deepEqual((await request('/t'+visualPath+'/events')).events.slice(0,2).map(e=>e.evidence),['jpg','wav'])
  delete process.env.SUPABASE_URL
  delete process.env.SUPABASE_SECRET_KEY
  const currentScore = async () => (await request('/t/sessions?room_id=1')).sessions.find(s=>s.id===visual.session_id).risk_score
  const live = await currentScore()
  assert.deepEqual([live.provisional,live.total_score,live.level,live.queue],[true,110,2,'mandatory'])
  await request(visualPath+'/finish',{...finish,last_seq:5,ended_at_ms:Date.now()})
  const final = await currentScore()
  assert.deepEqual([final.provisional,final.total_score,final.level],[false,110,2])
  await db.query(`UPDATE tauri_sessions SET risk_score = risk_score || '{"total_score":60,"level":1,"ai":60,"ai_discount":40,"webcam_discount":10}'::jsonb WHERE id=$1`, [visual.session_id])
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
  const waitingPolicy = {...stored, allowed_origins:[]}
  assert.deepEqual(student.policy, waitingPolicy)
  token = student.token
  const studentPath = '/sessions/'+student.session_id
  const stalePolicy = () => db.query("UPDATE tauri_sessions SET policy = '{}' WHERE id = $1", [student.session_id])
  await stalePolicy()
  assert.deepEqual((await request(studentPath+'/policy')).policy, waitingPolicy)
  assert.deepEqual((await request(studentPath+'/heartbeat',{state:'JOINED'})).policy, waitingPolicy)
  await stalePolicy()
  const rejoined = await request('/sessions/join',identity)
  token = rejoined.token
  assert.equal(rejoined.session_id,student.session_id)
  assert.deepEqual(rejoined.policy, waitingPolicy)
  await request('/api/exam-rooms/'+created.id,input,409,1,'PUT')
  await request('/t/sessions/'+student.session_id+'/policy',{policy:{usb_guard:true}},403)
  const waiting = await request(studentPath+'/heartbeat',{state:'READY'})
  assert.equal(waiting.start, false)
  assert.ok(!waiting.exam_url)
  await request(studentPath+'/heartbeat',{state:'IN_PROGRESS'},409)
  const premature = eventChain(student)('EXAM_STARTED',1)
  await request(studentPath+'/events',{events:[premature]})
  const roomSessions = async () => (await request('/t/sessions?room_id='+created.id)).sessions
  assert.equal((await roomSessions())[0].started_at, null)
  await request('/api/exam-rooms/'+created.id+'/start',{},200,1,'PATCH')
  const allowed = await request(studentPath+'/heartbeat',{state:'READY'})
  assert.equal(allowed.start, true)
  assert.equal(allowed.exam_url, input.exam_url)
  await request(studentPath+'/heartbeat',{state:'IN_PROGRESS'})
  await db.query("UPDATE exam_rooms SET monitoring_policy = '{}' WHERE id = $1", [created.id])
  assert.deepEqual((await request(studentPath+'/heartbeat',{state:'IN_PROGRESS'})).policy, expected)
  const running = await request('/sessions/join',identity)
  assert.deepEqual(running.policy, expected)
  assert.equal(running.session_id,student.session_id)
  assert.equal((await request('/sessions/join',{...identity,student_id:'changed'},409)).error.code,'DEVICE_IN_USE')
  assert.equal((await request('/sessions/join',{...identity,device:{machine_id:'other'}},409)).error.code,'ACTIVE_ON_OTHER_DEVICE')
  const visitor = {...identity,student_id:'late',student_name:'Visitor',device:{machine_id:'machine-one'}}
  const shared = await request('/sessions/join',{...visitor,student_id:'shared'})
  assert.equal((await request('/sessions/join',visitor,409)).error.code,'DEVICE_IN_USE')
  token = shared.token
  await request('/sessions/'+shared.session_id+'/finish',{...finish,last_seq:0,reason:'cancelled'})
  const neighbour = await request('/sessions/join',{...visitor,student_id:'neighbour',device:{machine_id:'machine-two'}})
  const blocked = await request('/sessions/join',visitor)
  token = blocked.token
  const blockedPath = '/sessions/'+blocked.session_id
  assert.equal((await request(blockedPath+'/heartbeat',{state:'JOINED'})).start,false)
  await request('/t'+blockedPath+'/block',{},404,2)
  assert.equal((await request('/t'+blockedPath+'/block',{})).affected,1)
  const list = await roomSessions()
  const deviceLabel = id => list.find(s=>s.id===id).device_label
  assert.ok(deviceLabel(blocked.session_id))
  assert.ok(!list.some(s=>s.id===shared.session_id))
  assert.notEqual(deviceLabel(blocked.session_id),deviceLabel(neighbour.session_id))
  assert.ok(list.every(s=>!('machine_id' in s)))
  await request('/t'+blockedPath+'/start-exam',{},409)
  const denied = await request(blockedPath+'/heartbeat',{state:'READY'})
  assert.equal(denied.end,true)
  assert.equal(denied.start,false)
  assert.equal(denied.admission,'blocked')
  assert.ok(!denied.exam_url)
  await request(blockedPath+'/finish',{...finish,last_seq:0,reason:'cancelled'})
  assert.equal((await request('/sessions/join',{...visitor,student_id:'different',student_name:'Other'},403)).error.code,'BLOCKED')
  await request('/sessions/join',{...visitor,student_id:'new',device:{machine_id:'machine-three'}})
  token = neighbour.token
  assert.equal((await request('/sessions/'+neighbour.session_id+'/heartbeat',{state:'READY'})).start,true)
  const activePath = '/sessions/'+neighbour.session_id
  await request(activePath+'/heartbeat',{state:'IN_PROGRESS'})
  await request(activePath+'/events',{events:[eventChain(neighbour)('USB_DEVICE_ATTACHED',1)]})
  await request('/t'+activePath+'/block',{},404,2)
  await request('/t'+activePath+'/block',{})
  const stopped = await request(activePath+'/heartbeat',{state:'IN_PROGRESS'})
  assert.equal(stopped.end,true)
  assert.equal(stopped.admission,'blocked')
  assert.equal(stopped.start,false)
  await request('/sessions/join',{...visitor,student_id:'another',device:{machine_id:'machine-two'}},403)
  await request(activePath+'/finish',{...finish,last_seq:1,reason:'blocked'})
  const finishedRow = async () => (await request('/t/sessions?finished=true')).sessions.find(row=>row.id===neighbour.session_id)
  assert.equal((await finishedRow()).risk_score.provisional,false)
  assert.equal((await finishedRow()).admission,'blocked')
  await request('/t'+activePath+'/unblock',{})
  assert.equal((await finishedRow()).risk_score.total_score,40)
  assert.equal((await request('/t'+activePath+'/events')).events.length,1)
  assert.equal((await request('/sessions/join',{...visitor,student_id:'another',device:{machine_id:'machine-two'}},410)).error.code,'DEVICE_ATTEMPT_ENDED')
  token = running.token
  assert.equal((await request(studentPath+'/heartbeat',{state:'IN_PROGRESS'})).end,false)
  await request('/t'+blockedPath+'/unblock',{},404,2)
  await request('/t'+blockedPath+'/unblock',{})
  const retry = await request('/sessions/join',visitor)
  assert.notEqual(retry.session_id,blocked.session_id)
  assert.equal((await roomSessions()).find(s=>s.id===retry.session_id).admission,'approved')
  token = retry.token
  const retryPath = '/sessions/'+retry.session_id
  await request(retryPath+'/heartbeat',{state:'READY'})
  await request(retryPath+'/heartbeat',{state:'IN_PROGRESS'})
  await request('/t'+retryPath+'/block',{})
  await expireInactiveSessions(new Date(Date.now()+310000))
  assert.equal((await roomSessions()).find(s=>s.id===retry.session_id).state,'FINISHED')
  assert.equal((await request('/t'+retryPath+'/runs')).runs.length,1)
  await request('/sessions/join',visitor,403)
  await request('/sessions/join',{...visitor,code:'TEST'})
  await expireInactiveSessions()
  await expireInactiveSessions(new Date(Date.now()+310000))
  if (process.env.RISK_BROWSER) {
    await request('/api/exam-rooms/1/start',{},200,1,'PATCH')
    for (const windowSize of ['1440,980','1280,650','390,844']) {
      const queued = await request('/sessions/join',{...identity,code:'TEST',student_id:windowSize,student_name:'Browser',device:{machine_id:windowSize}})
      token = queued.token
      const queuedPath = '/sessions/'+queued.session_id
      assert.equal((await request(queuedPath+'/heartbeat',{state:'READY'})).start,true)
      await request(queuedPath+'/heartbeat',{state:'IN_PROGRESS'})
      const profile = await mkdtemp(join(tmpdir(),'proctor-ui-'))
      const {stdout} = await promisify(execFile)(process.env.RISK_BROWSER, [
        '--headless','--disable-gpu','--disable-background-networking','--no-first-run','--no-default-browser-check',
        '--user-data-dir='+profile,'--window-size='+windowSize,'--virtual-time-budget=10000','--dump-dom',url+'/',
      ], {windowsHide:true,timeout:30000,maxBuffer:2000000})
      assert.ok(!stdout.includes('data-overlap='), windowSize + ' ' + stdout.match(/data-overlap="[^"]*"/)?.[0])
      assert.ok(stdout.includes('data-history-sort="verified"') && stdout.includes('data-columns="verified"') && stdout.includes('data-admission="verified"'),
        windowSize + ' ' + stdout.replace(/<[^>]+>/g,' ').slice(-1800))
      assert.equal((await request('/t/sessions?room_id=1')).sessions.find(s=>s.id===queued.session_id).admission,'blocked')
      assert.equal((await request(queuedPath+'/heartbeat',{state:'IN_PROGRESS'})).end,true)
      await request(queuedPath+'/finish',{...finish,last_seq:0,reason:'blocked'})
      await request('/t/sessions/'+queued.session_id+'/unblock',{})
      for (const label of ['data-policy="verified"','data-rules="loaded"','data-overview="aggregate"','data-inline="verified"','data-closed="verified"','data-fits="true"','Đỏ · 70','Quy tắc giám sát','Ưu tiên rà soát','data-history="verified"','data-log="verified"']) {
        assert.ok(stdout.includes(label),windowSize + ' ' + label + ' missing in ' + stdout.replace(/<[^>]+>/g,' ').slice(-1800))
      }
      const latest = await db.query("SELECT monitoring_policy FROM exam_rooms WHERE subject_name = 'Browser policy' ORDER BY id DESC LIMIT 1")
      assert.deepEqual(latest.rows[0]?.monitoring_policy, {...legacy, webcam_enabled:false, integrity_check:false})
    }
  }
})

import test from 'node:test'
import assert from 'node:assert/strict'
import { normalizeConfig } from '../src/risk/rules.js'
import { score } from '../src/risk/score.js'

const session = {
  id: 'demo', started_at: 100000, ended_at: 6100000, last_seen: 6100000,
  policy: { enable_microphone: true }, state: 'FINISHED', last_seq: 0,
}
let seq = 0
const event = (type, ms = 0, payload = {}, epoch = 'A') => ({
  type, id: String(++seq), seq, ts: 500000 - ms, mono_ms: ms, hash_valid: true,
  payload: { ...payload, _clock: { epoch, ms } },
})
const run = (events, config, overrides) => score(events, { ...session, ...overrides }, normalizeConfig(config))
const audio = d => event('AUDIO_SPEECH_DETECTED', 0, { duration_ms: d, clip_id: 'c1' })
const webcam = (rule, ms = 0) => event('WEBCAM_DETECTED', ms, { rule, frames: 10, hits: 7, duration_ms: 3000 })
const ai = [webcam('webcam_phone'), webcam('webcam_multi_person'), webcam('webcam_book'), audio(6000)]
const prints = [event('PRINT_ATTEMPT'), event('PRINT_ATTEMPT', 3000)]
const usb = event('USB_DEVICE_ATTACHED')

test('head pose uses webcam evidence, room policy and per-rule caps', () => {
  const ids = ['webcam_head_turn', 'webcam_head_up', 'webcam_head_down']
  const events = ids.map((id, i) => webcam(id, i * 10000))
  assert.equal(run(events).total_score, 15)
  assert.equal(run(events, { rules: { webcam_head_up: { enabled: false } } }).total_score, 10)
  assert.equal(run(events, {}, { policy: { webcam_enabled: false } }).total_score, 0)
  assert.equal(run([0, 10000, 20000, 30000].map(ms => webcam(ids[0], ms))).total_score, 15)
  for (const [hits, duration_ms] of [[6, 3000], [10, 2999]]) {
    assert.equal(run([event('WEBCAM_DETECTED', 0, { rule: ids[0], frames: 10, hits, duration_ms })]).total_score, 0)
  }
})
const proc = event('process.blacklisted', 0, { process: 'one' })
const end = time => event('process.exited', time, { process: 'ONE' })

for (const [name, events, total, level, config, overrides] of [
  ['clean', [], 0, 0],
  ['exactly 5s', [audio(5000)], 30, 1],
  ['over 5s', [audio(5001)], 40, 1],
  ['weight 0.5 hard flag', [audio(3000)], 15, 1, {rules:{audio_speech:{weight:0.5}}}],
  ['zero and policy off', [usb, audio(4000)], 0, 0, {rules:{audio_speech:{weight:0}}}, {policy:{usb_guard:false}}],
  ['AI contributions add across signals', ai, 120, 2],
  ['phone and speech meet mandatory threshold', [webcam('webcam_phone'),audio(6000)], 70, 2],
  ['phone and short speech stay below threshold', [webcam('webcam_phone'),audio(4000)], 60, 1],
  ['uncapped webcam alone retains non-AI safeguard', ai.slice(0,3), 80, 1],
  ['disabled speech cannot corroborate phone', ai, 80, 1, {}, {policy:{enable_microphone:false}}],
  ['disabled phone cannot corroborate speech', ai, 90, 1, {rules:{webcam_phone:{enabled:false}}}],
  ['non AI threshold inclusive', [...ai.slice(0,3),...prints,event('session.locked',5000)], 110, 2],
  ['USB + speech', [usb,audio(3000)], 70, 2],
  ['resend', [usb,usb], 40, 1],
  ['unconfirmed USB notification', [usb,event('USB_DEVICE_ATTACHED',10000)], 40, 1],
  ['two attachments', [usb,event('USB_DEVICE_DETACHED',1000),event('USB_DEVICE_ATTACHED',10000)], 70, 2],
  ['59999ms', [proc,end(59999)], 50, 1],
  ['60s', [proc,end(60000)], 50, 2],
  ['300s', [proc,end(300000)], 50, 2],
  ['over 300s', [proc,end(300001)], 70, 2],
  ['two processes', [proc,event('process.blacklisted',1000,{process:'other'})], 70, 2],
  ['focus dedup', [event('app.focus.lost'),event('WEBVIEW_VISIBILITY_CHANGED',2000,{visible:false}),
    event('app.focus.gained',5000),event('WEBVIEW_VISIBILITY_CHANGED',5000,{visible:true})], 5, 0],
  ['4 groups', [event('PREFLIGHT_RESULT',0,{clock_skew_ms:60000}),event('app.focus.lost'),
    event('app.focus.gained',4000),event('MOUSE_LEFT_WINDOW',4000,{away_ms:2000}),event('clipboard.change',4000)],9,1],
  ['remote late', [event('REMOTE_SESSION_DETECTED')],70,2,{}, {finish_reason:'connection_timeout'}],
  ['wrong hash', [{...usb,hash_valid:false}],0,0],
  ['one clip with updates', [audio(3000), event('AUDIO_SPEECH_UPDATED',7000,{clip_id:'c1',duration_ms:7000})],40,1],
  ['clock restart', [proc,event('SESSION_ENDED',310000,{},'B')],50,1],
  ['screen shortcuts', [event('SHORTCUT_BLOCKED',0,{combo:'Win+PrintScreen'}),event('KEY_BLOCKED',0,{combo:'F12'})],16,0],
  ['capture off ignores old PrintScreen events but still counts Alt+Tab', [
    ...['PrintScreen','Alt+PrintScreen','Win+PrintScreen','Alt+Tab'].map(combo =>
      ({...event('SHORTCUT_BLOCKED',0,{combo}), source:'os'})),
  ],3,0,{}, {policy:{lock_keyboard:true,exclude_from_capture:false}}],
  ['capture off keeps the F12 browser rule', [
    event('SHORTCUT_BLOCKED',0,{combo:'Print Screen'}),event('KEY_BLOCKED',0,{combo:'F12'}),
  ],8,0,{}, {policy:{enforcement:{exclude_from_capture:false}}}],
  ['disabled system shortcuts retain WebView restrictions', [
    {...event('SHORTCUT_BLOCKED',0,{combo:'Alt+Tab'}),source:'os'},
    {...event('SHORTCUT_BLOCKED',0,{combo:'F12'}),source:'webview'},
  ],8,0,{}, {policy:{lock_keyboard:false}}],
  ['disabled clipboard and inactive monitors', [
    event('clipboard.change'), event('CLIPBOARD_BLOCKED'),
    ...['clipboard','display','process','webcam','audio'].map(monitor => event('MONITOR_FAILED',0,{monitor})),
  ],0,0,{}, {policy:{clear_clipboard:false,monitor_guard:false,block_processes:false,webcam_enabled:false,enable_microphone:false}}],
  ['nested disabled clipboard and system shortcuts', [
    event('clipboard.change'), {...event('SHORTCUT_BLOCKED',0,{combo:'Alt+Tab'}),source:'os'},
  ],0,0,{}, {policy:{enforcement:{block_shortcuts:false,block_clipboard_in_exam:false}}}],
  ['low webcam confidence ratio', [event('WEBCAM_DETECTED',0,{rule:'webcam_phone',frames:10,hits:6,duration_ms:3000})],0,0],
  ['nested policy', [usb,audio(3500)],0,0,{}, {policy:{navigation:{},monitoring:{devices:{usb:false},audio:{enabled:false}}}}],
  ['one process repeated', [proc,end(1000),event('process.blacklisted',10000,{process:'one'})],50,2],
  ['hard flag veto below minimum', [proc,end(60000)],25,1,{rules:{blocked_process:{weight:0.5}}}],
]) test(name, () => {
  const result = run(events, config, overrides)
  assert.deepEqual([result.total_score,result.level], [total,level])
  assert.deepEqual(result, run(events, config, overrides))
})

test('two phone episodes, speech and camera loss total 110 under new and previously frozen configs', () => {
  const signals = [
    webcam('webcam_phone'), audio(6000), webcam('webcam_phone',10000),
    event('WEBCAM_SIGNAL_LOST',15000), event('WEBCAM_SIGNAL_RESTORED',20000),
  ]
  const legacy = {...normalizeConfig(), webcam_group_cap:60, ai_group_cap:60}
  assert.deepEqual(normalizeConfig(legacy), normalizeConfig())
  for (const config of [normalizeConfig(),legacy]) {
    const result = score(signals,session,config)
    assert.deepEqual(result.contributions.map(c => [c.id,c.count,c.points]), [
      ['webcam_phone',2,60], ['audio_speech',1,40], ['webcam_signal_lost',1,10],
    ])
    assert.deepEqual([result.total_score,result.ai,result.non_ai,result.level,result.queue], [110,110,0,2,'mandatory'])
    assert.equal(result.webcam_discount + result.ai_discount,0)
    assert.equal(result.total_score,result.contributions.reduce((sum,c) => sum+c.points,0))
  }
})

test('coverage union, thresholds and routing', () => {
  const gaps = [{from:100000,to:1000000},{from:700000,to:1300000}]
  const quality = run([],{}, {risk_gaps:gaps}).data_quality
  assert.equal(quality.coverage,80)
  assert.equal(quality.label,'fair')
  const low = run([], {random_sample_rate:0}, {risk_gaps:[{from:100000,to:1360000}]})
  assert.deepEqual([low.level,low.queue,low.data_quality.coverage],[0,'technical',79])
  assert.equal(run([],{}, {risk_gaps:[{from:100000,to:400000}]}).data_quality.label,'good')
  assert.equal(run([],{random_sample_rate:1}).queue,'sample')
  assert.equal(run([],{}, {ended_at:session.started_at}).data_quality.label,'unknown')
})
test('reject invalid scoring policy', () => {
  for (const patch of [{thresholds:{review:10,mandatory:10}}, {min_non_ai_score_for_red:0},
    {rules:{usb:{weight:0.3}}}, {rules:{invalid:{}}}, {random_sample_rate:2}]) {
    assert.throws(() => normalizeConfig(patch))
  }
})

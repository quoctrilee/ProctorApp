import { createHash } from 'node:crypto'

export function storageEnabled() {
  return Boolean(process.env.SUPABASE_URL && process.env.SUPABASE_SECRET_KEY)
}

export function mediaFor(event) {
  const audio = event.type === 'AUDIO_SPEECH_DETECTED' && event.source === 'audio' &&
    event.payload.upload_evidence === true
  const image = event.type === 'WEBCAM_DETECTED' && event.source === 'app'
  if ((!audio && !image) || event.severity === 'info') return null
  const sha = audio ? event.payload.clip_sha256 : event.payload.image_sha256
  if (!/^[a-f0-9]{64}$/.test(sha)) return null
  return audio ? { sha, mime: 'audio/wav', ext: 'wav', policy: 'enable_microphone' }
    : { sha, mime: 'image/jpeg', ext: 'jpg', policy: 'webcam_enabled' }
}

export function validMedia(media, bytes) {
  if (!Buffer.isBuffer(bytes) || bytes.length > 1048576 ||
      createHash('sha256').update(bytes).digest('hex') !== media.sha) return false
  if (media.ext === 'jpg') return bytes.length >= 4 && bytes.readUInt16BE(0) === 0xffd8 &&
    bytes.readUInt16BE(bytes.length - 2) === 0xffd9
  return bytes.length > 44 && bytes.toString('ascii',0,4) === 'RIFF' &&
    bytes.toString('ascii',8,16) === 'WAVEfmt ' && bytes.readUInt16LE(20) === 1 &&
    bytes.readUInt16LE(22) === 1 && bytes.readUInt32LE(24) === 16000 && bytes.readUInt16LE(34) === 16
}

// Paths are generated from persisted session/event IDs. Never forward client paths or keys.
export async function storageObject(path, media, bytes) {
  const key = process.env.SUPABASE_SECRET_KEY
  const base = new URL(process.env.SUPABASE_URL)
  if (base.protocol !== 'https:' || !base.hostname.endsWith('.supabase.co')) throw new Error('Invalid project URL')
  const headers = { apikey: key }
  if (key.startsWith('eyJ')) headers.authorization = 'Bearer ' + key
  if (bytes) Object.assign(headers, { 'Content-Type': media.mime, 'x-upsert': 'true' })
  const url = base.origin + '/storage/v1/object/' + (bytes ? '' : 'authenticated/') + 'exam-evidence/' + path
  const response = await fetch(url, {
    method: bytes ? 'POST' : 'GET', headers, body: bytes, redirect: 'error', signal: AbortSignal.timeout(8000),
  })
  if (!response.ok) throw new Error('Storage HTTP ' + response.status)
  if (bytes) return response.body?.cancel()
  return Buffer.from(await response.arrayBuffer())
}

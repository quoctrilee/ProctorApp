import { useEffect, useRef, useState } from 'react'
import { ChevronDown, CircleCheck, TriangleAlert, Info } from 'lucide-react'
import api from '@/lib/axios'
import { Button } from '@/components/ui/button'
import type { Score } from './RiskScore'

const severity = { low: 'Thấp', medium: 'Trung bình', high: 'Cao', info: 'Thông tin', warning: 'Cảnh báo', critical: 'Nghiêm trọng' }
const names: Record<string,string> = {
  REMOTE_SESSION_DETECTED: 'Phát hiện phiên điều khiển từ xa',
  USB_DEVICE_ATTACHED: 'Cắm thiết bị USB', USB_DEVICE_DETACHED: 'Rút thiết bị USB',
  'monitor.added': 'Kết nối thêm màn hình', 'monitor.count': 'Số màn hình kết nối',
  'process.blacklisted': 'Phát hiện tiến trình bị cấm', 'process.active': 'Tiến trình cấm vẫn chạy',
  'process.exited': 'Tiến trình đã đóng', 'app.focus.lost': 'Rời cửa sổ thi', 'app.focus.gained': 'Quay lại cửa sổ thi',
  'clipboard.change': 'Thay đổi bộ nhớ tạm', 'power.suspend': 'Máy chuyển sang chế độ ngủ',
  'power.resume': 'Máy hoạt động trở lại', 'session.locked': 'Khóa máy', 'session.unlocked': 'Mở khóa máy',
  MONITOR_FAILED: 'Lỗi giám sát', SYSTEM_TIME_CHANGED: 'Thay đổi giờ hệ thống',
  AUDIO_SPEECH_DETECTED: 'Phát hiện tiếng nói', AUDIO_SPEECH_UPDATED: 'Cập nhật thời lượng tiếng nói',
  WEBCAM_DETECTED: 'Phát hiện qua webcam', WEBCAM_SIGNAL_LOST: 'Mất tín hiệu webcam',
  WEBCAM_SIGNAL_RESTORED: 'Webcam đã có tín hiệu', WEBVIEW_VISIBILITY_CHANGED: 'Thay đổi hiển thị trang thi',
  SHORTCUT_BLOCKED: 'Chặn phím tắt', KEY_BLOCKED: 'Chặn phím tắt', PRINT_ATTEMPT: 'Yêu cầu in',
  CLIPBOARD_BLOCKED: 'Chặn thao tác sao chép hoặc dán', NAVIGATION_BLOCKED: 'Chặn chuyển trang',
  WINDOW_OPEN_BLOCKED: 'Chặn mở cửa sổ mới', DOWNLOAD_BLOCKED: 'Chặn tải xuống',
  FILE_DROP_BLOCKED: 'Chặn thả tệp', MOUSE_LEFT_WINDOW: 'Chuột ra ngoài cửa sổ',
  INPUT_ANOMALY: 'Nhập liệu bất thường', PERMISSION_DENIED: 'Từ chối quyền truy cập',
  CONTEXT_MENU_BLOCKED: 'Chặn menu chuột phải', DRAG_START_BLOCKED: 'Chặn kéo nội dung',
  DROP_BLOCKED: 'Chặn thả nội dung', PREFLIGHT_RESULT: 'Kiểm tra trước khi thi',
  SESSION_ENDED: 'Kết thúc phiên thi', EXAM_STARTED: 'Bắt đầu làm bài', SESSION_RESUMED: 'Tiếp tục phiên thi',
  EXAM_PAGE_LOADED: 'Đã tải đề thi', WEBVIEW_NAVIGATED: 'Điều hướng trong trang thi',
}
const camera: Record<string,string> = {
  webcam_phone: 'Điện thoại', webcam_multi_person: 'Nhiều người', webcam_laptop: 'Laptop',
  webcam_book: 'Sách', webcam_no_person: 'Không có người',
  webcam_head_turn: 'Quay đầu', webcam_head_up: 'Ngẩng đầu', webcam_head_down: 'Cúi đầu',
}
interface SessionEvent {
  evidence?: 'jpg' | 'wav'
  id: string
  seq: number
  type: string
  severity: keyof typeof severity
  ts: number
  hash_valid: boolean
  payload: Record<string, unknown>
}
const date = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
const size = 10

function Evidence({ session, row }: { session: string; row: SessionEvent }) {
  const [url, setUrl] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState(false)
  const photo = row.evidence === 'jpg'
  const request = useRef<AbortController | null>(null)
  useEffect(() => () => { if (url) URL.revokeObjectURL(url) }, [url])
  useEffect(() => () => request.current?.abort(), [])
  async function open() {
    const controller = new AbortController()
    request.current = controller
    setLoading(true)
    setError(false)
    try {
      const result = await api.get<Blob>('/v1/teacher/sessions/' + session + '/events/' + row.seq + '/evidence',
        { responseType: 'blob', signal: controller.signal })
      if (!controller.signal.aborted) setUrl(URL.createObjectURL(result.data))
    } catch { setError(true) } finally { setLoading(false) }
  }
  return <div className="space-y-2">
    {url && (photo
      ? <img src={url} alt="Ảnh webcam lúc phát hiện cảnh báo" className="max-h-80 max-w-full rounded-md"/>
      : <audio controls src={url} className="max-w-full"/>)}
    <Button type="button" variant="outline" size="sm" disabled={loading}
      onClick={() => url ? setUrl('') : void open()}>
      {loading ? 'Đang tải…' : url ? 'Đóng bằng chứng' : photo ? 'Xem ảnh webcam' : 'Nghe đoạn ghi âm'}
    </Button>
    {error && <p role="alert">Chưa tải được bằng chứng. Hãy thử lại sau khi máy thi đồng bộ.</p>}
  </div>
}

function description(row: SessionEvent) {
  const p = row.payload
  if (row.type === 'WEBVIEW_VISIBILITY_CHANGED') return p.visible ? 'Trang thi hiển thị trở lại' : 'Trang thi bị ẩn'
  const label = names[row.type] ?? row.type
  const app = (p.to as {process?:unknown} | undefined)?.process
  const detail = [typeof p.rule === 'string' && camera[p.rule], p.combo, p.process, app, p.monitor]
    .filter(value => typeof value === 'string' && value.length)
  const ms = p.duration_ms ?? p.away_ms
  if (p.rule === 'webcam_head_turn') {
    if (p.direction === 'left') detail.push('Trái')
    if (p.direction === 'right') detail.push('Phải')
  }
  if (typeof ms === 'number') detail.push((ms/1000).toLocaleString('vi-VN',{maximumFractionDigits:2}) + ' giây')
  return [label,...detail].join(' · ')
}

function Timeline({ id, seq, filter }: { id: string; seq: number; filter: string }) {
  const alerts = filter === 'alerts'
  const type = filter.startsWith('event:') ? filter.slice(6) : undefined
  const [cursors, setCursors] = useState<number[]>([])
  const before = cursors.at(-1)
  const [events, setEvents] = useState<{before?: number; rows: SessionEvent[]}>()
  const [error, setError] = useState(false)
  const current = before ? 0 : seq

  useEffect(() => {
    const controller = new AbortController()
    api.get<{events: SessionEvent[]}>('/v1/teacher/sessions/' + id + '/events', {
      signal: controller.signal,
      params: { order:'recent', alerts, type, limit:size+1, before_seq:before },
    }).then(({data}) => {
      if (controller.signal.aborted) return
      setEvents({before, rows:data.events})
      setError(false)
    }).catch(() => { if (!controller.signal.aborted) setError(true) })
    return () => controller.abort()
  }, [id,current,before,alerts,type])

  if (error) return <p role="alert" className="text-rose-700">Không tải được nhật ký của thí sinh.</p>
  if (!events || events.before !== before) return <p role="status">Đang tải nhật ký…</p>
  const rows = events.rows
  if (!rows.length) return <div className="flex items-center gap-2 py-4 text-slate-600">
    <CircleCheck size={18} className="text-emerald-600"/>{alerts ? 'Chưa ghi nhận cảnh báo.' : 'Chưa có sự kiện.'}
  </div>
  return <>
    <ol className="divide-y divide-slate-100">
      {rows.slice(0,size).map(row => {
        const serious = ['high','critical'].includes(row.severity)
        const Icon = row.severity === 'info' ? Info : TriangleAlert
        const tone = serious ? 'text-rose-700 bg-rose-50' : row.severity === 'info' ? 'text-slate-600 bg-slate-100' : 'text-amber-800 bg-amber-50'
        return <li key={row.seq}>
          <details className="group">
            <summary className="flex cursor-pointer list-none flex-wrap items-center gap-2 py-3 [&::-webkit-details-marker]:hidden">
              <time className="text-xs tabular-nums text-slate-500" title={new Date(row.ts).toLocaleString('vi-VN')}>{Number.isFinite(new Date(row.ts).getTime()) ? date.format(row.ts) : '—'}</time>
              <span className={'inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs font-medium ' + tone}><Icon size={13}/>{severity[row.severity]}</span>
              <span className="order-last w-full min-w-0 break-words font-medium text-slate-800 sm:order-none sm:w-auto sm:flex-1">{description(row)}</span>
              {row.evidence && <span className="text-xs font-medium text-blue-700">{row.evidence === 'jpg' ? 'Ảnh' : 'Ghi âm'}</span>}
              {!row.hash_valid && <span className="text-rose-700">Sai mã kiểm tra</span>}
              <ChevronDown className="ml-auto size-4 text-slate-400 group-open:rotate-180"/>
            </summary>
            <div className="mb-3 space-y-2 rounded-lg bg-slate-50 p-3 text-xs text-slate-600">
              <p>#{row.seq} · {new Date(row.ts).toLocaleString('vi-VN')} · {row.type}</p>
              {row.evidence && <Evidence key={row.id} session={id} row={row}/>}
              {row.payload.evidence_status === 'stopped_at_red' && <p>Đã dừng lưu clip khi lên Đỏ.</p>}
              <pre className="max-h-48 overflow-auto whitespace-pre-wrap break-all">{JSON.stringify(row.payload,null,2)}</pre>
            </div>
          </details>
        </li>
      })}
    </ol>
    {(before || rows.length > size) && <div className="flex items-center gap-2 pt-2">
      <Button size="sm" variant="outline" disabled={!before} onClick={()=>setCursors(values=>values.slice(0,-1))}>Mới hơn</Button>
      <span>Trang {cursors.length+1}</span>
      <Button size="sm" variant="outline" disabled={rows.length<=size} onClick={()=>setCursors(values=>[...values,rows[size-1].seq])}>Cũ hơn</Button>
    </div>}
  </>
}

export default function ViolationLog({ id, seq, score }: {id:string; seq:number; score?:Score}) {
  const [filter, setFilter] = useState('alerts')
  const [groups, setGroups] = useState<{ type: string; count: number }[]>([])
  useEffect(() => {
    const controller = new AbortController()
    api.get('/v1/teacher/sessions/' + id + '/event-groups', { signal:controller.signal }).then(({data}) => {
      if (!controller.signal.aborted) setGroups(data.groups)
    }).catch(() => { /* The timeline remains usable without per-type counts. */ })
    return () => controller.abort()
  }, [id,seq])
  return <div className="grid min-w-0 items-start gap-5 xl:grid-cols-[minmax(220px,1fr)_2fr]">
    <section className="min-w-0 space-y-3">
      <h3 className="font-semibold">Tín hiệu tính điểm</h3>
      {score?.contributions.length ? <ul className="divide-y divide-slate-100 rounded-xl border border-slate-200 bg-white px-3">
        {score.contributions.map(c => <li key={c.id} className="flex items-center gap-2 py-2.5">
          <span className="min-w-0 flex-1">{c.label}</span>
          <span className="text-xs text-slate-500">{c.count} đợt</span>
          <span className="min-w-12 text-right font-semibold tabular-nums text-violet-800">{c.points} đ</span>
        </li>)}
      </ul> : <p className="text-slate-500">{score ? 'Chưa có tín hiệu tính điểm.' : 'Phiên chưa có điểm.'}</p>}
      {score && score.ai_discount + score.webcam_discount > 0 &&
        <p className="text-xs text-amber-800">Lần chấm cũ đã trừ {score.ai_discount + score.webcam_discount} điểm theo trần nhóm.</p>}
      {score && <p className="flex justify-between px-3 font-semibold tabular-nums">
        <span>Tổng điểm rà soát</span><span>{score.total_score} đ</span>
      </p>}
      {score?.reasons.map(reason=><p key={reason} className="text-xs leading-relaxed text-slate-600">{reason}</p>)}
      <p className="text-xs leading-relaxed text-slate-500">Các cảnh báo lặp lại có thể được gộp thành một đợt. Giám thị xác minh trước khi kết luận.</p>
    </section>
    <section className="min-w-0 rounded-xl border border-slate-200 bg-white px-4 py-3">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 pb-2">
        <h3 className="font-semibold">Nhật ký mới nhất</h3>
        <select aria-label="Loại sự kiện" className="max-w-full rounded-lg border bg-white p-1.5 text-xs text-slate-700"
          value={filter} onChange={e=>setFilter(e.target.value)}>
          <option value="alerts">Chỉ hiện cảnh báo</option>
          <option value="all">Tất cả sự kiện</option>
          <optgroup label="Theo loại sự kiện">
            {groups.map(group=><option key={group.type} value={'event:'+group.type}>
              {names[group.type] ?? group.type} ({group.count})
            </option>)}
          </optgroup>
        </select>
      </div>
      <Timeline key={filter} id={id} seq={seq} filter={filter}/>
    </section>
  </div>
}

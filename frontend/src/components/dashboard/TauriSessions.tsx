import { toast } from 'sonner'
import { useAuthStore } from '@/stores/useAuthStore'
import { RiskDetail, ScoreTag, type Score } from './RiskScore'
import { Fragment, useEffect, useState, useRef, type ReactNode } from 'react'
import { isAxiosError } from 'axios'
import { Button } from '@/components/ui/button'
import { ChevronDown, Users, Search } from 'lucide-react'
import ViolationLog from './ViolationLog'
import { Input } from '@/components/ui/input'
import { useTableColumns, type Column } from '@/components/ui/useTableColumns'
import api from '@/lib/axios'

const endpoint = '/v1/teacher/sessions'
const states = {
  JOINED: 'Đã tham gia', READY: 'Sẵn sàng', IN_PROGRESS: 'Đang thi',
  FINISHING: 'Đang kết thúc', FINISHED: 'Đã kết thúc',
}
type Severity = 'low' | 'medium' | 'high' | 'info' | 'warning' | 'critical'

interface Session {
  id: string
  code: string
  student_name: string
  student_id: string
  exam_title: string
  started_at?: string
  ended_at?: string
  admission: 'approved' | 'blocked'
  device_label?: string
  start_requested: boolean
  state: keyof typeof states
  connection_status: 'ONLINE' | 'OFFLINE'
  risk_score?: Score
  evidence_stopped_at?: string
  last_seq: number
  event_counts: Record<Severity, number>
}

function countAlerts(item: Session) {
  const counts = item.event_counts
  return (counts.low ?? 0) + (counts.medium ?? 0) + (counts.warning ?? 0) + (counts.high ?? 0) + (counts.critical ?? 0)
}

function errorMessage(error: unknown) {
  return (isAxiosError(error) && error.response?.data?.error?.message) ||
    'Không thể tải dữ liệu giám sát. Vui lòng thử lại.'
}

const levels = ['Xanh', 'Vàng', 'Đỏ']

function waiting(session: Session) {
  return session.admission !== 'blocked' && !session.started_at && !session.start_requested &&
    ['JOINED','READY'].includes(session.state)
}

const columns: Column<Session>[] = [
  { label: 'Thí sinh', value: s => s.student_name, className: 'xl:w-[19%] xl:pl-5!' },
  { label: 'Mã số', value: s => s.student_id, className: 'xl:w-[12%]' },
  { label: 'Trạng thái', value: s => states[s.state], options: Object.values(states), className: 'xl:w-[14%]' },
  { label: 'Thiết bị', value: s => s.device_label ?? null,
    text: s => [s.device_label, s.admission === 'blocked' ? 'Đã chặn' : ''].join(' '), className: 'xl:w-[14%]' },
  { label: 'Cảnh báo', value: countAlerts, className: 'xl:w-[12%]' },
  { label: 'Rà soát · Điểm', value: s => s.risk_score?.total_score ?? null,
    text: s => s.risk_score ? levels[s.risk_score.level] + ' ' + s.risk_score.total_score : 'Chưa chấm' },
]

const historyColumns: Column<Session>[] = [
  { label: 'Thí sinh', value: s => s.student_name, className: 'xl:w-[26%] xl:pl-5!' },
  { label: 'Phòng thi', value: s => s.exam_title, className: 'xl:w-[20%]' },
  { label: 'Cảnh báo', value: countAlerts, className: 'xl:w-[14%]' },
  { label: 'Rà soát · Điểm', value: s => s.risk_score?.total_score ?? null, className: 'xl:w-[20%]' },
  { label: 'Kết thúc', value: s => s.ended_at ? Date.parse(s.ended_at) : null },
]

function useDeviceAction(refresh: () => void) {
  const [busy, setBusy] = useState<string>()
  async function toggleBlock(item: Session) {
    const blocked = item.admission === 'blocked'
    const device = item.device_label ?? item.student_id
    if (!blocked && !window.confirm(
      'Chặn máy ' + device + ' của ' + item.student_name + ' trong phòng này?\n\n' +
      (item.started_at
        ? 'Phiên thi sẽ kết thúc khi máy nhận lệnh. Bỏ chặn sau đó cũng không cấp thêm lượt thi.'
        : 'Máy sẽ rời phòng chờ khi nhận lệnh và chỉ có thể đăng ký lại sau khi được bỏ chặn.')
    )) return
    setBusy(item.id)
    try {
      const action = blocked ? 'unblock' : 'block'
      await api.post(endpoint + '/' + item.id + '/' + action)
      toast.success((blocked ? 'Đã bỏ chặn máy ' : 'Đã chặn máy ') + device +
        (blocked && item.started_at ? '. Máy đã dùng lượt thi trong phòng này.' : ''))
    } catch (error) {
      toast.error(errorMessage(error))
    } finally {
      refresh()
      setBusy(undefined)
    }
  }

  return (item: Session) => {
    const blocked = item.admission === 'blocked'
    if (!blocked && (item.state === 'FINISHING' || item.state === 'FINISHED')) return null
    const label = blocked ? 'Bỏ chặn' : 'Chặn máy'
    return <Button type="button" variant="outline" disabled={!!busy}
      className={blocked ? '' : 'border-rose-300 bg-rose-50 font-semibold text-rose-800 hover:bg-rose-100 hover:text-rose-900'}
      aria-label={label + ' của ' + item.student_name} onClick={event => {
        event.stopPropagation()
        void toggleBlock(item)
      }}>{busy === item.id ? 'Đang xử lý…' : label}</Button>
  }
}

function SessionDetail({ session, refresh, deviceAction }: {
  session: Session; refresh: () => void; deviceAction: ReactNode
}) {
  const [tab, setTab] = useState('alerts')
  const [message, setMessage] = useState('')
  const [pending, setPending] = useState(false)
  const [feedback, setFeedback] = useState('')

  async function send(action: string, body?: object) {
    setPending(true)
    setFeedback('')
    try {
      await api.post(`${endpoint}/${session.id}/${action}`, body)
      setFeedback('Đã gửi yêu cầu.')
      if (action === 'message') setMessage('')
      refresh()
    } catch (error) {
      setFeedback(errorMessage(error))
    } finally {
      setPending(false)
    }
  }

  const finished = session.state === 'FINISHED'
  const ending = session.state === 'FINISHING' || session.admission === 'blocked'
  const online = session.connection_status === 'ONLINE'

  return (
    <div className="min-w-0 space-y-4 text-sm">
      <div role="group" aria-label="Chi tiết thí sinh" className="flex flex-wrap gap-2 border-b border-slate-200">
        {[
          ['alerts','Vi phạm và cảnh báo'],
          ['score','Điểm và rà soát'],
          ...(!finished ? [['actions','Quản lý phiên']] : []),
        ].map(([key,label]) => <button type="button" key={key} aria-pressed={tab === key}
          className="cursor-pointer border-b-2 border-transparent px-2 py-2 text-sm font-medium text-slate-600 hover:text-violet-700 aria-pressed:border-violet-600 aria-pressed:text-violet-800"
          onClick={()=>setTab(key)}>{label}</button>)}
      </div>
      {tab === 'alerts' && <>
        <ViolationLog id={session.id} seq={session.last_seq} score={session.risk_score}/>
        {session.evidence_stopped_at && <p className="text-xs">Đã yêu cầu dừng lưu clip từ {new Date(session.evidence_stopped_at).toLocaleString('vi-VN')}</p>}
      </>}
      <div hidden={tab !== 'score'}>
        {session.risk_score ? <RiskDetail sessionId={session.id} score={session.risk_score}/> : <p>Phiên chưa có điểm rà soát.</p>}
      </div>
      {tab === 'actions' && !finished && (
        <div className="flex flex-wrap gap-2">
          {!session.started_at && !session.start_requested && <Button disabled={pending || !online || session.state !== 'READY' || ending} onClick={() => void send('start-exam')}>
            Bắt đầu thi
          </Button>}
          <Button variant="destructive" disabled={pending || ending} onClick={() => {
            if (window.confirm(`Kết thúc phiên thi của ${session.student_name}?`)) void send('end')
          }}>
            Kết thúc phiên
          </Button>
          {deviceAction}
          <Input className="max-w-xs" aria-label="Nội dung thông báo" placeholder="Thông báo cho thí sinh"
            value={message} maxLength={1000} onChange={(event) => setMessage(event.target.value)} />
          <Button variant="outline" disabled={pending || ending || !message.trim()}
            onClick={() => void send('message', { text: message, level: 'message' })}>Gửi thông báo</Button>
          <Button variant="outline" disabled={pending || ending || !message.trim()}
            onClick={() => void send('message', { text: message, level: 'warn' })}>Gửi cảnh báo</Button>
        </div>
      )}

      {feedback && <p role="status" className="text-sm">{feedback}</p>}

    </div>
  )
}

export default function TauriSessions({ roomId, roomStatus, finished = false }: {
  roomId?: string; roomStatus?: 'pending' | 'active' | 'ended'; finished?: boolean
}) {
  const [sessions, setSessions] = useState<Session[]>([])
  const [selected, setSelected] = useState('')
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(true)
  const [revision, setRevision] = useState(0)
  const [search, setSearch] = useState('')
  const [queue, setQueue] = useState('')
  const [filter, setFilter] = useState('')
  const [quality, setQuality] = useState('')
  const [live, setLive] = useState(false)
  const [limit, setLimit] = useState(100)
  const prior = useRef(new Map<string, Score | undefined>())

  useEffect(() => {
    for (const row of sessions) {
      const old = prior.current.get(row.id)
      const score = row.risk_score
      if (prior.current.has(row.id) && score?.provisional && score.version > (old?.version ?? 0)) {
        if (score.level === 2 && old?.level !== 2) toast.error(row.student_name + ' · Cần rà soát bắt buộc')
        else if (score.hard_flags.some(id => !old?.hard_flags.includes(id))) {
          toast.warning(row.student_name + ' · Có cờ ưu tiên mới')
        }
      }
      prior.current.set(row.id, score)
    }
  }, [sessions])

  useEffect(() => {
    if (!roomId || finished) return
    const controller = new AbortController()
    let timer: ReturnType<typeof setTimeout>
    async function connect() {
      try {
        const token = useAuthStore.getState().accessToken
        const response = await fetch(api.defaults.baseURL + '/v1/teacher/rooms/' + roomId + '/stream', {
          headers: { Authorization: 'Bearer ' + token }, signal: controller.signal,
        })
        if (!response.ok || !response.body) throw new Error('stream unavailable')
        const reader = response.body.pipeThrough(new TextDecoderStream()).getReader()
        let buffer = ''
        setLive(true)
        while (!controller.signal.aborted) {
          const { value, done } = await reader.read()
          if (done) break
          const messages = (buffer + value).split('\n\n')
          buffer = messages.pop() ?? ''
          for (const message of messages) {
            if (!message.startsWith('data: ')) continue
            const rows = JSON.parse(message.slice(6)) as Pick<Session, 'id'|'risk_score'|'last_seq'|'evidence_stopped_at'>[]
            const updates = new Map(rows.map(row => [row.id, row]))
            setSessions(list => list.map(row => {
              const patch = updates.get(row.id)
              return patch?.risk_score && patch.risk_score.version > (row.risk_score?.version ?? 0)
                ? { ...row, ...patch, last_seq: Math.max(row.last_seq, patch.last_seq) } : row
            }))
          }
        }
      } catch {
        // The authenticated list request handles token renewal during fallback.
      } finally {
        if (!controller.signal.aborted) {
          setLive(false)
          timer = setTimeout(() => void connect(), 2500)
        }
      }
    }
    void connect()
    return () => { controller.abort(); clearTimeout(timer) }
  }, [roomId, finished])

  useEffect(() => {
    const controller = new AbortController()
    let timer: ReturnType<typeof setTimeout>
    async function load() {
      try {
        const { data } = await api.get<{ sessions: Session[] }>(endpoint, {
          signal: controller.signal, params: { room_id: roomId, finished: finished || undefined },
        })
        if (controller.signal.aborted) return
        setSessions(current => {
          const existing = new Map(current.map(item => [item.id, item]))
          return data.sessions.map(item => {
            const old = existing.get(item.id)
            return old?.risk_score && old.risk_score.version > (item.risk_score?.version ?? 0)
              ? { ...item, risk_score: old.risk_score, last_seq: Math.max(item.last_seq, old.last_seq),
                evidence_stopped_at: old.evidence_stopped_at } : item
          })
        })
        setError('')
      } catch (error) {
        if (!controller.signal.aborted) setError(errorMessage(error))
      } finally {
        if (!controller.signal.aborted) {
          setLoading(false)
          timer = setTimeout(() => void load(), 3000)
        }
      }
    }
    void load()
    return () => {
      controller.abort()
      clearTimeout(timer)
    }
  }, [revision, roomId, finished])


  const normalized = (value: string) => value.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replaceAll('đ','d')
  const term = normalized(search.trim())
  const ordered = [...sessions].sort((a,b) => Number(waiting(b)) - Number(waiting(a)) ||
    ((b.risk_score?.level ?? -1) - (a.risk_score?.level ?? -1)) ||
    ((b.risk_score?.total_score ?? 0) - (a.risk_score?.total_score ?? 0)))
  const filtered = finished ? ordered.filter(item => {
    const score = item.risk_score
    return (!term || normalized([item.student_name,item.student_id,item.code,item.exam_title].join(' ')).includes(term)) &&
      (!filter || String(score?.level) === filter) &&
      (!queue || score?.queue === queue || (queue === 'alerts' && countAlerts(item) > 0)) &&
      (!quality || score?.data_quality.label === quality)
  }) : ordered
  const table = useTableColumns(filtered, finished ? historyColumns : columns, { filterable: !finished })
  const { rows } = table
  const visible = rows.slice(0,limit)
  const refresh = () => setRevision(n => n+1)
  const showActions = !finished && roomStatus !== 'ended'
  const deviceActionFor = useDeviceAction(refresh)
  const selectClass = 'h-9 max-w-full rounded-lg border border-slate-200 bg-white px-2 text-sm text-slate-700'
  const levels = [
    {key:'',label:'Tất cả',color:'bg-violet-600', count:sessions.length},
    {key:'2',label:'Đỏ',color:'bg-rose-500',count:sessions.filter(s=>s.risk_score?.level===2).length},
    {key:'1',label:'Vàng',color:'bg-amber-400',count:sessions.filter(s=>s.risk_score?.level===1).length},
    {key:'0',label:'Xanh',color:'bg-emerald-500',count:sessions.filter(s=>s.risk_score?.level===0).length},
  ]

  return <div className="min-w-0 space-y-4">
    <section className="min-w-0 overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-sm">
      <div className="space-y-4 p-4 sm:p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="flex items-center gap-2 text-lg font-semibold"><Users className="size-5 text-violet-600"/>
            {finished ? 'Lịch sử thi' : 'Danh sách thí sinh'}
            <span className="rounded-md bg-slate-100 px-2 py-0.5 text-xs font-medium tabular-nums">{rows.length}</span>
          </h2>
          {roomId && <span role="status" className="flex items-center gap-2 text-xs text-slate-500">
            <span className={'size-2 rounded-full '+(live?'bg-emerald-500':'bg-amber-400')}/>
            {live ? 'Điểm trực tiếp' : 'Cập nhật mỗi 3 giây'}
          </span>}
        </div>
        {finished && <>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div role="group" aria-label="Lọc theo mức rà soát" className="flex flex-wrap gap-1">
            {levels.map(item => <button key={item.key} type="button" aria-pressed={filter===item.key}
              className="flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-2 text-sm font-medium text-slate-600 hover:bg-slate-50 aria-pressed:bg-violet-50 aria-pressed:text-violet-800 sm:px-3"
              onClick={()=>setFilter(item.key === filter ? '' : item.key)}>
              {item.key && <i className={'size-2 rounded-full '+item.color}/>}{item.label}
              <span className="text-xs tabular-nums opacity-80">{item.count}</span>
            </button>)}
          </div>
          <label className="flex h-9 w-full min-w-0 items-center gap-2 rounded-lg border border-slate-200 px-3 focus-within:ring-2 focus-within:ring-violet-200 sm:w-72">
            <Search className="size-4 shrink-0 text-slate-400"/>
            <input value={search} onChange={e=>setSearch(e.target.value)} type="search" aria-label="Tìm thí sinh" className="min-w-0 flex-1 text-sm outline-none"
              placeholder="Tên, mã thí sinh hoặc phòng"/>
          </label>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <select className={selectClass} aria-label="Hàng đợi rà soát" value={queue} onChange={e=>setQueue(e.target.value)}>
            <option value="">Mọi hàng đợi</option>
            <option value="alerts">Có cảnh báo</option>
            <option value="sample">Lấy mẫu ngẫu nhiên</option>
            <option value="technical">Kiểm tra dữ liệu</option>
          </select>
          <select className={selectClass} aria-label="Chất lượng dữ liệu" value={quality} onChange={e=>setQuality(e.target.value)}>
            <option value="">Mọi chất lượng dữ liệu</option><option value="good">Tốt</option>
            <option value="fair">Trung bình</option><option value="poor">Kém</option><option value="unknown">Chưa xác định</option>
          </select>
          {(term || filter || queue || quality) && <Button size="sm" variant="ghost" onClick={()=>{
            setSearch(''); setFilter(''); setQueue(''); setQuality('')
          }}>Xóa bộ lọc</Button>}
          <span className="text-xs text-slate-500 xl:ml-auto">Bấm tên thí sinh để xem vi phạm</span>
        </div>
        </>}
        {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
      </div>
      {loading && <p className="p-5 text-sm" role="status">Đang tải danh sách…</p>}
      {!loading && !error && !rows.length && <p className="border-t px-4 py-12 text-center text-sm text-slate-500">
        {sessions.length ? 'Không tìm thấy thí sinh phù hợp.' : finished ? 'Chưa có phiên thi đã kết thúc.' : 'Chưa có thí sinh tham gia phòng thi.'}
      </p>}
      {!!(finished ? visible.length : sessions.length) && <table className="block w-full text-left text-sm xl:table xl:table-fixed">
        <thead className="block border-y border-slate-200 bg-slate-50 text-xs text-slate-600 xl:table-header-group">
          <tr className="flex flex-wrap px-2 xl:table-row [&>th]:px-2 [&>th]:py-2 [&>th]:font-medium">
            {table.headers}
            {showActions && <th scope="col" className="hidden text-center xl:table-cell xl:w-32">Thao tác</th>}
          </tr>
        </thead>
        <tbody className="block xl:table-row-group">
          {visible.map(item => {
            const expanded = selected === item.id
            const serious = (item.event_counts.critical ?? 0) + (item.event_counts.high ?? 0)
            const alerts = countAlerts(item)
            const toggle = () => setSelected(expanded ? '' : item.id)
            const online = item.connection_status === 'ONLINE'
            const deviceAction = showActions ? deviceActionFor(item) : null
            return <Fragment key={item.id}>
              <tr onClick={toggle} className={'grid cursor-pointer grid-cols-2 items-center gap-3 border-t border-slate-100 p-4 transition-colors xl:table-row xl:p-0 xl:[&>td]:px-2 xl:[&>td]:py-4 '+
                (expanded ? 'bg-violet-50' : 'hover:bg-slate-50')}>
                <th scope="row" className={'min-w-0 pr-2 font-normal xl:py-4 xl:pl-5 ' + (deviceAction ? '' : 'col-span-2')}>
                  <button type="button" className="flex w-full cursor-pointer items-center gap-2 text-left font-semibold hover:text-violet-700"
                    aria-label={'Nhật ký của ' + item.student_name} aria-expanded={expanded} aria-controls={expanded ? 'detail-'+item.id : undefined}>
                    <ChevronDown className={'size-4 shrink-0 transition-transform '+(expanded ? 'text-violet-700':'-rotate-90 text-slate-400')}/>
                    <span className="min-w-0 break-words">
                      <span className={expanded ? 'text-violet-800':''}>{item.student_name}</span>
                      {finished && <span className="mt-0.5 block text-xs font-normal text-slate-500">{item.student_id}</span>}
                      {finished && item.admission === 'blocked' && <span className="block text-xs text-rose-700">Đã chặn máy</span>}
                    </span>
                  </button>
                </th>
                {!finished && <td className="break-words text-slate-600"><span className="xl:hidden">Mã số · </span>{item.student_id}</td>}
                <td className="break-words">
                  {finished ? <>{item.exam_title}<span className="block text-xs text-slate-500">{item.code}</span></> :
                    <>{states[item.state]}{item.state !== 'FINISHED' && <span className="mt-0.5 flex items-center gap-1.5 text-xs text-slate-500">
                      <span className={'size-1.5 rounded-full '+(online ? 'bg-emerald-500':'bg-slate-400')}/>{online ? 'Trực tuyến':'Ngoại tuyến'}
                    </span>}</>}
                </td>
                {!finished && <td className="text-xs text-slate-600">
                  <span className="xl:hidden">Thiết bị · </span><span className="font-mono">{item.device_label ?? '—'}</span>
                  {item.admission === 'blocked' && <span className="block font-medium text-rose-700">Đã chặn</span>}
                </td>}
                <td className="tabular-nums xl:text-center">
                  <span className={'font-semibold '+(alerts ? 'text-amber-800':'text-slate-400')}>{alerts}</span>
                  <span className="text-xs xl:hidden"> cảnh báo</span>
                  {!!serious && <span className="block text-xs font-medium text-rose-700">{serious} nghiêm trọng</span>}
                </td>
                <td className={finished ? '' : 'col-span-2'}><ScoreTag score={item.risk_score}/></td>
                {finished && <td className="pr-4 text-xs text-slate-600">
                  {item.ended_at ? new Date(item.ended_at).toLocaleString('vi-VN') : '—'}
                </td>}
                {showActions && <td className={'text-right xl:table-cell xl:text-center ' + (deviceAction ? 'col-start-2 row-start-1' : 'hidden')}>
                  {deviceAction}
                </td>}
              </tr>
              {expanded && <tr id={'detail-'+item.id} className="block xl:table-row">
                <td colSpan={table.headers.length + Number(showActions)} className="block border-y border-violet-100 bg-slate-50/80 p-3 sm:p-5 xl:table-cell">
                  <SessionDetail session={item} refresh={refresh} deviceAction={deviceAction}/>
                </td>
              </tr>}
            </Fragment>
          })}
        </tbody>
      </table>}
      {limit < rows.length && <Button variant="outline" className="m-4" onClick={() => setLimit(limit + 100)}>Xem thêm phiên</Button>}
    </section>
  </div>
}

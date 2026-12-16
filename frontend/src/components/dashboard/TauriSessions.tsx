import { toast } from 'sonner'
import { useAuthStore } from '@/stores/useAuthStore'
import { Quality, RiskDetail, ScoreTag, type Score } from './RiskScore'
import RiskSettings from './RiskSettings'
import { Fragment, useEffect, useState, useRef } from 'react'
import { isAxiosError } from 'axios'
import { Button } from '@/components/ui/button'
import { ChevronDown, Users, Search } from 'lucide-react'
import ViolationLog from './ViolationLog'
import { Input } from '@/components/ui/input'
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

function SessionDetail({ session, refresh }: { session: Session; refresh: () => void }) {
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
  const ending = session.state === 'FINISHING'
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
          <Button disabled={pending || !online || session.state !== 'READY'} onClick={() => void send('start-exam')}>
            Bắt đầu thi
          </Button>
          <Button variant="destructive" disabled={pending || ending} onClick={() => {
            if (window.confirm(`Kết thúc phiên thi của ${session.student_name}?`)) void send('end')
          }}>
            Kết thúc phiên
          </Button>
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

export default function TauriSessions({ roomId, finished = false }: { roomId?: string; finished?: boolean }) {
  const [sessions, setSessions] = useState<Session[]>([])
  const [selected, setSelected] = useState('')
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(true)
  const [revision, setRevision] = useState(0)
  const [search, setSearch] = useState('')
  const [queue, setQueue] = useState('')
  const [filter, setFilter] = useState('')
  const [quality, setQuality] = useState('')
  const [state, setState] = useState('')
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
  const rows = sessions.filter(item => {
    const score = item.risk_score
    return (!term || normalized(item.student_name + ' ' + item.student_id + (finished ? ' ' + item.code + ' ' + item.exam_title : '')).includes(term)) &&
      (!filter || String(score?.level) === filter) &&
      (!queue || score?.queue === queue || (queue === 'alerts' && countAlerts(item) > 0)) &&
      (!quality || score?.data_quality.label === quality) && (!state || state === item.state)
  }).sort((a,b) => ((b.risk_score?.level ?? -1) - (a.risk_score?.level ?? -1)) ||
    ((b.risk_score?.total_score ?? 0) - (a.risk_score?.total_score ?? 0)))
  const visible = rows.slice(0,limit)
  const session = visible.find(item => item.id === selected)
  const completed = session?.state === 'FINISHED' && session.started_at ? selected : ''
  const refresh = () => setRevision(n => n+1)
  const selectClass = 'h-9 max-w-full rounded-lg border border-slate-200 bg-white px-2 text-sm text-slate-700'
  const levels = [
    {key:'',label:'Tất cả',color:'bg-violet-600', count:sessions.length},
    {key:'2',label:'Đỏ',color:'bg-rose-500',count:sessions.filter(s=>s.risk_score?.level===2).length},
    {key:'1',label:'Vàng',color:'bg-amber-400',count:sessions.filter(s=>s.risk_score?.level===1).length},
    {key:'0',label:'Xanh',color:'bg-emerald-500',count:sessions.filter(s=>s.risk_score?.level===0).length},
  ]

  return <div className="min-w-0 space-y-4">
    {roomId && sessions.some(item => item.state === 'FINISHED' && !!item.started_at) && <div className="rounded-lg bg-white">
      <RiskSettings key={completed} roomId={roomId} selected={completed}
        refresh={refresh}/>
    </div>}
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
              placeholder={finished ? 'Tên, mã thí sinh hoặc phòng' : 'Tìm tên hoặc mã thí sinh'}/>
          </label>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <select className={selectClass} aria-label="Hàng đợi rà soát" value={queue} onChange={e=>setQueue(e.target.value)}>
            <option value="">Mọi hàng đợi</option>
            <option value="alerts">Có cảnh báo</option>
            <option value="sample">Lấy mẫu ngẫu nhiên</option>
            <option value="technical">Kiểm tra dữ liệu</option>
          </select>
          {!finished && <select className={selectClass} aria-label="Trạng thái thi" value={state} onChange={e=>setState(e.target.value)}>
            <option value="">Mọi trạng thái</option>
            {Object.entries(states).map(([key,label])=><option key={key} value={key}>{label}</option>)}
          </select>}
          <select className={selectClass} aria-label="Chất lượng dữ liệu" value={quality} onChange={e=>setQuality(e.target.value)}>
            <option value="">Mọi chất lượng dữ liệu</option><option value="good">Tốt</option>
            <option value="fair">Trung bình</option><option value="poor">Kém</option><option value="unknown">Chưa xác định</option>
          </select>
          {(term || filter || queue || state || quality) && <Button size="sm" variant="ghost" onClick={()=>{
            setSearch(''); setFilter(''); setQueue(''); setState(''); setQuality('')
          }}>Xóa bộ lọc</Button>}
          <span className="text-xs text-slate-500 xl:ml-auto">Bấm tên thí sinh để xem vi phạm</span>
        </div>
        {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
      </div>
      {loading && <p className="p-5 text-sm" role="status">Đang tải danh sách…</p>}
      {!loading && !error && !rows.length && <p className="border-t px-4 py-12 text-center text-sm text-slate-500">
        {sessions.length ? 'Không tìm thấy thí sinh phù hợp.' : finished ? 'Chưa có phiên thi đã kết thúc.' : 'Chưa có thí sinh tham gia phòng thi.'}
      </p>}
      {!!visible.length && <table className="block w-full text-left text-sm lg:table lg:table-fixed">
        <thead className="hidden border-y border-slate-200 bg-slate-50 text-xs text-slate-600 lg:table-header-group">
          <tr className="[&>th]:px-2 [&>th]:py-3 [&>th]:font-medium">
            <th className="w-[28%] pl-5!" scope="col">Thí sinh</th>
            <th className="w-[18%]" scope="col">{finished ? 'Phòng thi' : 'Trạng thái'}</th>
            <th className="w-[15%] text-center" scope="col">Cảnh báo</th>
            <th className="w-[21%]" scope="col">Rà soát · Điểm</th>
            <th scope="col">{finished ? 'Kết thúc' : 'Dữ liệu'}</th>
          </tr>
        </thead>
        <tbody className="block lg:table-row-group">
          {visible.map(item => {
            const expanded = selected === item.id
            const serious = (item.event_counts.critical ?? 0) + (item.event_counts.high ?? 0)
            const alerts = countAlerts(item)
            const toggle = () => setSelected(expanded ? '' : item.id)
            const online = item.connection_status === 'ONLINE'
            return <Fragment key={item.id}>
              <tr onClick={toggle} className={'grid cursor-pointer grid-cols-2 items-center gap-3 border-t border-slate-100 p-4 transition-colors lg:table-row lg:p-0 lg:[&>td]:px-2 lg:[&>td]:py-4 '+
                (expanded ? 'bg-violet-50' : 'hover:bg-slate-50')}>
                <th scope="row" className="col-span-2 pr-2 font-normal lg:py-4 lg:pl-5">
                  <button type="button" className="flex w-full cursor-pointer items-center gap-2 text-left font-semibold hover:text-violet-700"
                    aria-label={'Nhật ký của ' + item.student_name} aria-expanded={expanded} aria-controls={expanded ? 'detail-'+item.id : undefined}>
                    <ChevronDown className={'size-4 shrink-0 transition-transform '+(expanded ? 'text-violet-700':'-rotate-90 text-slate-400')}/>
                    <span className="min-w-0 break-words">
                      <span className={expanded ? 'text-violet-800':''}>{item.student_name}</span>
                      <span className="mt-0.5 block text-xs font-normal text-slate-500">{item.student_id}</span>
                    </span>
                  </button>
                </th>
                <td className="break-words">
                  {finished ? <>{item.exam_title}<span className="block text-xs text-slate-500">{item.code}</span></> :
                    <>{states[item.state]}{item.state !== 'FINISHED' && <span className="mt-0.5 flex items-center gap-1.5 text-xs text-slate-500">
                      <span className={'size-1.5 rounded-full '+(online ? 'bg-emerald-500':'bg-slate-400')}/>{online ? 'Trực tuyến':'Ngoại tuyến'}
                    </span>}</>}
                </td>
                <td className="tabular-nums lg:text-center">
                  <span className={'font-semibold '+(alerts ? 'text-amber-800':'text-slate-400')}>{alerts}</span>
                  <span className="text-xs lg:hidden"> cảnh báo</span>
                  {!!serious && <span className="block text-xs font-medium text-rose-700">{serious} nghiêm trọng</span>}
                </td>
                <td><ScoreTag score={item.risk_score}/></td>
                <td className="pr-4 text-xs text-slate-600">{finished
                  ? (item.ended_at ? new Date(item.ended_at).toLocaleString('vi-VN') : '—')
                  : <><span className="lg:hidden">Dữ liệu · </span><Quality score={item.risk_score}/></>}</td>
              </tr>
              {expanded && <tr id={'detail-'+item.id} className="block lg:table-row">
                <td colSpan={5} className="block border-y border-violet-100 bg-slate-50/80 p-3 sm:p-5 lg:table-cell">
                  <SessionDetail session={item} refresh={refresh}/>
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

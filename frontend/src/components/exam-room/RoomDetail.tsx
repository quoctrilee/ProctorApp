import MonitoringPolicy from '@/components/dashboard/MonitoringPolicy'
import { isRoomPolicy, type Policy } from '@/components/dashboard/monitoringRules'
import { useEffect, useState } from 'react'
import { Link, useParams } from 'react-router'
import { isAxiosError } from 'axios'
import { Button } from '@/components/ui/button'
import { ArrowLeft, Copy, Play, Square, Pencil, ExternalLink } from 'lucide-react'
import { toast } from 'sonner'
import CreateExamRoomDialog from '@/components/dashboard/CreateExamRoomDialog'
import TauriSessions from '@/components/dashboard/TauriSessions'
import api from '@/lib/axios'

interface Room {
  monitoring_policy: Policy
  id: number
  subject_name: string
  code: string
  exam_url: string | null
  status: 'pending' | 'active' | 'ended'
}

const labels = { pending: 'Chờ bắt đầu', active: 'Đang diễn ra', ended: 'Đã kết thúc' }

export default function RoomDetail() {
  const { id } = useParams()
  const [room, setRoom] = useState<Room>()
  const [editing, setEditing] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const [revision, setRevision] = useState(0)
  useEffect(() => {
    const controller = new AbortController()
    const { signal } = controller
    api.get<{ room: Room }>(`/exam-rooms/${id}`, { signal }).then(({ data }) => {
      if (signal.aborted) return
      setRoom(data.room)
      setError('')
    }).catch(() => {
      if (!signal.aborted) setError('Không thể tải thông tin phòng thi.')
    })
    return () => controller.abort()
  }, [id, revision])

  async function change(action: 'start' | 'end') {
    if (action === 'end' && !window.confirm('Kết thúc phòng và gửi lệnh kết thúc đến các phiên Tauri?')) return
    setBusy(true)
    try {
      const { data } = await api.patch<{ room: Room }>(`/exam-rooms/${id}/${action}`)
      setRoom(data.room)
      setError('')
    } catch (error) {
      setError(isAxiosError(error) && error.response?.data?.message || 'Không thể cập nhật phòng thi.')
    } finally {
      setBusy(false)
    }
  }

  const hasPolicy = isRoomPolicy(room?.monitoring_policy)
  return (
    <div className="space-y-4">
      <Link to="/rooms" className="inline-flex items-center gap-2 text-sm font-medium text-violet-700 hover:underline"><ArrowLeft size={16}/>Phòng thi</Link>
      {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
      {!room && !error && <p>Đang tải phòng thi…</p>}
      {room && <>
        <header className="flex flex-wrap items-center justify-between gap-4 pb-2">
          <div className="min-w-0 space-y-2">
            <div className="flex flex-wrap items-center gap-3">
              <h1 className="break-words text-2xl font-bold tracking-tight">{room.subject_name}</h1>
              <span className={'rounded-full px-2.5 py-1 text-xs font-medium ' + (room.status === 'active' ? 'bg-emerald-100 text-emerald-800' : 'bg-slate-200 text-slate-700')}>{labels[room.status]}</span>
            </div>
            <div className="flex flex-wrap items-center gap-4 text-sm text-slate-600">
              <button className="flex items-center gap-2 hover:text-violet-700" aria-label={'Sao chép mã phòng ' + room.code}
                onClick={async () => {
                  try { await navigator.clipboard.writeText(room.code); toast.success('Đã sao chép mã phòng') }
                  catch { toast.error('Không thể sao chép mã phòng') }
                }}>Mã phòng <b className="font-mono">{room.code}</b><Copy size={14}/></button>
              {room.exam_url && /^https?:\/\//i.test(room.exam_url)
                ? <a className="flex items-center gap-1 hover:underline" href={room.exam_url} target="_blank" rel="noopener noreferrer">Mở đề thi <ExternalLink size={14}/></a>
                : <span>Cần bổ sung đường dẫn đề thi</span>}
            </div>
          </div>
          <div className="flex flex-wrap gap-2">
            {room.status === 'pending' && <>
              <Button variant="outline" disabled={busy || !hasPolicy} onClick={() => setEditing(true)}><Pencil/>Sửa phòng</Button>
              <Button disabled={busy || !hasPolicy || !room.exam_url} onClick={() => void change('start')}><Play/>Bắt đầu phòng</Button>
            </>}
            {room.status !== 'ended' && <Button disabled={busy} variant="outline" className="border-rose-200 text-rose-700 hover:bg-rose-50"
              onClick={() => void change('end')}><Square/>Kết thúc phòng</Button>}
          </div>
        </header>
        <details className="rounded-xl border border-slate-200 bg-white p-4">
          <summary className="cursor-pointer text-sm font-semibold">Quy tắc giám sát</summary>
          <div className="mt-4">{hasPolicy ? <MonitoringPolicy value={room.monitoring_policy}/> :
            <div role="alert" className="flex flex-wrap items-center justify-between gap-3 text-sm text-amber-800">
              <p>Máy chủ chưa trả đủ quy tắc phòng. Hãy kiểm tra phiên bản backend và tải lại.</p>
              <Button variant="outline" onClick={() => setRevision(value => value + 1)}>Tải lại quy tắc</Button>
            </div>}
          </div>
        </details>
        <TauriSessions key={room.id + room.status} roomId={String(room.id)} />
        {editing && <CreateExamRoomDialog open room={room} onClose={() => setEditing(false)} onCreated={() => setRevision(value => value + 1)} />}
      </>}
    </div>
  )
}

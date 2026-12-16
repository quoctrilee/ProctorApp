import { useEffect, useState } from 'react'
import { Link } from 'react-router'
import { ArrowUpRight, Plus, Play, Search, Square, Trash2, Users } from 'lucide-react'
import { toast } from 'sonner'
import { isAxiosError } from 'axios'
import { Button } from '@/components/ui/button'
import CreateExamRoomDialog from '@/components/dashboard/CreateExamRoomDialog'
import api from '@/lib/axios'

const statuses = {
  pending: ['Chờ bắt đầu','bg-amber-50 text-amber-800'],
  active: ['Đang diễn ra','bg-emerald-50 text-emerald-800'],
  ended: ['Đã kết thúc','bg-slate-100 text-slate-600'],
}
interface Room {
  id: number
  code: string
  subject_name: string
  exam_url: string | null
  status: keyof typeof statuses
  participants: number
  flagged: number
  createdAt: string
}

export default function RoomsPage() {
  const [rooms, setRooms] = useState<Room[]>()
  const [dialog, setDialog] = useState(false)
  const [revision, setRevision] = useState(0)
  const [search, setSearch] = useState('')
  const [status, setStatus] = useState('')
  const [busy, setBusy] = useState<number>()
  const [error, setError] = useState(false)
  const refresh = () => setRevision(n => n+1)

  useEffect(() => {
    const controller = new AbortController()
    const { signal } = controller
    let timer: ReturnType<typeof setTimeout>
    async function load() {
      try {
        const { data } = await api.get<{rooms: Room[]}>('/exam-rooms', { signal })
        if (signal.aborted) return
        setRooms(data.rooms)
        setError(false)
      } catch {
        if (!signal.aborted) setError(true)
      } finally {
        if (!signal.aborted) timer = setTimeout(load, 15000)
      }
    }
    void load()
    return () => { controller.abort(); clearTimeout(timer) }
  }, [revision])

  async function change(room: Room, action: 'start' | 'end' | 'delete') {
    if (action === 'delete' && !confirm('Xóa phòng ' + room.code + ' cùng toàn bộ nhật ký và kết quả rà soát?')) return
    if (action === 'end' && !confirm('Kết thúc phòng ' + room.code + ' và thông báo cho thí sinh?')) return
    setBusy(room.id)
    const url = '/exam-rooms/' + room.id
    try {
      if (action === 'delete') await api.delete(url)
      else await api.patch(url + '/' + action)
      toast.success({start:'Đã bắt đầu phòng thi', end:'Đã kết thúc phòng thi', delete:'Đã xóa phòng thi'}[action])
      refresh()
    } catch (err) {
      toast.error(isAxiosError(err) && err.response?.data?.message || 'Không cập nhật được phòng thi.')
    } finally { setBusy(undefined) }
  }

  const filtered = rooms?.filter(room => (!status || status === room.status) &&
    (room.subject_name + ' ' + room.code).toLocaleLowerCase('vi').includes(search.trim().toLocaleLowerCase('vi')))
  return <section className="space-y-5">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h1 className="text-2xl font-bold tracking-tight">Phòng thi</h1>
      <Button size="lg" onClick={() => setDialog(true)}><Plus/>Tạo phòng thi</Button>
    </div>
    <div className="flex flex-wrap items-center gap-3">
      <label className="flex h-10 min-w-0 flex-1 items-center gap-2 rounded-xl border bg-white px-3 text-sm focus-within:ring-2 focus-within:ring-violet-300">
        <Search className="size-4 shrink-0 text-slate-400"/>
        <input aria-label="Tìm phòng thi" className="w-full min-w-0 outline-none" placeholder="Tìm môn học hoặc mã phòng" value={search} onChange={e=>setSearch(e.target.value)}/>
      </label>
      <select aria-label="Lọc trạng thái phòng" className="h-10 rounded-xl border bg-white px-3 text-sm" value={status} onChange={e=>setStatus(e.target.value)}>
        <option value="">Mọi trạng thái</option>
        {Object.entries(statuses).map(([id,[title]])=><option value={id} key={id}>{title}</option>)}
      </select>
    </div>
    {error && <p role="alert">Không tải được danh sách. <button className="underline" onClick={refresh}>Thử lại</button></p>}
    {!error && !rooms && <p role="status">Đang tải phòng thi…</p>}
    {filtered?.length === 0 && <p className="py-14 text-center text-slate-500">{rooms?.length ? 'Không tìm thấy phòng phù hợp.' : 'Chưa có phòng thi.'}</p>}
    <div className="grid gap-4 lg:grid-cols-2 2xl:grid-cols-3">
      {filtered?.map(room => <article key={room.id} className="group relative flex min-w-0 flex-col rounded-2xl border border-slate-200 bg-white p-5 shadow-sm transition hover:border-violet-300 hover:shadow-md">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="font-mono text-sm font-semibold text-violet-700">{room.code}</span>
          <span className={'rounded-full px-2.5 py-1 text-xs font-medium '+statuses[room.status][1]}>{statuses[room.status][0]}</span>
        </div>
        <h2 className="mt-3 mb-1 text-lg font-semibold">
          <Link to={'/rooms/'+room.id} className="break-words after:absolute after:inset-0 after:rounded-2xl group-hover:text-violet-700">
            {room.subject_name}<ArrowUpRight className="ml-1.5 inline size-4 text-violet-600"/>
          </Link>
        </h2>
        <p className="mb-5 text-xs text-slate-500">Tạo ngày {new Date(room.createdAt).toLocaleDateString('vi-VN')}</p>
        <div className="mt-auto flex flex-wrap items-center gap-3 border-t border-slate-100 pt-4 text-sm">
          <span className="flex items-center gap-1.5"><Users size={16}/>{room.participants} thí sinh</span>
          <span className={room.flagged ? 'text-amber-800':'text-slate-500'}>{room.flagged} phiên Vàng hoặc Đỏ</span>
          <div className="relative ml-auto flex gap-1">
            {room.status === 'pending' && <Button size="sm" disabled={!room.exam_url || !!busy} onClick={()=>void change(room,'start')}><Play/>Bắt đầu</Button>}
            {room.status === 'active' && <Button size="sm" variant="outline" disabled={!!busy} onClick={()=>void change(room,'end')}><Square/>Kết thúc</Button>}
            {room.status !== 'active' && <Button variant="ghost" size="icon-sm" className="text-slate-500 hover:text-rose-700" disabled={!!busy}
              aria-label={'Xóa phòng '+room.code} onClick={()=>void change(room,'delete')}><Trash2/></Button>}
          </div>
        </div>
      </article>)}
    </div>
    {dialog && <CreateExamRoomDialog open onClose={()=>setDialog(false)} onCreated={refresh}/>}
  </section>
}

import { useEffect, useState } from 'react'
import { Link } from 'react-router'
import { ArrowUpRight, Plus, Play, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
import { isAxiosError } from 'axios'
import { Button } from '@/components/ui/button'
import CreateExamRoomDialog from '@/components/dashboard/CreateExamRoomDialog'
import { useTableColumns, type Column } from '@/components/ui/useTableColumns'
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

const columns: Column<Room>[] = [
  { label: 'Môn học', value: room => room.subject_name },
  { label: 'Mã phòng', value: room => room.code },
  { label: 'Trạng thái', value: room => statuses[room.status][0], options: Object.values(statuses).map(([label])=>label) },
  { label: 'Ngày tạo', value: room => Date.parse(room.createdAt), text: room => new Date(room.createdAt).toLocaleDateString('vi-VN') },
  { label: 'Thí sinh', value: room => room.participants },
  { label: 'Vàng / Đỏ', value: room => room.flagged },
]

export default function RoomsPage() {
  const [rooms, setRooms] = useState<Room[]>()
  const [dialog, setDialog] = useState(false)
  const [revision, setRevision] = useState(0)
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

  const { rows, headers } = useTableColumns(rooms ?? [], columns, { initialSort: 3 })
  return <section className="space-y-5">
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h1 className="text-2xl font-bold tracking-tight">Phòng thi</h1>
      <Button size="lg" onClick={() => setDialog(true)}><Plus/>Tạo phòng thi</Button>
    </div>
    {error && <p role="alert">Không tải được danh sách. <button className="underline" onClick={refresh}>Thử lại</button></p>}
    {!error && !rooms && <p role="status">Đang tải phòng thi…</p>}
    {rooms && <div className="overflow-x-auto rounded-2xl border border-slate-200 bg-white shadow-sm">
      <table className="block w-full text-left text-sm xl:table">
        <thead className="block bg-slate-50 text-xs text-slate-600 xl:table-header-group">
          <tr className="flex flex-wrap xl:table-row [&>th]:px-3 [&>th]:py-2 [&>th]:font-medium">
            {headers}
            <th scope="col" className="hidden text-right xl:table-cell">Thao tác</th>
          </tr>
        </thead>
        <tbody className="block divide-y divide-slate-100 border-t border-slate-200 xl:table-row-group">
          {!rows.length && <tr className="block xl:table-row"><td colSpan={7} className="block py-12 text-center text-slate-500 xl:table-cell">
            {rooms.length ? 'Không tìm thấy phòng phù hợp.' : 'Chưa có phòng thi.'}
          </td></tr>}
          {rows.map(room => <tr key={room.id} className="flex flex-wrap items-center gap-3 p-4 hover:bg-slate-50 xl:table-row xl:p-0 xl:[&>td]:px-3 xl:[&>td]:py-4">
            <th scope="row" className="w-full font-semibold xl:w-auto xl:min-w-36 xl:max-w-72 xl:px-3 xl:py-4">
              <Link to={'/rooms/'+room.id} className="break-words text-violet-700 hover:underline">
                {room.subject_name}<ArrowUpRight className="ml-1 inline size-4"/>
              </Link>
            </th>
            <td className="whitespace-nowrap font-mono">{room.code}</td>
            <td><span className={'whitespace-nowrap rounded-full px-2.5 py-1 text-xs font-medium '+statuses[room.status][1]}>{statuses[room.status][0]}</span></td>
            <td className="tabular-nums text-slate-600"><span className="xl:hidden">Tạo ngày </span>{new Date(room.createdAt).toLocaleDateString('vi-VN')}</td>
            <td className="tabular-nums">{room.participants}<span className="xl:hidden"> thí sinh</span></td>
            <td className={room.flagged ? 'font-medium text-amber-800':'text-slate-500'}>{room.flagged}<span className="xl:hidden"> phiên Vàng / Đỏ</span></td>
            <td className="ml-auto"><div className="flex justify-end gap-1">
              {room.status === 'pending' && <Button size="sm" disabled={!room.exam_url || !!busy} onClick={()=>void change(room,'start')}><Play/>Bắt đầu</Button>}
              {room.status === 'active' && <Button size="sm" variant="outline" disabled={!!busy} onClick={()=>void change(room,'end')}>Kết thúc</Button>}
              {room.status !== 'active' && <Button variant="ghost" size="icon-sm" className="text-slate-500 hover:text-rose-700" disabled={!!busy}
                aria-label={'Xóa phòng '+room.code} onClick={()=>void change(room,'delete')}><Trash2/></Button>}
            </div></td>
          </tr>)}
        </tbody>
      </table>
    </div>}
    {dialog && <CreateExamRoomDialog open onClose={()=>setDialog(false)} onCreated={refresh}/>}
  </section>
}

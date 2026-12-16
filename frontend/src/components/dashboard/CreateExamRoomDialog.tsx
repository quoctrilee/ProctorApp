import { useState } from 'react'
import { isAxiosError } from 'axios'
import { toast } from 'sonner'
import { Dialog, DialogContent, DialogTitle, DialogDescription } from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import api from '@/lib/axios'
import MonitoringPolicy from './MonitoringPolicy'
import { defaultPolicy, matchesRoomPolicy, type Policy } from './monitoringRules'

interface Props {
  open: boolean
  onClose: () => void
  onCreated: () => void
  room?: { id: number; subject_name: string; exam_url: string | null; monitoring_policy: Policy }
}

export default function CreateExamRoomDialog({ open, onClose, onCreated, room }: Props) {
  const [name, setName] = useState(room?.subject_name ?? '')
  const [url, setUrl] = useState(room?.exam_url ?? '')
  const [policy, setPolicy] = useState<Policy>(room?.monitoring_policy ?? defaultPolicy)
  const [rules, setRules] = useState(false)
  const [busy, setBusy] = useState(false)
  async function save() {
    setBusy(true)
    try {
      const health = await api.get('/v1/health')
      if (!(health.data.monitoring_policy_version >= 1)) {
        toast.error('Máy chủ chưa hỗ trợ quy tắc giám sát. Hãy cập nhật và khởi động lại backend trước khi lưu.')
        return
      }
      const body = { subject_name: name.trim(), exam_url: url.trim(), monitoring_policy: policy }
      const { data } = room ? await api.put('/exam-rooms/'+room.id, body) : await api.post('/exam-rooms', body)
      if (matchesRoomPolicy(data.room?.monitoring_policy, policy)) {
        toast.success(room ? 'Đã cập nhật phòng thi' : 'Đã tạo phòng thi')
      } else {
        toast.error('Thông tin phòng đã lưu nhưng quy tắc chưa khớp. Hãy kiểm tra lại trước khi cho thí sinh tham gia.')
      }
      onCreated()
      onClose()
    } catch (err) {
      toast.error(isAxiosError(err) && err.response?.data?.message || 'Không thể lưu phòng thi.')
    } finally { setBusy(false) }
  }
  return <Dialog open={open} onOpenChange={next=>{ if (!next && !busy) onClose() }}>
    <DialogContent className="grid max-h-[calc(100dvh-2rem)] grid-rows-[auto_minmax(0,1fr)_auto] gap-0 overflow-hidden rounded-2xl bg-white p-0 sm:max-w-xl">
      <header className="border-b py-4 pr-10 pl-5">
        <DialogTitle>{room ? 'Sửa phòng thi' : 'Tạo phòng thi'} · {rules ? 'Quy tắc giám sát' : 'Thông tin phòng'}</DialogTitle>
        <DialogDescription className="mt-2">{rules ? 'Bước 2/2 · Quy tắc sẽ khóa khi có thí sinh tham gia hoặc phòng bắt đầu.' : 'Bước 1/2 · Nhập thông tin trước khi chọn chức năng giám sát.'}</DialogDescription>
        <div className="mt-4 flex gap-2" aria-hidden><span className="h-1 flex-1 rounded bg-violet-600"/><span className={'h-1 flex-1 rounded '+(rules?'bg-violet-600':'bg-slate-200')}/></div>
      </header>
      <div key={rules ? 'rules' : 'info'} className="min-h-0 overflow-y-auto overscroll-contain">
        {rules ? <fieldset disabled={busy} className="min-w-0 px-5 py-4">
          <MonitoringPolicy value={policy} onChange={setPolicy}/>
        </fieldset> : <form id="room-info" className="space-y-4 p-5" onSubmit={e=>{e.preventDefault();setRules(true)}}>
          <label className="block text-sm font-medium">Tên môn học
            <Input required maxLength={100} className="mt-2" placeholder="VD: Cấu trúc dữ liệu" value={name} onChange={e=>setName(e.target.value)}/>
          </label>
          <label className="block text-sm font-medium">Đường dẫn bài thi
            <Input required type="url" pattern="https?://.+" maxLength={2048} className="mt-2" placeholder="https://..." value={url} onChange={e=>setUrl(e.target.value)}/>
          </label>
        </form>}
      </div>
      <footer className="flex flex-wrap justify-between gap-2 border-t bg-white p-4">
        <Button variant="outline" disabled={busy} onClick={()=>rules ? setRules(false) : onClose()}>{rules?'Quay lại':'Hủy'}</Button>
        {rules ? <Button key="save" disabled={busy} onClick={()=>void save()}>{busy?'Đang lưu…':room?'Lưu thay đổi':'Tạo phòng thi'}</Button>
          : <Button key="next" form="room-info" type="submit" disabled={!name.trim() || !url.trim()}>Tiếp tục · Quy tắc giám sát</Button>}
      </footer>
    </DialogContent>
  </Dialog>
}

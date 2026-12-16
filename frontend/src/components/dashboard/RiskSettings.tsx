import { useState } from 'react'
import api from '@/lib/axios'
import { Button } from '@/components/ui/button'

interface Preview {
  before: number[]
  after: number[]
  count: number
  token: string
  points?: { before: number | null; after: number }
}

export default function Rescore({roomId,selected,refresh}:{roomId:string;selected:string;refresh:()=>void}) {
  const [single,setSingle] = useState(Boolean(selected))
  const [busy,setBusy] = useState(false)
  const [preview,setPreview] = useState<Preview>()
  const [message,setMessage] = useState('')
  async function submit(confirm?:string) {
    setBusy(true)
    setMessage('')
    try {
      const {data} = await api.post<Preview>('/v1/teacher/rooms/'+roomId+'/rescore',{
        session_ids:single?[selected]:undefined,confirm,
      })
      if (confirm) {
        setMessage('Đã chấm lại '+data.count+' phiên.')
        setPreview(undefined)
        refresh()
      } else setPreview(data)
    } catch {
      setPreview(undefined)
      setMessage('Không thể chấm lại. Vui lòng xem trước lại.')
    } finally { setBusy(false) }
  }
  return <details className="rounded-xl border border-slate-200 p-3 text-sm">
    <summary className="cursor-pointer font-medium">Chấm lại phiên đã kết thúc</summary>
    <fieldset disabled={busy} className="mt-3 flex flex-wrap items-center gap-2">
      {selected && <select aria-label="Phạm vi chấm lại" className="rounded border p-2" value={single?'one':'all'}
        onChange={e=>{setSingle(e.target.value==='one');setPreview(undefined)}}>
        <option value="all">Tất cả phiên đã thi xong</option>
        <option value="one">Chỉ phiên đang xem</option>
      </select>}
      <Button variant="outline" onClick={()=>void submit()}>Xem trước chấm lại</Button>
      {preview && <>
        <span role="status" className="tabular-nums">{preview.points
          ? <>{preview.points.before ?? 'Chưa chấm'} → <b>{preview.points.after} điểm</b> · {['Xanh','Vàng','Đỏ'][preview.before.indexOf(1)] ?? 'Chưa xếp mức'} → {['Xanh','Vàng','Đỏ'][preview.after.indexOf(1)]}</>
          : <>{preview.count} phiên · {['Xanh','Vàng','Đỏ'].map((title,i)=>title+' '+preview.before[i]+' → '+preview.after[i]).join(' · ')}</>}</span>
        <Button onClick={()=>void submit(preview.token)}>Xác nhận chấm lại</Button>
      </>}
      <span role="status">{message}</span>
    </fieldset>
  </details>
}

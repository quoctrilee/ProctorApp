import { useEffect, useState } from 'react'
import { BookOpen, Users, BellRing, ScanEye, RefreshCw } from 'lucide-react'
import api from '@/lib/axios'

interface Stats {
  totalRooms: number
  activeRooms: number
  endedRooms: number
  totalParticipants: number
  totalWarnings: number
  levels: [number, number, number]
  activity: { day: string; total: number; flagged: number }[]
}

const format = new Intl.NumberFormat('vi-VN')
const panel = 'rounded-2xl border border-slate-200 bg-white p-5 shadow-sm'
const colors = ['#10b981','#f5a524','#f43f5e']

export default function StatsCards() {
  const [stats, setStats] = useState<Stats>()
  const [error, setError] = useState(false)
  const [updated, setUpdated] = useState('')
  useEffect(() => {
    const controller = new AbortController()
    const { signal } = controller
    let timer: ReturnType<typeof setTimeout>
    async function load() {
      try {
        const { data } = await api.get<Stats>('/exam-rooms/stats', { signal })
        if (signal.aborted) return
        setStats(data)
        setUpdated(new Date().toLocaleTimeString('vi-VN'))
        setError(false)
      } catch {
        if (!signal.aborted) setError(true)
      } finally {
        if (!signal.aborted) timer = setTimeout(load, 15000)
      }
    }
    void load()
    return () => { controller.abort(); clearTimeout(timer) }
  }, [])

  const [green, yellow, red] = stats?.levels ?? [0,0,0]
  const scored = green + yellow + red
  const peak = Math.max(1, ...(stats?.activity ?? []).map(d => d.total))
  const cards = [
    { title: 'Phòng thi', value: stats?.totalRooms, icon: BookOpen, tint: 'bg-violet-50 text-violet-700' },
    { title: 'Lượt tham gia', value: stats?.totalParticipants, icon: Users, tint: 'bg-blue-50 text-blue-700' },
    { title: 'Sự kiện cảnh báo', value: stats?.totalWarnings, icon: BellRing, tint: 'bg-amber-50 text-amber-700' },
    { title: 'Phiên Vàng và Đỏ', value: yellow + red, icon: ScanEye, tint: 'bg-rose-50 text-rose-700' },
  ]
  return <div className="space-y-6 text-slate-900">
    <header className="flex flex-wrap items-center justify-between gap-2">
      <h1 className="text-2xl font-bold tracking-tight">Tổng quan</h1>
      {updated && <p className="flex items-center gap-2 text-xs text-slate-500"><RefreshCw size={13}/>Cập nhật lúc {updated}</p>}
    </header>
    {error && <p role="alert" className="text-sm text-rose-700">Không cập nhật được thống kê. Hệ thống sẽ tự thử lại.</p>}
    <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
      {cards.map(({title,value,icon:Icon,tint}) => <div key={title} className={panel + ' relative'}>
        <span className={'mb-3 inline-flex rounded-xl p-2.5 sm:absolute sm:top-5 sm:right-5 ' + tint}><Icon size={20}/></span>
        <p className="text-sm text-slate-600 sm:pr-10">{title}</p>
        <p className="mt-2 text-3xl font-semibold tracking-tight tabular-nums">{stats && value !== undefined ? format.format(value) : '—'}</p>
      </div>)}
    </div>
    {stats && <div className="grid gap-5 xl:grid-cols-[1.55fr_1fr]">
      <section className={panel}>
        <h2 className="font-semibold">Hoạt động trong 7 ngày qua</h2>
        <p className="mt-1 text-sm text-slate-500">Theo ngày tham gia, giờ Việt Nam</p>
        <div className="relative mt-7 flex h-56 items-stretch justify-between gap-2">
          <div className="absolute inset-x-0 top-4 bottom-7 flex flex-col justify-between" aria-hidden>
            {[0,1,2,3,4].map(i => <div key={i} className="border-t border-dashed border-slate-200"/>)}
          </div>
          {stats.activity.map(({day,total,flagged}) => <div key={day}
            className="relative flex min-w-0 flex-1 flex-col items-center justify-end pt-4 pb-7"
            title={day + ' · ' + total + ' lượt tham gia · ' + flagged + ' phiên Vàng và Đỏ'}>
            <div className="relative flex w-2/3 max-w-12 items-end rounded-t-md bg-violet-200" style={{height: total / peak * 100 + '%'}}>
              <span className="absolute inset-x-0 -top-5 text-center text-xs font-medium tabular-nums">{total}</span>
              <div className="w-full rounded-t-md bg-violet-600" style={{height: total ? flagged / total * 100 + '%' : 0}} />
              <span className="sr-only">{flagged} phiên Vàng và Đỏ</span>
            </div>
            <span className="absolute bottom-0 text-[11px] tabular-nums text-slate-500 sm:text-xs">{day.slice(8)}/{day.slice(5,7)}</span>
          </div>)}
        </div>
        <div className="mt-6 flex flex-wrap gap-4 text-xs text-slate-600">
          <span><i className="mr-2 inline-block size-2.5 rounded-sm bg-violet-600"/>Phiên Vàng và Đỏ</span>
          <span><i className="mr-2 inline-block size-2.5 rounded-sm bg-violet-200"/>Các lượt còn lại</span>
        </div>
      </section>
      <section className={panel}>
        <h2 className="font-semibold">Phân bố mức rà soát</h2>
        <p className="mt-1 text-sm text-slate-500">Tất cả phiên đã có điểm, bao gồm điểm tạm tính</p>
        <div className="my-5 flex items-center justify-center">
          <div className="grid size-40 place-items-center rounded-full" style={{background: scored
            ? 'conic-gradient(' + colors[0] + ' ' + green/scored*100 + '%, ' + colors[1] + ' 0 ' + (green+yellow)/scored*100 + '%, ' + colors[2] + ' 0)'
            : '#e2e8f0'}}>
            <div className="grid size-30 place-content-center rounded-full bg-white text-center">
              <strong className="text-3xl font-semibold">{format.format(scored)}</strong>
              <span className="text-xs text-slate-500">phiên</span>
            </div>
          </div>
        </div>
        <div className="space-y-2.5 text-sm">
          {['Xanh','Vàng · Cần xem','Đỏ · Bắt buộc xem'].map((label,i) => <div key={label} className="flex items-center gap-2">
            <i className="size-2.5 rounded-full" style={{backgroundColor:colors[i]}}/>{label}
            <strong className="ml-auto tabular-nums">{stats.levels[i]}</strong>
            <span className="w-14 text-right text-slate-500">{scored ? Math.round(stats.levels[i]*100/scored)+'%' : '—'}</span>
          </div>)}
        </div>
      </section>
      <section className={panel + ' xl:col-span-2'}>
        <h2 className="mb-4 font-semibold">Trạng thái phòng thi</h2>
        <div className="flex h-2.5 overflow-hidden rounded-full bg-slate-100">
          {[stats.activeRooms, stats.totalRooms-stats.activeRooms-stats.endedRooms, stats.endedRooms].map((n,i) =>
            <span key={i} className={['bg-emerald-500','bg-amber-400','bg-slate-300'][i]} style={{width: n/(stats.totalRooms || 1)*100+'%'}}/>)}
        </div>
        <div className="mt-4 flex flex-wrap gap-5 text-sm">
          <span>Đang thi <b>{stats.activeRooms}</b></span>
          <span>Chờ bắt đầu <b>{stats.totalRooms-stats.activeRooms-stats.endedRooms}</b></span>
          <span>Đã kết thúc <b>{stats.endedRooms}</b></span>
        </div>
      </section>
    </div>}
  </div>
}

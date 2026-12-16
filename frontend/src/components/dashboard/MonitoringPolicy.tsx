import { groups, type Policy } from './monitoringRules'

export default function MonitoringPolicy({value: policy, onChange}: { value: Policy; onChange?: (policy: Policy)=>void }) {
  const flags = Object.values(policy)
  return <div className="space-y-4 text-sm">
    <p className="text-slate-600">Đang bật <b className="text-violet-700">{flags.filter(Boolean).length}/{flags.length}</b> chức năng cho cả phòng.</p>
    {groups.map(([title, items]) => <section key={title}>
      <h3 className="mb-1 text-xs font-semibold uppercase tracking-wide text-slate-500">{title}</h3>
      <div className={'divide-y divide-slate-100 ' + (!onChange ? 'lg:grid lg:grid-cols-2 lg:gap-x-8' : '')}>
        {items.map(([key,name,hint,Icon]) => {
          const enabled = policy[key]
          const label = <>
            <Icon className={'size-5 shrink-0 '+(enabled?'text-violet-600':'text-slate-400')}/>
            <span className="flex-1"><span className="block font-medium">{name}</span><span className="text-xs text-slate-500">{hint}</span></span>
          </>
          const style = 'flex w-full items-center gap-3 py-3 text-left'
          return onChange ? <button key={key} type="button" role="switch" aria-label={name} aria-checked={enabled}
            className={style+' cursor-pointer rounded-md hover:bg-violet-50/60'}
            onClick={()=>onChange({...policy,[key]:!enabled})}>
            {label}
            <span aria-hidden className={'flex h-6 w-11 shrink-0 items-center rounded-full p-1 transition-colors '+(enabled?'bg-violet-600':'bg-slate-300')}>
              <span className={'size-4 rounded-full bg-white shadow-sm transition-transform '+(enabled?'translate-x-5':'')}/>
            </span>
          </button> : <div key={key} className={style}>{label}
            <span className={'rounded-full px-2 py-1 text-xs font-medium '+(enabled?'bg-emerald-50 text-emerald-800':'bg-slate-100 text-slate-600')}>{enabled?'Bật':'Tắt'}</span>
          </div>
        })}
      </div>
    </section>)}
    <p className="text-xs leading-relaxed text-slate-500">Chế độ toàn màn hình, theo dõi rời cửa sổ và các giới hạn trong trang thi vẫn áp dụng.</p>
  </div>
}

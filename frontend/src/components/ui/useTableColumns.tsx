import { useState } from 'react'
import { ArrowDown, ArrowUp, ArrowUpDown, Funnel, X } from 'lucide-react'
import { Popover } from 'radix-ui'
import { Input } from './input'

export interface Column<T> {
  label: string
  value: (row: T) => string | number | null
  text?: (row: T) => string
  options?: string[]
  className?: string
}

const collator = new Intl.Collator('vi', { numeric: true, sensitivity: 'base' })
const normalize = (value: string) => value.trim().toLowerCase().normalize('NFD')
  .replace(/[\u0300-\u036f]/g, '').replaceAll('đ', 'd')

export function useTableColumns<T>(data: T[], columns: Column<T>[], { initialSort, filterable = true }: {
  initialSort?: number; filterable?: boolean
} = {}) {
  const [filters, setFilters] = useState<Record<string, string>>({})
  const [sort, setSort] = useState({ index: initialSort, descending: true })
  const column = sort.index === undefined ? undefined : columns[sort.index]
  const active = filterable ? columns.filter(c => filters[c.label]?.trim()) : []
  const rows = data.filter(row => active.every(c => {
    const raw = c.value(row)
    if (typeof raw === 'number' && !c.options && /^\d+$/.test(filters[c.label].trim()) && !c.text) {
      return raw === Number(filters[c.label])
    }
    const value = c.text?.(row) ?? String(raw ?? '')
    return c.options ? value === filters[c.label] : normalize(value).includes(normalize(filters[c.label]))
  }))
  if (column) {
    rows.sort((a,b) => {
      const x = column.value(a), y = column.value(b)
      if (x === null || y === null) return Number(x === null) - Number(y === null)
      const order = typeof x === 'number' && typeof y === 'number' ? x-y : collator.compare(String(x), String(y))
      return sort.descending ? -order : order
    })
  }

  const headers = columns.map((c, index) => {
    const selected = column === c
    const direction = sort.descending ? 'descending' : 'ascending'
    const Icon = !selected ? ArrowUpDown : sort.descending ? ArrowDown : ArrowUp
    const filter = filters[c.label] ?? ''
    const change = (value: string) => setFilters(old => ({ ...old, [c.label]: value }))
    return <th key={c.label} scope="col" aria-sort={selected ? direction : undefined} className={c.className}>
      <div className="flex items-center gap-0.5">
        <button type="button" className={'flex cursor-pointer items-center gap-1 py-1 text-left hover:text-violet-800 ' +
          (selected ? 'font-semibold text-violet-700' : '')}
          onClick={() => setSort({ index, descending: selected && !sort.descending })}>
          {c.label}<Icon aria-hidden className="size-3.5 shrink-0"/>
        </button>
        {filterable && <Popover.Root>
          <Popover.Trigger aria-label={'Lọc theo ' + c.label} title={'Lọc theo ' + c.label}
            className={'cursor-pointer rounded p-1.5 hover:bg-violet-100 ' + (filter ? 'bg-violet-100 text-violet-800' : 'text-slate-500')}>
            <Funnel className="size-3.5"/>
          </Popover.Trigger>
          <Popover.Portal>
            <Popover.Content sideOffset={5} collisionPadding={12} className="z-50 w-56 space-y-2 rounded-xl border bg-white p-3 text-sm shadow-lg">
              <label className="block font-medium">Lọc theo {c.label}
                {c.options
                  ? <select value={filter} className="mt-2 block w-full rounded-lg border p-2" onChange={e=>change(e.target.value)}>
                      <option value="">Tất cả</option>
                      {c.options.map(option => <option key={option}>{option}</option>)}
                    </select>
                  : <Input className="mt-2" type="search" value={filter} onChange={e=>change(e.target.value)} placeholder="Nhập để lọc"/>}
              </label>
              <div className="flex justify-between">
                <button type="button" onClick={()=>change('')} className="cursor-pointer text-slate-600">Xóa lọc</button>
                <Popover.Close className="cursor-pointer font-medium text-violet-700">Xong</Popover.Close>
              </div>
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>}
      </div>
      {filterable && filter && <button type="button" className="inline-flex max-w-full cursor-pointer items-center gap-1 rounded bg-violet-100 px-1 text-violet-800"
        aria-label={'Bỏ lọc ' + c.label} onClick={()=>change('')}><span className="max-w-24 truncate">{filter}</span><X size={12}/></button>}
    </th>
  })
  return { rows, headers }
}

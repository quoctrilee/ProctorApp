import { useEffect, useState } from 'react'
import api from '@/lib/axios'
import { Button } from '@/components/ui/button'

const levels = ['Xanh', 'Vàng', 'Đỏ']
const styles = [
  'bg-emerald-50 text-emerald-800 ring-emerald-200', 'bg-amber-50 text-amber-900 ring-amber-200',
  'bg-rose-50 text-rose-800 ring-rose-200',
]
const queues = { sample: 'Lấy mẫu', technical: 'Kiểm tra dữ liệu', review: 'Cần xem', mandatory: 'Bắt buộc', none: '' }
const qualities = { good: 'Tốt', fair: 'Trung bình', poor: 'Kém', unknown: 'Chưa xác định' }

export interface Score {
  version: number
  level: number
  initial: number
  total_score: number
  provisional: boolean
  run_id?: string
  queue: keyof typeof queues
  hard_flags: string[]
  reasons: string[]
  ai: number
  non_ai: number
  webcam_discount: number
  ai_discount: number
  data_quality: {
    label: keyof typeof qualities
    coverage: number | null
    warnings: string[]
    gaps: { from: number; to: number; reason: string }[]
  }
  contributions: { id: string; label: string; count: number; points: number }[]
}

export function ScoreTag({ score }: { score?: Score }) {
  if (!score) return <span className="text-muted-foreground">Chưa chấm</span>
  return <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
    <span className={'rounded-full px-2.5 py-1 text-xs font-semibold tabular-nums ring-1 ring-inset ' + styles[score.level]}>
      {levels[score.level]} · {score.total_score}
    </span>
    <span className="text-xs">{[queues[score.queue],score.provisional && 'Tạm tính'].filter(Boolean).join(' · ')}</span>
  </div>
}

function Quality({ score }: { score: Score }) {
  const { label, coverage, warnings } = score.data_quality
  return <span title={warnings.join(' · ')}>
    {coverage === null ? qualities[label] : (Math.floor(coverage * 10) / 10).toLocaleString('vi-VN') + '% (' + qualities[label] + ')'}
  </span>
}

function Breakdown({ score }: { score: Score }) {
  const quality = score.data_quality
  return <div className="space-y-3 text-sm">
    <div className="flex flex-wrap items-center gap-3">
      <ScoreTag score={score} />
      <span>{score.non_ai} ngoài AI + {score.ai} AI</span>
    </div>
    {score.reasons.map(reason => <p key={reason}>{reason}</p>)}
    {!!score.contributions.length && <div className="overflow-x-auto">
      <table className="w-full min-w-[240px] text-right tabular-nums">
        <thead><tr className="border-b text-muted-foreground">
          <th className="py-2 text-left">Tín hiệu</th><th>Đợt</th><th>Điểm</th>
        </tr></thead>
        <tbody>{score.contributions.map(row => <tr key={row.id} className="border-b">
          <td className="py-2 text-left">{row.label}</td><td>{row.count}</td>
          <td className="font-semibold">{row.points}</td>
        </tr>)}</tbody>
      </table>
      {score.webcam_discount + score.ai_discount > 0 &&
        <p className="mt-2 text-xs text-amber-800">Lần chấm cũ đã trừ {score.webcam_discount + score.ai_discount} điểm theo trần nhóm.</p>}
    </div>}
    <p>Tỷ lệ thời gian có dữ liệu giám sát · <Quality score={score} /></p>
    {quality.warnings.map(text => <p className="text-amber-800" key={text}>{text}</p>)}
    {quality.gaps.length > 0 && <details>
      <summary className="cursor-pointer">{quality.gaps.length} khoảng gián đoạn giám sát</summary>
      {quality.gaps.map((gap, i) => <p key={i}>
        {new Date(gap.from).toLocaleTimeString('vi-VN')} – {new Date(gap.to).toLocaleTimeString('vi-VN')} · {gap.reason}
      </p>)}
    </details>}

  </div>
}

const outcomes = { clear: 'Không cần xử lý thêm', follow_up: 'Cần xác minh thêm', insufficient: 'Thiếu dữ liệu' }
interface Run {
  id: string
  createdAt: string
  created_by: number | null
  result: Score
  decision?: { outcome: keyof typeof outcomes; note: string; at: string }
}

function Review({ sessionId, runId }: { sessionId: string; runId: string }) {
  const [runs, setRuns] = useState<Run[]>([])
  const [note, setNote] = useState('')
  const [outcome, setOutcome] = useState('')
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)
  const url = '/v1/teacher/sessions/' + sessionId + '/runs'
  useEffect(() => {
    const controller = new AbortController()
    api.get<{runs: Run[]}>(url, { signal: controller.signal }).then(({data}) => setRuns(data.runs))
      .catch(() => { if (!controller.signal.aborted) setMessage('Không tải được lịch sử chấm.') })
    return () => controller.abort()
  }, [url])
  async function save() {
    setBusy(true)
    try {
      const { data } = await api.post(url + '/' + runId + '/decision', { outcome, note })
      setRuns(rows => rows.map(row => row.id === runId ? { ...row, decision: data.decision } : row))
      setMessage('Đã lưu kết quả rà soát.')
    } catch {
      setMessage('Không thể lưu. Kiểm tra lại lần chấm hiện tại.')
    } finally { setBusy(false) }
  }
  const current = runs.find(run => run.id === runId)
  return <div className="space-y-2 border-t pt-3 text-sm">
    {current && !current.decision && <>
      <div className="flex flex-wrap gap-2">
        <select className="rounded-md border p-2" aria-label="Kết quả rà soát" value={outcome} onChange={e => setOutcome(e.target.value)}>
          <option value="">Chọn kết quả rà soát</option>
          {Object.entries(outcomes).map(([id, title]) => <option key={id} value={id}>{title}</option>)}
        </select>
        <input className="min-w-48 flex-1 rounded-md border px-3" placeholder="Ghi chú" value={note}
          onChange={e => setNote(e.target.value)} maxLength={2000} />
        <Button disabled={!outcome || busy} onClick={() => void save()}>Lưu rà soát</Button>
      </div>
      <p className="text-xs text-muted-foreground">Kết quả được lưu cố định theo lần chấm hiện tại.</p>
    </>}
    {current?.decision && <p>{outcomes[current.decision.outcome]} · {current.decision.note}</p>}
    {message && <p role="status">{message}</p>}
    <details>
      <summary className="cursor-pointer font-medium">Lịch sử chấm ({runs.length})</summary>
      {runs.map(run => <details key={run.id} className="mt-2 rounded-md border p-3">
        <summary className="cursor-pointer">{new Date(run.createdAt).toLocaleString('vi-VN')} · {run.created_by ? 'Giám thị' : 'Tự động'} · {run.result.total_score} điểm {run.id === runId && ' · Hiện tại'}</summary>
        <Breakdown score={run.result} />
        {run.decision && <p>{outcomes[run.decision.outcome]} · {run.decision.note}</p>}

      </details>)}
    </details>
  </div>
}

export function RiskDetail({ sessionId, score }: { sessionId: string; score: Score }) {
  return <section className="min-w-0 space-y-3 rounded-xl border border-slate-200 bg-white p-4">
    <h4 className="font-semibold">Ưu tiên rà soát</h4>
    <Breakdown score={score} />
    {score.run_id && <Review key={score.run_id} sessionId={sessionId} runId={score.run_id} />}
  </section>
}

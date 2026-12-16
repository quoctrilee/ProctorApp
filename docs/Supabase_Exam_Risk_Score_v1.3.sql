-- Nâng cấp ProctorApp đã có các bảng gốc. Chạy toàn bộ trong Supabase SQL Editor.
-- Dự án mới chưa có bảng cần chạy backend/supabase/schema.sql trước.
-- Không chấm lại bài cũ, không ghi đè cấu hình cũ. Có thể chạy lại.
BEGIN;
SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF to_regclass('public.exam_rooms') IS NULL
    OR to_regclass('public.tauri_sessions') IS NULL
    OR to_regclass('public.tauri_events') IS NULL THEN
    RAISE EXCEPTION 'Thiếu bảng ProctorApp. Kiểm tra đúng project và chạy backend/supabase/schema.sql nếu là project mới.';
  END IF;
END $$;

ALTER TABLE public.exam_rooms
  ADD COLUMN IF NOT EXISTS exam_url text,
  ADD COLUMN IF NOT EXISTS risk_config jsonb,
  ADD COLUMN IF NOT EXISTS risk_locked boolean NOT NULL DEFAULT false;

ALTER TABLE public.tauri_sessions
  ADD COLUMN IF NOT EXISTS risk_score jsonb,
  ADD COLUMN IF NOT EXISTS risk_gaps jsonb,
  ADD COLUMN IF NOT EXISTS evidence_stopped_at timestamptz;

CREATE TABLE IF NOT EXISTS public.score_runs (
  id uuid PRIMARY KEY,
  session_id uuid NOT NULL REFERENCES public.tauri_sessions(id) ON DELETE CASCADE ON UPDATE CASCADE,
  created_by integer,
  config jsonb NOT NULL,
  inputs jsonb NOT NULL,
  result jsonb NOT NULL,
  decision jsonb,
  "createdAt" timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS score_runs_session_id_created_at
  ON public.score_runs (session_id, "createdAt");

-- ProctorApp truy cập dữ liệu thi qua backend Express kết nối PostgreSQL.
-- Không dùng nếu client khác đang cần đọc trực tiếp các bảng này qua Supabase Data API.
ALTER TABLE public.exam_rooms ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.tauri_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.tauri_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.score_runs ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON TABLE public.exam_rooms, public.tauri_sessions,
  public.tauri_events, public.score_runs FROM PUBLIC, anon, authenticated;

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM (VALUES
      ('exam_rooms','risk_config','jsonb'),
      ('exam_rooms','risk_locked','boolean'),
      ('tauri_sessions','risk_score','jsonb'),
      ('tauri_sessions','risk_gaps','jsonb'),
      ('tauri_sessions','evidence_stopped_at','timestamp with time zone'),
      ('score_runs','id','uuid'),
      ('score_runs','session_id','uuid'),
      ('score_runs','created_by','integer'),
      ('score_runs','config','jsonb'),
      ('score_runs','inputs','jsonb'),
      ('score_runs','result','jsonb'),
      ('score_runs','decision','jsonb'),
      ('score_runs','createdAt','timestamp with time zone')
    ) AS expected(tbl, col, typ)
    WHERE NOT EXISTS (
      SELECT 1 FROM information_schema.columns c
      WHERE c.table_schema = 'public' AND c.table_name = expected.tbl
        AND c.column_name = expected.col AND c.data_type = expected.typ
    )
  ) THEN
    RAISE EXCEPTION 'Cấu trúc cột không tương thích với ProctorApp v1.3. Hủy cập nhật.';
  END IF;
END $$;
COMMIT;

-- Kết quả mong đợi: 4 dòng, rls_enabled = true và client_blocked = true.
SELECT relname AS table_name, relrowsecurity AS rls_enabled,
  NOT (has_table_privilege('anon', oid, 'SELECT, INSERT, UPDATE, DELETE')
    OR has_table_privilege('authenticated', oid, 'SELECT, INSERT, UPDATE, DELETE')) AS client_blocked
FROM pg_class
WHERE relnamespace = 'public'::regnamespace
  AND relname IN ('exam_rooms','tauri_sessions','tauri_events','score_runs')
ORDER BY relname;

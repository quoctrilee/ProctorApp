-- ProctorApp Backend Schema for PostgreSQL (Supabase)
-- Run this script in Supabase Dashboard -> SQL Editor.
-- All table, column, and ENUM names match the backend Sequelize models,
-- so `sequelize.sync()` on startup remains idempotent.

BEGIN;

-- 1. ENUM types (exact Sequelize naming convention: enum_<table>_<column>)
DO $$ BEGIN
  CREATE TYPE public.enum_users_role AS ENUM ('admin');
EXCEPTION WHEN duplicate_object THEN NULL;
END $$;

DO $$ BEGIN
  CREATE TYPE public.enum_exam_rooms_status AS ENUM ('pending', 'active', 'ended');
EXCEPTION WHEN duplicate_object THEN NULL;
END $$;

DO $$ BEGIN
  CREATE TYPE public.enum_tauri_sessions_state AS ENUM ('JOINED', 'READY', 'IN_PROGRESS', 'FINISHING', 'FINISHED');
EXCEPTION WHEN duplicate_object THEN NULL;
END $$;

-- 2. Tables
CREATE TABLE IF NOT EXISTS public.users (
  id SERIAL PRIMARY KEY,
  username VARCHAR(50) NOT NULL UNIQUE,
  email VARCHAR(100) NOT NULL UNIQUE,
  password_hash VARCHAR(255) NOT NULL,
  first_name VARCHAR(50) NOT NULL,
  last_name VARCHAR(50) NOT NULL,
  phone VARCHAR(15),
  role public.enum_users_role NOT NULL DEFAULT 'admin',
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  "updatedAt" TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS public.refresh_tokens (
  id SERIAL PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES public.users(id) ON DELETE CASCADE ON UPDATE CASCADE,
  "refreshToken" VARCHAR(128) NOT NULL UNIQUE,
  expires_at TIMESTAMPTZ NOT NULL,
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  "updatedAt" TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS public.exam_rooms (
  id SERIAL PRIMARY KEY,
  code VARCHAR(10) NOT NULL UNIQUE,
  subject_name VARCHAR(100) NOT NULL,
  teacher_id INTEGER NOT NULL REFERENCES public.users(id) ON DELETE CASCADE ON UPDATE CASCADE,
  status public.enum_exam_rooms_status NOT NULL DEFAULT 'pending',
  started_at TIMESTAMPTZ,
  exam_url TEXT,
  ended_at TIMESTAMPTZ,
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  "updatedAt" TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS public.tauri_sessions (
  id UUID PRIMARY KEY,
  room_id INTEGER NOT NULL REFERENCES public.exam_rooms(id) ON DELETE CASCADE ON UPDATE CASCADE,
  student_id VARCHAR(64) NOT NULL,
  student_name VARCHAR(64) NOT NULL,
  machine_id VARCHAR(128) NOT NULL,
  token_hash CHAR(64) NOT NULL,
  chain_seed CHAR(64) NOT NULL,
  last_hash CHAR(64) NOT NULL,
  last_seq INTEGER NOT NULL DEFAULT 0 CHECK (last_seq >= 0),
  state public.enum_tauri_sessions_state NOT NULL DEFAULT 'JOINED',
  last_seen TIMESTAMPTZ,
  started_at TIMESTAMPTZ,
  ended_at TIMESTAMPTZ,
  finish_reason VARCHAR(64),
  start_requested BOOLEAN NOT NULL DEFAULT FALSE,
  end_requested BOOLEAN NOT NULL DEFAULT FALSE,
  policy JSONB NOT NULL,
  messages JSONB NOT NULL,
  event_counts JSONB NOT NULL,
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  "updatedAt" TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS public.tauri_events (
  session_id UUID NOT NULL REFERENCES public.tauri_sessions(id) ON DELETE CASCADE ON UPDATE CASCADE,
  seq INTEGER NOT NULL CHECK (seq >= 0),
  id UUID NOT NULL,
  event JSONB NOT NULL,
  hash_valid BOOLEAN NOT NULL,
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  PRIMARY KEY (session_id, seq)
);

ALTER TABLE public.exam_rooms ADD COLUMN IF NOT EXISTS monitoring_policy JSONB;
ALTER TABLE exam_rooms ADD COLUMN IF NOT EXISTS risk_config JSONB;
ALTER TABLE exam_rooms ADD COLUMN IF NOT EXISTS risk_locked BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE tauri_sessions ADD COLUMN IF NOT EXISTS risk_score JSONB;
ALTER TABLE tauri_sessions ADD COLUMN IF NOT EXISTS risk_gaps JSONB;
ALTER TABLE tauri_sessions ADD COLUMN IF NOT EXISTS evidence_stopped_at TIMESTAMPTZ;
ALTER TABLE tauri_sessions ADD COLUMN IF NOT EXISTS admission VARCHAR(16) NOT NULL DEFAULT 'approved';

CREATE TABLE IF NOT EXISTS public.score_runs (
  id UUID PRIMARY KEY,
  session_id UUID NOT NULL REFERENCES public.tauri_sessions(id) ON DELETE CASCADE ON UPDATE CASCADE,
  created_by INTEGER,
  config JSONB NOT NULL,
  inputs JSONB NOT NULL,
  result JSONB NOT NULL,
  decision JSONB,
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS score_runs_session_id_created_at ON public.score_runs (session_id, "createdAt");
ALTER TABLE public.score_runs ENABLE ROW LEVEL SECURITY;

-- 3. Indexes
CREATE INDEX IF NOT EXISTS refresh_tokens_user_id_idx
  ON public.refresh_tokens (user_id);

CREATE INDEX IF NOT EXISTS exam_rooms_teacher_id_idx
  ON public.exam_rooms (teacher_id);

CREATE INDEX IF NOT EXISTS tauri_sessions_room_id_student_id
  ON public.tauri_sessions (room_id, student_id);
CREATE INDEX IF NOT EXISTS tauri_sessions_room_id_machine_id
  ON public.tauri_sessions (room_id, machine_id);

ALTER TABLE public.tauri_events ADD COLUMN IF NOT EXISTS evidence_path TEXT;
CREATE INDEX IF NOT EXISTS tauri_events_session_type_idx
  ON public.tauri_events (session_id, (jsonb_extract_path_text(event, 'type')));

-- 4. Supabase Row Level Security (RLS)
-- Express backend connects via the Supabase `postgres` connection string (which bypasses RLS).
-- Enabling RLS with no public policies blocks direct unauthenticated/client access via Supabase Data API (PostgREST).
ALTER TABLE public.users ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.refresh_tokens ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.exam_rooms ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.tauri_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.tauri_events ENABLE ROW LEVEL SECURITY;

REVOKE ALL ON TABLE
  public.users,
  public.refresh_tokens,
  public.exam_rooms,
  public.tauri_sessions,
  public.tauri_events,
  public.score_runs
FROM anon, authenticated;

COMMIT;

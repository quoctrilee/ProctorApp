CREATE TABLE session (
  id               TEXT PRIMARY KEY,
  code             TEXT NOT NULL,
  token            TEXT NOT NULL,
  server_base_url  TEXT NOT NULL,
  ws_url           TEXT NOT NULL,
  chain_seed       TEXT NOT NULL,
  exam_json        TEXT NOT NULL,
  student_json     TEXT NOT NULL,
  policy_json      TEXT NOT NULL,
  state            TEXT NOT NULL DEFAULT 'JOINED',
  clock_offset_ms  INTEGER NOT NULL DEFAULT 0,
  joined_at        INTEGER NOT NULL,
  started_at       INTEGER,
  ended_at         INTEGER,
  finish_reason    TEXT,
  finish_synced    INTEGER NOT NULL DEFAULT 0,
  last_seq         INTEGER NOT NULL DEFAULT 0,
  last_hash        TEXT NOT NULL DEFAULT ''
);

CREATE TABLE event_outbox (
  session_id  TEXT NOT NULL REFERENCES session(id) ON DELETE CASCADE,
  seq         INTEGER NOT NULL,
  id          TEXT NOT NULL UNIQUE,
  type        TEXT NOT NULL,
  source      TEXT NOT NULL,
  severity    TEXT NOT NULL,
  ts          INTEGER NOT NULL,
  mono_ms     INTEGER NOT NULL,
  payload     TEXT NOT NULL,
  prev_hash   TEXT NOT NULL,
  hash        TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'PENDING',
  attempts    INTEGER NOT NULL DEFAULT 0,
  last_error  TEXT,
  sent_at     INTEGER,
  PRIMARY KEY (session_id, seq)
);

CREATE INDEX idx_outbox_pending ON event_outbox(session_id, status, seq);

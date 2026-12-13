CREATE TABLE library (
    singleton BIGINT PRIMARY KEY, schema_version BIGINT NOT NULL,
    owner TEXT NOT NULL, device TEXT NOT NULL, settings BYTEA NOT NULL,
    analysis_scope TEXT,
    generation BIGINT NOT NULL, pull_cursor BIGINT NOT NULL,
    last_sync BIGINT, sync_error TEXT, devices BIGINT NOT NULL, pending_devices BIGINT NOT NULL
);
CREATE TABLE records (
    id TEXT PRIMARY KEY, kind TEXT NOT NULL, parent TEXT, version TEXT NOT NULL,
    base TEXT, dirty BOOLEAN NOT NULL, changed BIGINT NOT NULL, seq BIGINT NOT NULL,
    deleted BOOLEAN NOT NULL, session_key TEXT, actor TEXT, occurred BIGINT, status TEXT,
    explicit_rule BOOLEAN NOT NULL, only_here BOOLEAN NOT NULL, title TEXT NOT NULL, topic TEXT NOT NULL,
    searchable TEXT NOT NULL, content BYTEA NOT NULL, compressed BOOLEAN NOT NULL, digest BYTEA NOT NULL
);
CREATE INDEX outbound ON records(dirty, seq);
CREATE INDEX collection ON records(kind, deleted, changed);
CREATE INDEX members ON records(parent, kind, deleted, occurred);
CREATE INDEX timeline ON records(session_key, kind, deleted, occurred);
CREATE INDEX advice ON records(kind, deleted, status, explicit_rule);
CREATE SEARCH INDEX memory_words ON records(searchable) WITH (analyzer = 'cjk_ngram');
CREATE TABLE index_queue (
    id TEXT PRIMARY KEY, version TEXT NOT NULL, seq BIGINT NOT NULL
);
CREATE INDEX pending_order ON index_queue(seq);
CREATE TABLE analysis_queue (
    event_id TEXT PRIMARY KEY, version TEXT NOT NULL, priority DOUBLE PRECISION NOT NULL,
    attempts BIGINT NOT NULL, next_at BIGINT NOT NULL
);
CREATE INDEX analysis_order ON analysis_queue(next_at);
CREATE TABLE recalls (
    id TEXT PRIMARY KEY, session_key TEXT NOT NULL, experience TEXT, action_id TEXT,
    feedback TEXT, expanded BOOLEAN NOT NULL, recorded_at BIGINT NOT NULL,
    fingerprint BYTEA NOT NULL, content BYTEA NOT NULL
);
CREATE INDEX recall_chain ON recalls(experience, session_key, recorded_at);
CREATE INDEX recall_action ON recalls(action_id, expanded);
CREATE TABLE capacity (
    probe TEXT PRIMARY KEY, object_id TEXT NOT NULL, measured_at BIGINT NOT NULL, sample BYTEA NOT NULL
);
CREATE INDEX capacity_object ON capacity(object_id, measured_at);

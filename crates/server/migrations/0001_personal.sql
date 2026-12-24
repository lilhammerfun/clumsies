-- This schema does not modify a pre-existing Clumsies installation.
CREATE SCHEMA IF NOT EXISTS personal;
CREATE TABLE IF NOT EXISTS personal.accounts (
    id uuid PRIMARY KEY,
    username text NOT NULL UNIQUE,
    password_hash text,
    existing_user_id text UNIQUE,
    cursor bigint NOT NULL DEFAULT 0 CHECK (cursor >= 0),
    privacy_cursor bigint NOT NULL DEFAULT 0 CHECK (privacy_cursor >= 0),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS personal.identities (
    issuer text NOT NULL,
    subject text NOT NULL,
    account uuid NOT NULL REFERENCES personal.accounts(id) ON DELETE CASCADE,
    PRIMARY KEY (issuer, subject)
);
CREATE TABLE IF NOT EXISTS personal.signins (
    id uuid PRIMARY KEY,
    state_hash text NOT NULL UNIQUE,
    proof_hash text NOT NULL,
    nonce text NOT NULL,
    verifier text NOT NULL,
    claimed boolean NOT NULL DEFAULT false,
    failed boolean NOT NULL DEFAULT false,
    account uuid REFERENCES personal.accounts(id) ON DELETE CASCADE,
    expires_at timestamptz NOT NULL
);
CREATE TABLE IF NOT EXISTS personal.sessions (
    token_hash text PRIMARY KEY,
    account uuid NOT NULL REFERENCES personal.accounts(id) ON DELETE CASCADE,
    expires_at timestamptz NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_expiry ON personal.sessions(expires_at);
CREATE TABLE IF NOT EXISTS personal.attempts (
    name_hash text PRIMARY KEY,
    hits integer NOT NULL,
    until_at timestamptz NOT NULL
);
CREATE TABLE IF NOT EXISTS personal.devices (
    account uuid NOT NULL REFERENCES personal.accounts(id) ON DELETE CASCADE,
    id uuid NOT NULL,
    acknowledged bigint NOT NULL,
    seen_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (account,id)
);
-- Only the latest representation per object is kept. A deletion replaces the
-- payload with a content-free tombstone, even for devices that are offline.
CREATE TABLE IF NOT EXISTS personal.records (
    account uuid NOT NULL REFERENCES personal.accounts(id) ON DELETE CASCADE,
    id uuid NOT NULL,
    version uuid NOT NULL,
    seq bigint NOT NULL,
    kind text NOT NULL,
    parent uuid,
    erased boolean NOT NULL,
    sources uuid[] NOT NULL,
    body bytea NOT NULL,
    PRIMARY KEY (account,id),
    UNIQUE (account,seq)
);
CREATE INDEX IF NOT EXISTS records_parent ON personal.records(account,parent);
CREATE INDEX IF NOT EXISTS records_evidence ON personal.records USING gin(sources);

CREATE TABLE IF NOT EXISTS personal.schema_versions (
    version integer PRIMARY KEY,
    installed_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO personal.schema_versions(version) VALUES (1) ON CONFLICT DO NOTHING;

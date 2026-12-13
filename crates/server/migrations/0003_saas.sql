-- Sessions from the previous version remain valid. Its unfinished login
-- attempts cannot be redeemed without the provider and loopback receipt.
ALTER TABLE personal.accounts ADD COLUMN IF NOT EXISTS email text UNIQUE;
ALTER TABLE personal.signins ADD COLUMN IF NOT EXISTS provider text;
ALTER TABLE personal.signins ADD COLUMN IF NOT EXISTS port integer;
ALTER TABLE personal.signins ADD COLUMN IF NOT EXISTS receipt_hash text;
CREATE INDEX IF NOT EXISTS signin_expiry ON personal.signins(expires_at);

CREATE TABLE IF NOT EXISTS personal.email_codes (
    id uuid PRIMARY KEY,
    email text NOT NULL UNIQUE,
    digest bytea NOT NULL,
    attempts integer NOT NULL DEFAULT 0,
    expires_at timestamptz NOT NULL
);
CREATE TABLE IF NOT EXISTS personal.email_sends (
    recipient text NOT NULL,
    sent_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS email_sends_time ON personal.email_sends(sent_at);
CREATE INDEX IF NOT EXISTS email_sends_recipient ON personal.email_sends(recipient,sent_at);
INSERT INTO personal.schema_versions(version) VALUES (3) ON CONFLICT DO NOTHING;

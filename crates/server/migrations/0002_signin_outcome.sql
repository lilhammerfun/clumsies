-- An OIDC provider can verify the person even if registration is closed.
-- Send only the reason category to the client that holds the proof.
ALTER TABLE personal.signins ADD COLUMN IF NOT EXISTS failure_code text
    CHECK (failure_code IN ('forbidden', 'unavailable', 'unauthorized'));
INSERT INTO personal.schema_versions(version) VALUES (2) ON CONFLICT DO NOTHING;

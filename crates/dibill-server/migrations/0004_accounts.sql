-- Accounts with an emailed one-time code (ADR 0011).

CREATE TABLE users (
    id         UUID PRIMARY KEY,
    -- Trimmed and lowercased.
    email      TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Null until the device signs in. Kept after signing out, so its ops still have an author.
ALTER TABLE devices ADD COLUMN user_id UUID REFERENCES users (id) ON DELETE SET NULL;
-- Null once signed out: the session is over, the device stays.
ALTER TABLE devices ALTER COLUMN token_hash DROP NOT NULL;
CREATE INDEX devices_user ON devices (user_id);

-- The code an email can sign in with now: at most one, asking again replaces it.
CREATE TABLE sign_in_codes (
    email      TEXT PRIMARY KEY,
    -- HMAC with the server's secret: a plain hash of 6 digits is easily reversed.
    code_hash  BYTEA NOT NULL,
    attempts   INTEGER NOT NULL DEFAULT 0,
    expires_at TIMESTAMPTZ NOT NULL
);

-- Codes asked for in the last 24 hours, for the limits. HMACs, not the values themselves.
CREATE TABLE sign_in_requests (
    id         BIGSERIAL PRIMARY KEY,
    email_hash BYTEA NOT NULL,
    ip_hash    BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX sign_in_requests_time ON sign_in_requests (created_at);

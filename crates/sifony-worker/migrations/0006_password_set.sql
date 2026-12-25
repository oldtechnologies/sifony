-- Track whether user has set a local password (0 for OAuth-only accounts until they set one).
ALTER TABLE users ADD COLUMN has_password INTEGER NOT NULL DEFAULT 1;

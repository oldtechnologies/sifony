-- Widen users.role CHECK constraint to support 'user', 'dev', 'qa', and 'admin'.
-- D1 runs migrations inside a transaction where PRAGMA foreign_keys is a no-op,
-- so preserve child rows (sessions, email_otps) explicitly before dropping users
-- and recreate the partial unique indexes afterwards.

CREATE TABLE sessions_bak AS SELECT * FROM sessions;
CREATE TABLE email_otps_bak AS SELECT * FROM email_otps;

CREATE TABLE users_new (
    id TEXT PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'user' CHECK (role IN ('user', 'dev', 'qa', 'admin')),
    created_at INTEGER NOT NULL,
    full_name TEXT NOT NULL DEFAULT '',
    username TEXT,
    google_sub TEXT,
    google_email TEXT,
    github_id TEXT,
    github_login TEXT,
    username_changed INTEGER NOT NULL DEFAULT 0,
    has_password INTEGER NOT NULL DEFAULT 1,
    email_verified INTEGER NOT NULL DEFAULT 0
);

INSERT INTO users_new (
    id, email, password_hash, role, created_at,
    full_name, username, google_sub, google_email,
    github_id, github_login, username_changed, has_password, email_verified
)
SELECT
    id, email, password_hash, role, created_at,
    full_name, username, google_sub, google_email,
    github_id, github_login, username_changed, has_password, email_verified
FROM users;

DROP TABLE users;
ALTER TABLE users_new RENAME TO users;

INSERT INTO sessions SELECT * FROM sessions_bak;
INSERT INTO email_otps SELECT * FROM email_otps_bak;
DROP TABLE sessions_bak;
DROP TABLE email_otps_bak;

CREATE UNIQUE INDEX IF NOT EXISTS idx_users_username
    ON users (username) WHERE username IS NOT NULL AND username != '';
CREATE UNIQUE INDEX IF NOT EXISTS idx_users_google_sub
    ON users (google_sub) WHERE google_sub IS NOT NULL AND google_sub != '';
CREATE UNIQUE INDEX IF NOT EXISTS idx_users_github_id
    ON users (github_id) WHERE github_id IS NOT NULL AND github_id != '';

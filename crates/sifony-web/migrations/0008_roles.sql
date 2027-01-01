-- Widen users.role CHECK constraint to support 'user', 'dev', 'qa', and 'admin'.
-- SQLite cannot alter CHECK constraints in place, so rebuild the table inside a transaction.

PRAGMA foreign_keys = OFF;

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

PRAGMA foreign_keys = ON;

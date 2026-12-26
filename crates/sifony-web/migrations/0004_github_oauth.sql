-- Add GitHub OAuth linking columns to users table.
ALTER TABLE users ADD COLUMN github_id TEXT;
ALTER TABLE users ADD COLUMN github_login TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_users_github_id
    ON users (github_id) WHERE github_id IS NOT NULL AND github_id != '';

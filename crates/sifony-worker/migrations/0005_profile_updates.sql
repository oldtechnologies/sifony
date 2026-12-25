-- Track one-time lifetime username edit flag.
ALTER TABLE users ADD COLUMN username_changed INTEGER NOT NULL DEFAULT 0;

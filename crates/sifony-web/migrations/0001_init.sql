-- Privacy-first daily aggregated telemetry for Sifony.
-- Zero PII, zero IP addresses, zero raw event payloads, zero cookies.

CREATE TABLE IF NOT EXISTS events_daily (
    day TEXT NOT NULL,            -- YYYY-MM-DD (UTC)
    component TEXT NOT NULL,      -- web | cli-rust | cli-py | vscode | hermes | hook
    version TEXT NOT NULL,        -- e.g. 0.1.4 or unknown
    os TEXT NOT NULL,             -- macos | linux | windows | web | unknown
    event TEXT NOT NULL,          -- page_view | download | hook_call | record_ok | error ...
    error_type TEXT NOT NULL,     -- "" or allowlisted compact bucket (no messages/paths)
    count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (day, component, version, os, event, error_type)
);

CREATE INDEX IF NOT EXISTS idx_events_daily_day
    ON events_daily (day);

CREATE INDEX IF NOT EXISTS idx_events_daily_component_error
    ON events_daily (component, error_type)
    WHERE error_type != '';

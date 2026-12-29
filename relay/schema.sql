CREATE TABLE IF NOT EXISTS registrations (
    email TEXT NOT NULL,
    reg_id TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    p256dh TEXT NOT NULL,
    auth TEXT NOT NULL,
    retry_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (email, reg_id)
);

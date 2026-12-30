-- SPDX-FileCopyrightText: 2026 Achmad Mahardi
--
-- SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

CREATE TABLE IF NOT EXISTS registrations (
    account TEXT NOT NULL,
    reg_id TEXT NOT NULL,
    endpoint_tag TEXT NOT NULL,
    sealed TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    retry_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account, reg_id)
);
CREATE INDEX IF NOT EXISTS registration_expiry ON registrations(expires_at);

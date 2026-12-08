-- Schema for the local debug database.
-- Inferred from the sqlx queries in server/src; applied by dev_tools/db_start on first init
-- and by dev_tools/db_reset. Keep in sync when queries change.

CREATE TABLE IF NOT EXISTS users (
    user_id  BIGINT PRIMARY KEY,
    username TEXT   NOT NULL
);

CREATE TABLE IF NOT EXISTS channels (
    id      BIGSERIAL PRIMARY KEY,
    name    TEXT      NOT NULL UNIQUE,
    private BOOLEAN   NOT NULL DEFAULT false
);

CREATE TABLE IF NOT EXISTS channel_members (
    channel_id BIGINT  NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    user_id    BIGINT  NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    access     BOOLEAN NOT NULL DEFAULT true,
    PRIMARY KEY (channel_id, user_id)
);

CREATE TABLE IF NOT EXISTS messages (
    id         BIGSERIAL PRIMARY KEY,
    author_id  BIGINT    NOT NULL REFERENCES users (user_id),
    channel_id BIGINT    NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    content    TEXT      NOT NULL,
    timestamp  TIMESTAMP NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS messages_channel_timestamp_idx ON messages (channel_id, timestamp DESC);

-- Seed: one public channel so a fresh client has somewhere to talk.
INSERT INTO channels (name, private) VALUES ('general', false) ON CONFLICT (name) DO NOTHING;

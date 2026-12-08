#!/bin/bash
# Shared settings for the local debug database. Sourced by db_start / db_stop / db_reset / db_psql.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

PG_BIN="${PG_BIN:-/opt/homebrew/opt/postgresql@17/bin}"
DB_DIR="$ROOT/.dev-db"
PGDATA="$DB_DIR/data"
DB_LOG="$DB_DIR/postgres.log"
DB_PORT="${KANALIS_DB_PORT:-5433}"   # not 5432, to avoid clashing with any other local postgres
DB_NAME="kanalis"
DB_USER="kanalis"

export PGDATA

if [[ ! -x "$PG_BIN/postgres" ]]; then
    echo "postgres not found in $PG_BIN. Install it with: brew install postgresql@17" >&2
    exit 1
fi

pg_running() {
    "$PG_BIN/pg_ctl" status -D "$PGDATA" >/dev/null 2>&1
}

# invsys — terminal client for Inventory Suite

A keyboard-only TUI (ratatui) that works **alongside the web app**. It talks to
the same FastAPI backend over the same `/api/*` endpoints, so both frontends
read and change the same database with the same validation, the same login,
and the same activity audit log. Nothing here touches SQLite directly.

```
React web app ─┐
               ├─ HTTPS /api/* ─→ FastAPI ─→ SQLite (normal or demo DB)
invsys (TUI)  ─┘
```

## Quick start

```sh
# 1. Start the backend as usual (prints the admin passkey and the TLS
#    certificate's SHA-256 fingerprint on first run):
cd frontend && npm run backend

# 2. Check connectivity (exit 0 ok, 1 bad config, 3 unreachable):
cd tui
cargo run -p invsys -- --server https://localhost:8000 \
    --cert-fingerprint "AB:CD:…:EF" ping

# 3. Launch:
cargo run -p invsys -- --server https://localhost:8000 \
    --cert-fingerprint "AB:CD:…:EF" --user admin
```

Add `--demo` to use the demo database (same as the web app's demo toggle).
`openssl x509 -in backend/data/certs/inventory-cert.pem -noout -fingerprint -sha256`
prints the fingerprint again later; any of `AB:CD:…`, `abcd…` or the full openssl
line is accepted.

### Configuration

Precedence: flag > environment variable > config file > default.

| Flag | Env | `config.toml` key | Default |
|---|---|---|---|
| `--server` | `INVSYS_SERVER` | `server` | `https://localhost:8000` |
| `--cert-fingerprint` | `INVSYS_CERT_FINGERPRINT` | `cert_fingerprint` | system CA roots |
| `--demo` | `INVSYS_DEMO` | `demo` | `false` |
| `--user` | `INVSYS_USER` | `username` | — |
| `--config` | `INVSYS_CONFIG` | — | `~/.config/invsys/config.toml` |
| — | — | `reports_dir` | `~/invsys-reports` |
| — | `NO_COLOR` | `color = false` | colour on |
| — | — | `timeout_secs` | `10` |

```toml
# ~/.config/invsys/config.toml
server = "https://192.168.1.10:8000"
cert_fingerprint = "3C:B0:EC:80:…:46:15"
username = "nz"
```

`invsys config` prints the effective settings and file locations. Logs go to
`~/.local/state/invsys/invsys.log` (never to the terminal); set
`INVSYS_LOG=debug` for request-level detail.

## Screens

```
1 Inventory   1 Items           Item maintenance: add/edit/delete, 3 tabs
              2 Adjustments     Receipt / Issue / Adjust(+) / Sale / Liquidation
              3 Item Inquiry    On-hand + full movement history
              4 Stock Status    Logistics grid; F3 short-only; F6 export
2 Purchasing  1 Vendors         Vendor maintenance
              2 Orders/Receiving  Check in (F7) + process (F8) order lines
              3 Reorder Report  Stock Status pre-filtered to short items
9 Exit
```

Type a path quickly (`1` `1`) to jump straight to a screen. `F1` shows every key.

## Keys

Every F-key has a Ctrl alias because tmux and some SSH clients swallow F-keys.
All bindings live in `crates/inv-tui/src/keymap.rs`.

| Key | Alias | Action |
|---|---|---|
| F1 | Ctrl+G | Help |
| F2 | Ctrl+L | Lookup on the current key field |
| F3 | Ctrl+T | Toggle filter |
| F4 | Ctrl+R | Refresh from server |
| F5 | Ctrl+O | Next tab (or Alt+1..9) |
| F6 | Ctrl+E | Export report to `reports_dir` |
| F7 / F8 | Ctrl+K / Ctrl+P | Check in / process an order line |
| F10 | Ctrl+S | Save / post |
| Esc | | Back (asks before discarding changes) |
| PgUp/PgDn | | Previous/next record (Ctrl+PgUp/PgDn: first/last) |
| Ctrl+N / Ctrl+D | | New / delete record |
| Ctrl+U | | Clear field |
| Ctrl+Q, Ctrl+C | | Quit |

## Working alongside the web app

- **Same rules.** Every write goes through the endpoint the web app uses, so the
  backend's validation, login check and audit log apply equally. Writes show up
  in Activity under the TUI user's name.
- **Fresh data.** Screens reload master files when opened; F4 refreshes.
- **Edit conflicts.** The backend has no row versions, so before saving an item
  or vendor the TUI re-reads the server's copy. If someone changed it since you
  loaded it (from the web or another terminal) you get *"changed by another
  user — reload? (Y/N)"*. Y loads their version; N keeps yours, and the next
  F10 overwrites. A narrow race remains between that check and the write; a
  backend `updated_at`/version check would close it.
- **Network drops.** A failed request opens a "Server unavailable" dialog;
  F10 retries the same request and nothing you typed is lost. An expired
  session prompts for your passkey, then retries what you were doing.

## Architecture

```
crates/inv-core   pure domain: Money (i64 cents), Qty (i64 thousandths),
                  validated ids, posting rules. No IO.
crates/inv-api    typed HTTPS client; the only place JSON floats become
                  Money/Qty. Certificate pinning (rustls).
crates/inv-tui    Elm loop: AppState::update(Msg) -> Vec<Cmd> is pure;
                  runtime.rs runs Cmds as tokio tasks; view.rs draws.
crates/invsys     binary: clap, config, file logging, terminal guard.
```

Dependencies point one way only: `invsys → inv-tui → inv-api → inv-core`.

### Relationship to `docs/SPEC.md`

This client follows the spec's interaction model, Rust stack, code rules and
test layers, with one deliberate change: **`inv-db`/sqlx/PostgreSQL is replaced
by `inv-api`**, so the TUI and the web app share the existing backend and
database rather than each owning a schema. As a result:

| SPEC item | Here |
|---|---|
| sqlx / migrations / roles / ledger triggers | Not applicable: the backend owns storage and integrity. |
| `row_version` optimistic locking | Emulated by comparing record contents before save (see above). |
| Batch adjustment posting in one transaction | Lines post one at a time; no batch endpoint exists. A session log shows what posted. |
| POS, customers, transfers, physical count, multi-store | Not built: the backend has no endpoints for them. |
| `init` / `migrate` / `verify` / `seed` / import / export subcommands | Replaced by `ping` and `config`. |
| Item #: `[A-Z0-9._-]{1,20}`, upper-case | Free text up to 40 chars, case preserved, to match existing data (e.g. `190`). |
| Extra deps beyond the SPEC list | `reqwest` (HTTP), `rustls` + `sha2` (cert pinning), `futures-util` (event stream). |

## Development

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings   # pedantic; unwrap/expect/panic/indexing denied
cargo test --workspace                                  # unit, update() and 80x24 snapshot tests
cargo insta review                                      # after intentional UI changes
```

End-to-end tests against a running backend are skipped unless configured.
They create and delete a `TUI-TEST-*` item, so use the demo DB or a scratch copy:

```sh
INVSYS_LIVE_SERVER=https://127.0.0.1:8000 INVSYS_LIVE_FINGERPRINT=… \
INVSYS_LIVE_PASSKEY=… INVSYS_LIVE_DEMO=1 \
cargo test -p inv-tui --test live_backend -- --test-threads=1
```

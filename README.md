# Inventory Suite

Inventory Suite is a full-stack inventory and order management app built with a React + Vite frontend, a FastAPI backend, and SQLite storage.

## Features

- Item, vendor, stock, and order management
- Order check-in that adds received quantities to stock
- Stock removal for sales or liquidation
- Dashboard metrics, backorder tracking, and monthly sales summary
- Database-wide search
- User login, settings, and theme support
- Terminal-style CLI for inventory operations

## User documentation

- [User Guide](docs/USER_GUIDE.md): navigation and everyday inventory, orders, and requests workflows.
- [Support Guide](docs/SUPPORT.md): common access, search, stock, and service troubleshooting.

## Terminal client

[`tui/`](tui/README.md) contains `invsys`, a keyboard-only terminal frontend written in Rust. It uses the same `/api` endpoints as the web app, so both can be used at the same time against the same database.

```bash
cd tui
cargo run -p invsys -- --server https://localhost:8000 --cert-fingerprint "<SHA-256 printed by the backend>"
```

## Development

Backend:

```bash
cd backend
python -m venv .venv
source .venv/bin/activate
pip install -r requirements.txt
npm run backend  # from frontend/ creates/uses the TLS certificate and prints the admin passkey
```

Frontend development:

```bash
cd frontend
npm install
npm run dev
```

Production LAN build:

```bash
cd frontend
npm run build
```

Then run the backend. Clients should open `https://<host-ip>:8000`. The first backend run prints a temporary admin passkey and TLS certificate fingerprint. The admin account must create all other user accounts from **Settings → User Management**; self-registration from the sign-in panel is disabled.

The frontend uses `/api` routes and is configured for Vite's dev proxy in development. SQLite stores data at `backend/data/inventory.db`, and writes are protected by per-request sessions, WAL mode, and a 30 second busy timeout.
EOF

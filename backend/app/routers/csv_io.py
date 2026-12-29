import csv
import io
import json
from datetime import datetime

from fastapi import APIRouter, Depends, HTTPException, Request
from fastapi.responses import Response
from sqlalchemy import text
from sqlalchemy.orm import Session

from .. import models
from ..audit import log_activity
from ..auth import require_admin
from ..db import get_db

router = APIRouter(prefix="/csv", tags=["csv"])

# Tables that users can see in the UI. Export is available for all of them;
# import is limited to data tables so credentials and audit history cannot be
# rewritten from a spreadsheet.
EXPORT_TABLES = {
    "products": "Items page",
    "vendors": "Vendors page",
    "stock": "Stock page",
    "orders": "Orders page",
    "order_items": "Orders page",
    "requests": "Requests page",
    "movements": "Stock movements",
    "locations": "Settings locations",
    "users": "Settings users (passkeys excluded)",
    "activity_logs": "Activity page (export only)",
}
IMPORT_TABLES = {name for name in EXPORT_TABLES if name not in {"users", "activity_logs"}}
# Never export credential material.
EXCLUDED_COLUMNS = {"users": {"passkey_hash"}}


def _table(table_name: str, allow_import: bool = False):
    allowed = IMPORT_TABLES if allow_import else EXPORT_TABLES
    if table_name not in allowed:
        raise HTTPException(status_code=404, detail="Table does not support CSV export" if not allow_import else "Table does not support CSV import")
    return models.Base.metadata.tables[table_name]


def _encode(value):
    if value is None:
        return ""
    if isinstance(value, bool):
        return "true" if value else "false"
    if hasattr(value, "isoformat"):
        return value.isoformat()
    if isinstance(value, (dict, list)):
        return json.dumps(value)
    return value


def _decode(column, raw, row_number):
    if raw is None:
        return None
    value = raw.strip() if isinstance(raw, str) else raw
    type_name = str(column.type).upper()
    if value == "":
        return "" if type_name in {"TEXT", "VARCHAR", "STRING"} or type_name.startswith("VARCHAR") else None
    try:
        if type_name in {"INTEGER", "BIGINT", "SMALLINT"}:
            return int(value)
        if type_name in {"FLOAT", "REAL", "NUMERIC", "DECIMAL"}:
            return float(value)
        if type_name == "BOOLEAN":
            lowered = value.lower()
            if lowered in {"true", "1", "yes"}:
                return True
            if lowered in {"false", "0", "no"}:
                return False
            raise ValueError(f"invalid boolean '{value}'")
        if type_name in {"DATETIME", "TIMESTAMP", "DATE"}:
            return datetime.fromisoformat(value.replace("Z", "+00:00"))
        if type_name == "JSON":
            return json.loads(value)
    except (ValueError, TypeError) as exc:
        raise HTTPException(status_code=400, detail=f"Row {row_number}, column {column.name}: {exc}")
    return value


@router.get("/tables")
def csv_tables(admin=Depends(require_admin)):
    return {
        "export": sorted(EXPORT_TABLES),
        "import": sorted(IMPORT_TABLES),
    }


@router.get("/{table_name}/export")
def export_csv(table_name: str, db: Session = Depends(get_db), admin=Depends(require_admin)):
    table = _table(table_name)
    excluded = EXCLUDED_COLUMNS.get(table_name, set())
    columns = [column.name for column in table.columns if column.name not in excluded]
    quoted = ", ".join(f'"{name}"' for name in columns)
    rows = db.execute(text(f'SELECT {quoted} FROM "{table_name}"')).mappings().all()

    buffer = io.StringIO()
    writer = csv.writer(buffer)
    writer.writerow(columns)
    for row in rows:
        writer.writerow([_encode(row[name]) for name in columns])

    log_activity(db, "csv.export", user=admin, entity_type="table", detail=f"exported {len(rows)} rows from {table_name}", status="success")
    db.commit()
    return Response(
        content=buffer.getvalue(),
        media_type="text/csv",
        headers={"Content-Disposition": f'attachment; filename="{table_name}.csv"'},
    )


@router.post("/{table_name}/import")
async def import_csv(table_name: str, request: Request, db: Session = Depends(get_db), admin=Depends(require_admin)):
    table = _table(table_name, allow_import=True)
    # The CSV is posted as the raw request body (text/csv), so no multipart
    # parser dependency is required.
    raw = await request.body()
    try:
        content = raw.decode("utf-8-sig")
    except UnicodeDecodeError:
        raise HTTPException(status_code=400, detail="CSV must be UTF-8 encoded")

    reader = csv.DictReader(io.StringIO(content))
    if not reader.fieldnames:
        raise HTTPException(status_code=400, detail="CSV has no header row")
    columns = {column.name: column for column in table.columns}
    pk = list(table.primary_key.columns)[0].name
    unknown = [name for name in reader.fieldnames if name and name not in columns]
    if unknown:
        raise HTTPException(status_code=400, detail=f"Unknown columns: {', '.join(unknown)}")

    inserted = 0
    updated = 0
    try:
        for row_number, row in enumerate(reader, start=2):
            values = {}
            for name, raw_value in row.items():
                if name is None:
                    continue
                values[name] = _decode(columns[name], raw_value, row_number)
            if not any(value not in (None, "") for value in values.values()):
                continue
            pk_value = values.get(pk)
            existing = None
            if pk_value not in (None, ""):
                existing = db.execute(text(f'SELECT "{pk}" FROM "{table_name}" WHERE "{pk}" = :pk'), {"pk": pk_value}).first()
            if existing:
                assignments = ", ".join(f'"{name}" = :{name}' for name in values if name != pk)
                if assignments:
                    db.execute(
                        text(f'UPDATE "{table_name}" SET {assignments} WHERE "{pk}" = :_pk'),
                        {**{name: value for name, value in values.items() if name != pk}, "_pk": pk_value},
                    )
                updated += 1
            else:
                names = list(values)
                placeholders = ", ".join(f":{name}" for name in names)
                quoted = ", ".join(f'"{name}"' for name in names)
                db.execute(text(f'INSERT INTO "{table_name}" ({quoted}) VALUES ({placeholders})'), values)
                inserted += 1
        db.commit()
    except HTTPException:
        db.rollback()
        raise
    except Exception as exc:
        db.rollback()
        raise HTTPException(status_code=400, detail=f"Import failed near row {row_number}: {exc}")

    log_activity(db, "csv.import", user=admin, entity_type="table", detail=f"imported {table_name}: {inserted} inserted, {updated} updated", status="success")
    db.commit()
    return {"status": "imported", "table": table_name, "inserted": inserted, "updated": updated}

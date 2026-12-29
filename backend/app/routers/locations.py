from fastapi import APIRouter, Depends, HTTPException
from sqlalchemy import func
from sqlalchemy.orm import Session

from .. import models, schemas
from ..auth import require_admin
from ..db import get_db

router = APIRouter(prefix="/locations", tags=["locations"])


@router.get("", response_model=list[schemas.LocationRead])
def list_locations(db: Session = Depends(get_db)):
    return db.query(models.Location).order_by(models.Location.name).all()


@router.post("", response_model=schemas.LocationRead, status_code=201)
def create_location(payload: schemas.LocationCreate, db: Session = Depends(get_db), admin=Depends(require_admin)):
    name = payload.name.strip()
    if not name:
        raise HTTPException(status_code=400, detail="Location name is required")
    exists = db.query(models.Location).filter(func.lower(models.Location.name) == name.lower()).first()
    if exists:
        raise HTTPException(status_code=400, detail="Location already exists")
    location = models.Location(name=name)
    db.add(location)
    db.commit()
    db.refresh(location)
    return location


@router.put("/{location_id}", response_model=schemas.LocationRead)
def update_location(location_id: int, payload: schemas.LocationCreate, db: Session = Depends(get_db), admin=Depends(require_admin)):
    location = db.get(models.Location, location_id)
    if not location:
        raise HTTPException(status_code=404, detail="Location not found")
    name = payload.name.strip()
    if not name:
        raise HTTPException(status_code=400, detail="Location name is required")
    exists = (
        db.query(models.Location)
        .filter(func.lower(models.Location.name) == name.lower(), models.Location.id != location_id)
        .first()
    )
    if exists:
        raise HTTPException(status_code=400, detail="Location already exists")
    location.name = name
    db.commit()
    db.refresh(location)
    return location


@router.delete("/{location_id}")
def delete_location(location_id: int, db: Session = Depends(get_db), admin=Depends(require_admin)):
    location = db.get(models.Location, location_id)
    if not location:
        raise HTTPException(status_code=404, detail="Location not found")
    # Products keep their other data; their location simply becomes unassigned.
    db.query(models.Product).filter(models.Product.location_id == location_id).update(
        {models.Product.location_id: None}, synchronize_session=False
    )
    db.delete(location)
    db.commit()
    return {"status": "deleted"}

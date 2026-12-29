from datetime import datetime
from typing import List, Optional

from pydantic import BaseModel, ConfigDict, Field


class LocationCreate(BaseModel):
    name: str


class LocationRead(LocationCreate):
    model_config = ConfigDict(from_attributes=True)

    id: int
    created_at: Optional[datetime] = None


class ProductCreate(BaseModel):
    sku: str
    name: str
    category: str = ""
    description: str = ""
    unit: str = "each"
    price: float = 0
    cost: float = 0
    expected_margin: float = 0
    required_backstock: float = 0
    order_overhead_days: float = 0
    order_overhead_months: float = 0
    duplicate_item_numbers: List[str] = []
    vendor_id: int
    vendor_item_id: str = ""
    location_id: Optional[int] = None


class ProductRead(ProductCreate):
    model_config = ConfigDict(from_attributes=True)

    id: int
    vendor_id: Optional[int] = None
    last_price: Optional[float] = None
    location: Optional[LocationRead] = None
    created_at: Optional[datetime] = None


class VendorCreate(BaseModel):
    name: str
    contact_name: str = ""
    email: str = ""
    phone: str = ""
    address: str = ""
    notes: str = ""


class VendorRead(VendorCreate):
    model_config = ConfigDict(from_attributes=True)

    id: int
    created_at: Optional[datetime] = None


class UserCreate(BaseModel):
    name: str
    username: str
    email: str = ""
    theme: str = "dark"
    # Seconds of inactivity before logout, between 30 seconds and 30 minutes.
    idle_timeout_seconds: Optional[int] = Field(default=None, ge=30, le=1800)


class UserRead(UserCreate):
    model_config = ConfigDict(from_attributes=True)

    id: int
    is_admin: bool = False
    idle_timeout_seconds: int = 300
    failed_login_attempts: int = 0
    locked_at: Optional[datetime] = None
    created_at: Optional[datetime] = None


class MovementCreate(BaseModel):
    movement_type: str
    product_id: int
    quantity: float
    reference: str = ""


class MovementRead(MovementCreate):
    model_config = ConfigDict(from_attributes=True)

    id: int
    created_at: Optional[datetime] = None


class StockRead(BaseModel):
    product_id: int
    on_hand: float
    reserved: float
    product_sku: str
    product_name: str


class StockAdjustment(BaseModel):
    product_sku: str
    quantity: float
    reason: str = "sale"
    liquidated: bool = False


class OrderItemCreate(BaseModel):
    item_number: str
    quantity: float = 1
    expected_arrival_date: Optional[datetime] = None
    unit_cost: Optional[float] = None


class OrderItemRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    product_id: int
    product_sku: str
    product_name: str
    product_vendor_item_id: str = ""
    quantity: float
    expected_arrival_date: Optional[datetime] = None
    checked_in: bool = False
    checked_in_by: str = ""
    checked_in_at: Optional[datetime] = None
    processed: bool = False
    processed_by: str = ""
    processed_at: Optional[datetime] = None
    unit_cost: float = 0


class OrderCreate(BaseModel):
    placed_by: str
    vendor_id: Optional[int] = None
    tracking_number: str = ""
    items: List[OrderItemCreate]
    order_date: Optional[datetime] = None


class OrderRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    placed_by: str
    order_date: Optional[datetime] = None
    vendor_id: Optional[int] = None
    vendor_name: Optional[str] = None
    tracking_number: str = ""
    total_cost: float = 0
    status: str = "open"
    fulfilled: bool = False
    created_at: Optional[datetime] = None
    items: List[OrderItemRead] = []


class LogisticsItem(BaseModel):
    product_id: int
    sku: str
    name: str
    vendor_name: Optional[str] = None
    on_hand: float = 0
    required_backstock: float = 0
    shortage: float = 0
    order_overhead_days: float = 0
    order_overhead_months: float = 0
    cost: float = 0
    price: float = 0
    expected_margin: float = 0
    current_margin: Optional[float] = None
    needs_markup: bool = False
    status: str
    urgency: float = 1
    order_quantity: float = 0
    slow_order: bool = False
    priority_score: float = 0

class RequestItemCreate(BaseModel):
    product_id: int
    quantity: float = 1


class RequestItemRead(RequestItemCreate):
    product_id: int
    quantity: float
    vendor_id: Optional[int] = None
    sku: str = ""
    name: str = ""
    vendor_name: Optional[str] = None
    vendor_item_id: str = ""
    item_status: str = ""
    urgency: float = 0
    priority_score: float = 0


class RequestCreate(BaseModel):
    opened_by: str
    items: List[RequestItemCreate]
    separate_per_item: bool = False
    notes: str = ""


class RequestUpdate(BaseModel):
    status: Optional[str] = None
    status_updated_by: Optional[str] = None
    linked_order_id: Optional[int] = None


class RequestRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    opened_by: str
    status: str = "open"
    status_updated_by: str = ""
    date_placed: Optional[datetime] = None
    date_filled: Optional[datetime] = None
    linked_order_id: Optional[int] = None
    total_requested_quantity: float = 0
    priority_score: float = 0
    items: List[RequestItemRead] = []
    notes: str = ""
    created_at: Optional[datetime] = None


class LogisticsRead(BaseModel):
    total_items: int
    total_on_hand: float
    total_inventory_cost: float
    items: List[LogisticsItem]


class MessageThreadCreate(BaseModel):
    name: str = ""
    is_group: bool = False
    recipient_ids: List[int] = []


class MessageThreadRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    name: str = ""
    is_group: bool = False
    created_at: Optional[datetime] = None


class MessageThreadParticipantRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    user_id: int


class MessageCreate(BaseModel):
    thread_id: Optional[int] = None
    body: str
    recipient_ids: List[int] = []
    name: str = ""


class MessageRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    thread_id: int
    sender_id: Optional[int] = None
    body: str
    parent_id: Optional[int] = None
    forwarded_from_id: Optional[int] = None
    created_at: Optional[datetime] = None
    is_read: bool = False
    sender_name: str = ""


class MessageForwardRequest(BaseModel):
    recipient_ids: List[int] = []
    thread_id: Optional[int] = None
    body: Optional[str] = None


class ConversationRead(BaseModel):
    thread: MessageThreadRead
    participants: List[dict] = []
    last_message: Optional[MessageRead] = None
    unread_count: int = 0

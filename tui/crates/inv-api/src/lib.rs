//! Typed client for the Inventory Suite FastAPI backend.
//!
//! This crate takes the place of SPEC §3.2's `inv-db`: every read and write goes
//! through the same `/api/*` endpoints the web frontend uses, so validation,
//! authentication and the activity audit log apply to both clients equally.
//! JSON floats are converted to `Money`/`Qty` here and nowhere else.
#![forbid(unsafe_code)]

mod client;
mod error;
pub mod model;
mod tls;
mod wire;

pub use client::{Client, ClientConfig};
pub use error::ApiError;
pub use tls::{Fingerprint, FingerprintError};

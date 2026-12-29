use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use inv_core::{OrderId, OrderItemId, PostingKind, ProductId, Qty, Sku, VendorId};
use reqwest::{Method, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::chain;
use crate::model::{
    Logistics, Movement, Order, Product, ProductInput, StockRow, User, Vendor, VendorInput,
};
use crate::tls::{Fingerprint, pinned_config};
use crate::{ApiError, wire};

/// How to reach the backend.
#[derive(Debug, Clone)]
pub struct ClientConfig {
    /// e.g. `https://192.168.1.10:8000` (no trailing `/api`).
    pub base_url: String,
    /// Pin the backend's self-signed certificate. Without it, `https://`
    /// URLs are verified against the platform's trusted roots.
    pub cert_fingerprint: Option<Fingerprint>,
    /// Send `X-Demo-DB: true` so the server uses `demo/inventory.db`.
    pub demo: bool,
    pub timeout: Duration,
}

/// Cheap to clone; clones share the session token.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: String,
    demo: bool,
    token: Arc<Mutex<Option<String>>>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("base", &self.base)
            .field("demo", &self.demo)
            .finish_non_exhaustive()
    }
}

impl Client {
    pub fn new(config: &ClientConfig) -> Result<Self, ApiError> {
        let base = config
            .base_url
            .trim()
            .trim_end_matches('/')
            .trim_end_matches("/api")
            .to_owned();
        let parsed = reqwest::Url::parse(&base)
            .map_err(|e| ApiError::Config(format!("server URL '{base}': {e}")))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(ApiError::Config(format!(
                "server URL must start with https:// (got '{base}')"
            )));
        }
        let mut builder = reqwest::Client::builder()
            .timeout(config.timeout)
            .connect_timeout(config.timeout)
            .user_agent(concat!("invsys/", env!("CARGO_PKG_VERSION")));
        if let Some(fingerprint) = config.cert_fingerprint {
            let tls = pinned_config(fingerprint)
                .map_err(|e| ApiError::Config(format!("TLS setup: {e}")))?;
            builder = builder.tls_backend_preconfigured(tls);
        }
        let http = builder.build().map_err(|e| ApiError::Config(chain(&e)))?;
        Ok(Self {
            http,
            base,
            demo: config.demo,
            token: Arc::new(Mutex::new(None)),
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    pub const fn is_demo(&self) -> bool {
        self.demo
    }

    fn token(&self) -> Option<String> {
        self.token
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_token(&self, token: Option<String>) {
        *self.token.lock().unwrap_or_else(PoisonError::into_inner) = token;
    }

    pub fn has_session(&self) -> bool {
        self.token().is_some()
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl Serialize>,
    ) -> Result<T, ApiError> {
        let url = format!("{}/api{path}", self.base);
        let mut request = self.http.request(method.clone(), &url);
        if let Some(token) = self.token() {
            request = request.bearer_auth(token);
        }
        if self.demo {
            request = request.header("X-Demo-DB", "true");
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        tracing::debug!(%method, %url, "request");
        let response = request.send().await.map_err(|e| {
            tracing::warn!(%url, error = %chain(&e), "request failed");
            ApiError::Unreachable(chain(&e))
        })?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| ApiError::Unreachable(chain(&e)))?;
        if !status.is_success() {
            let detail = wire::error_detail(&text).unwrap_or_else(|| {
                status
                    .canonical_reason()
                    .unwrap_or("request failed")
                    .to_owned()
            });
            tracing::info!(%method, %url, status = status.as_u16(), %detail, "rejected");
            return Err(match status {
                StatusCode::UNAUTHORIZED => {
                    // Invalid credentials on login also arrive as 401 and carry a message.
                    if path == "/auth/login" {
                        ApiError::Rejected {
                            status: 401,
                            detail,
                        }
                    } else {
                        self.set_token(None);
                        ApiError::Unauthorized
                    }
                }
                StatusCode::FORBIDDEN => ApiError::Forbidden(detail),
                StatusCode::NOT_FOUND => ApiError::NotFound(detail),
                _ => ApiError::Rejected {
                    status: status.as_u16(),
                    detail,
                },
            });
        }
        serde_json::from_str(&text).map_err(|e| ApiError::InvalidResponse(format!("{path}: {e}")))
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        self.call(Method::GET, path, None::<&()>).await
    }

    /// `GET /health/db`: server up, TLS trusted, database reachable.
    pub async fn health(&self) -> Result<(), ApiError> {
        let mut request = self.http.get(format!("{}/health/db", self.base));
        if self.demo {
            request = request.header("X-Demo-DB", "true");
        }
        let response = request
            .send()
            .await
            .map_err(|e| ApiError::Unreachable(chain(&e)))?;
        let status = response.status();
        if status.is_success() {
            Ok(())
        } else {
            Err(ApiError::Rejected {
                status: status.as_u16(),
                detail: format!("health check returned {status}"),
            })
        }
    }

    // ---- auth -------------------------------------------------------------

    pub async fn login(&self, username: &str, passkey: &str) -> Result<User, ApiError> {
        let body = wire::LoginRequest { username, passkey };
        let resp: wire::TokenResponse = self.call(Method::POST, "/auth/login", Some(&body)).await?;
        self.set_token(Some(resp.access_token));
        Ok(resp.user.into())
    }

    /// Revoke the session server-side. Errors are ignored: we're leaving anyway.
    pub async fn logout(&self) {
        if self.token().is_some() {
            let _: Result<serde_json::Value, _> =
                self.call(Method::POST, "/auth/logout", None::<&()>).await;
            self.set_token(None);
        }
    }

    // ---- products ---------------------------------------------------------

    pub async fn products(&self) -> Result<Vec<Product>, ApiError> {
        let rows: Vec<wire::ProductDto> = self.get("/products").await?;
        rows.into_iter().map(Product::try_from).collect()
    }

    pub async fn product(&self, id: ProductId) -> Result<Product, ApiError> {
        self.get::<wire::ProductDto>(&format!("/products/{id}"))
            .await?
            .try_into()
    }

    pub async fn create_product(&self, input: &ProductInput) -> Result<Product, ApiError> {
        let body = wire::ProductBody::from(input);
        self.call::<wire::ProductDto>(Method::POST, "/products", Some(&body))
            .await?
            .try_into()
    }

    pub async fn update_product(
        &self,
        id: ProductId,
        input: &ProductInput,
    ) -> Result<Product, ApiError> {
        let body = wire::ProductBody::from(input);
        self.call::<wire::ProductDto>(Method::PUT, &format!("/products/{id}"), Some(&body))
            .await?
            .try_into()
    }

    pub async fn delete_product(&self, id: ProductId) -> Result<(), ApiError> {
        self.call::<serde_json::Value>(Method::DELETE, &format!("/products/{id}"), None::<&()>)
            .await
            .map(drop)
    }

    // ---- vendors ----------------------------------------------------------

    pub async fn vendors(&self) -> Result<Vec<Vendor>, ApiError> {
        let rows: Vec<wire::VendorDto> = self.get("/vendors").await?;
        Ok(rows.into_iter().map(Vendor::from).collect())
    }

    pub async fn create_vendor(&self, input: &VendorInput) -> Result<Vendor, ApiError> {
        let body = wire::VendorBody::from(input);
        Ok(self
            .call::<wire::VendorDto>(Method::POST, "/vendors", Some(&body))
            .await?
            .into())
    }

    pub async fn update_vendor(
        &self,
        id: VendorId,
        input: &VendorInput,
    ) -> Result<Vendor, ApiError> {
        let body = wire::VendorBody::from(input);
        Ok(self
            .call::<wire::VendorDto>(Method::PUT, &format!("/vendors/{id}"), Some(&body))
            .await?
            .into())
    }

    pub async fn delete_vendor(&self, id: VendorId) -> Result<(), ApiError> {
        self.call::<serde_json::Value>(Method::DELETE, &format!("/vendors/{id}"), None::<&()>)
            .await
            .map(drop)
    }

    // ---- stock ------------------------------------------------------------

    pub async fn stock(&self) -> Result<Vec<StockRow>, ApiError> {
        let rows: Vec<wire::StockDto> = self.get("/stock").await?;
        rows.into_iter().map(StockRow::try_from).collect()
    }

    /// Total on-hand for one product (the backend may hold several stock rows).
    pub async fn on_hand(&self, id: ProductId) -> Result<Qty, ApiError> {
        let rows: Vec<wire::StockDto> = self.get(&format!("/stock?product_id={id}")).await?;
        rows.into_iter()
            .map(StockRow::try_from)
            .try_fold(Qty::ZERO, |acc, row| {
                acc.checked_add(row?.on_hand)
                    .map_err(|e| ApiError::InvalidResponse(e.to_string()))
            })
    }

    /// Movement history, newest first.
    pub async fn movements(&self, id: ProductId) -> Result<Vec<Movement>, ApiError> {
        let rows: Vec<wire::MovementDto> = self.get(&format!("/movements?product_id={id}")).await?;
        rows.into_iter().map(Movement::try_from).collect()
    }

    /// Post a stock change through whichever endpoint the web app uses for it.
    /// `qty` must be positive; the kind decides the direction.
    pub async fn post_stock(
        &self,
        kind: PostingKind,
        id: ProductId,
        sku: &Sku,
        qty: Qty,
        reference: &str,
    ) -> Result<(), ApiError> {
        let quantity = wire::qty_f64(qty);
        match kind {
            PostingKind::Receipt | PostingKind::Issue | PostingKind::Adjust => {
                let movement_type = match kind {
                    PostingKind::Receipt => "receipt",
                    PostingKind::Issue => "issue",
                    _ => "adjustment",
                };
                let body = wire::MovementBody {
                    movement_type,
                    product_id: id.get(),
                    quantity,
                    reference,
                };
                self.call::<serde_json::Value>(Method::POST, "/movements", Some(&body))
                    .await
                    .map(drop)
            }
            PostingKind::Sale | PostingKind::Liquidation => {
                let liquidated = kind == PostingKind::Liquidation;
                let reason = if reference.is_empty() {
                    if liquidated { "liquidation" } else { "sale" }
                } else {
                    reference
                };
                let body = wire::StockRemoveBody {
                    product_sku: sku.as_str(),
                    quantity,
                    reason,
                    liquidated,
                };
                self.call::<serde_json::Value>(Method::POST, "/stock/remove", Some(&body))
                    .await
                    .map(drop)
            }
        }
    }

    // ---- orders -----------------------------------------------------------

    /// Open orders first, newest first (server ordering).
    pub async fn orders(&self) -> Result<Vec<Order>, ApiError> {
        let rows: Vec<wire::OrderDto> = self.get("/orders").await?;
        rows.into_iter().map(Order::try_from).collect()
    }

    pub async fn set_checked_in(
        &self,
        order: OrderId,
        line: OrderItemId,
        value: bool,
    ) -> Result<Order, ApiError> {
        let path = format!("/orders/{order}/items/{line}/checkin");
        self.call::<wire::OrderDto>(
            Method::PATCH,
            &path,
            Some(&wire::CheckedInBody { checked_in: value }),
        )
        .await?
        .try_into()
    }

    pub async fn set_processed(
        &self,
        order: OrderId,
        line: OrderItemId,
        value: bool,
    ) -> Result<Order, ApiError> {
        let path = format!("/orders/{order}/items/{line}/process");
        self.call::<wire::OrderDto>(
            Method::PATCH,
            &path,
            Some(&wire::ProcessedBody { processed: value }),
        )
        .await?
        .try_into()
    }

    // ---- reports ----------------------------------------------------------

    pub async fn logistics(&self) -> Result<Logistics, ApiError> {
        self.get::<wire::LogisticsDto>("/logistics")
            .await?
            .try_into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(url: &str) -> ClientConfig {
        ClientConfig {
            base_url: url.into(),
            cert_fingerprint: None,
            demo: false,
            timeout: Duration::from_secs(1),
        }
    }

    #[test]
    fn normalizes_base_url() {
        assert_eq!(
            Client::new(&config("https://h:8000/")).unwrap().base_url(),
            "https://h:8000"
        );
        assert_eq!(
            Client::new(&config("https://h:8000/api"))
                .unwrap()
                .base_url(),
            "https://h:8000"
        );
        assert!(matches!(
            Client::new(&config("ftp://h")),
            Err(ApiError::Config(_))
        ));
        assert!(matches!(
            Client::new(&config("not a url")),
            Err(ApiError::Config(_))
        ));
    }

    #[tokio::test]
    async fn unreachable_server_is_retryable() {
        // Port 9 (discard) on localhost is essentially never listening.
        let client = Client::new(&config("http://127.0.0.1:9")).unwrap();
        let err = client.vendors().await.unwrap_err();
        assert!(err.is_retryable(), "{err:?}");
    }
}

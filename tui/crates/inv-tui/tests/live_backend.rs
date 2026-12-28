//! End-to-end tests against a running Inventory Suite backend.
//!
//! Skipped unless `INVSYS_LIVE_SERVER` is set. They create and then delete a
//! `TUI-TEST-*` item, so point them at the demo database or a scratch copy:
//!
//! ```sh
//! INVSYS_LIVE_SERVER=https://127.0.0.1:8000 \
//! INVSYS_LIVE_FINGERPRINT=AB:CD:... \
//! INVSYS_LIVE_PASSKEY=<admin passkey printed by the backend> \
//! INVSYS_LIVE_DEMO=1 \
//! cargo test -p inv-tui --test live_backend -- --test-threads=1
//! ```
// Test-only file: panicking on unexpected results is the point.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines
)]

use std::time::Duration;

use inv_api::model::ProductInput;
use inv_api::{ApiError, Client, ClientConfig, Fingerprint};
use inv_core::{Money, PostingKind, Qty, Sku};
use inv_tui::cmd::{Request, Response};
use inv_tui::runtime::execute;

struct Live {
    config: ClientConfig,
    passkey: String,
}

fn live() -> Option<Live> {
    let server = std::env::var("INVSYS_LIVE_SERVER").ok()?;
    let fingerprint = std::env::var("INVSYS_LIVE_FINGERPRINT")
        .ok()
        .map(|f| Fingerprint::parse(&f).unwrap());
    Some(Live {
        config: ClientConfig {
            base_url: server,
            cert_fingerprint: fingerprint,
            demo: std::env::var("INVSYS_LIVE_DEMO").is_ok_and(|v| v == "1"),
            timeout: Duration::from_secs(10),
        },
        passkey: std::env::var("INVSYS_LIVE_PASSKEY").unwrap_or_default(),
    })
}

async fn signed_in(live: &Live) -> Client {
    let client = Client::new(&live.config).unwrap();
    client.login("admin", &live.passkey).await.unwrap();
    client
}

#[tokio::test]
async fn wrong_fingerprint_is_rejected() {
    let Some(live) = live() else { return };
    if live.config.cert_fingerprint.is_none() {
        return;
    }
    let mut config = live.config.clone();
    config.cert_fingerprint = Some(Fingerprint::of(b"not the server cert"));
    let err = Client::new(&config).unwrap().health().await.unwrap_err();
    assert!(
        matches!(&err, ApiError::Unreachable(m) if m.contains("fingerprint mismatch")),
        "{err:?}"
    );
}

#[tokio::test]
async fn writes_require_a_session() {
    let Some(live) = live() else { return };
    let client = Client::new(&live.config).unwrap();
    client.health().await.unwrap();
    let err = client
        .create_vendor(&inv_api::model::VendorInput::default())
        .await
        .unwrap_err();
    assert_eq!(err, ApiError::Unauthorized);
}

#[tokio::test]
async fn item_lifecycle_stock_postings_and_conflict_detection() {
    let Some(live) = live() else { return };
    let client = signed_in(&live).await;
    let vendor = client
        .vendors()
        .await
        .unwrap()
        .into_iter()
        .next()
        .expect("needs at least one vendor");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let sku = Sku::new(&format!("TUI-TEST-{stamp}")).unwrap();
    let input = ProductInput {
        sku: sku.clone(),
        name: "TUI live test".into(),
        category: "test".into(),
        description: String::new(),
        unit: "each".into(),
        price: Money::from_cents(1999),
        cost: Money::from_cents(500),
        required_backstock: Qty::from_milli(4000),
        overhead_days: Qty::ZERO,
        overhead_months: Qty::ZERO,
        duplicate_item_numbers: vec![],
        vendor_id: vendor.id,
        vendor_item_id: String::new(),
    };

    // Create through the same path the TUI uses.
    let Response::ProductSaved(created) = execute(
        &client,
        Request::SaveProduct {
            id: None,
            input: input.clone(),
            expected: None,
        },
    )
    .await
    else {
        panic!("create failed")
    };
    assert_eq!(created.price, Money::from_cents(1999));
    assert!(
        !created.vendor_item_id.is_empty(),
        "backend generates a vendor item # when blank"
    );

    // Stock: receipt +10, sale -3 (different endpoints), liquidation -0.5.
    for (kind, milli) in [
        (PostingKind::Receipt, 10_000),
        (PostingKind::Sale, 3_000),
        (PostingKind::Liquidation, 500),
    ] {
        let resp = execute(
            &client,
            Request::PostStock {
                kind,
                id: created.id,
                sku: sku.clone(),
                qty: Qty::from_milli(milli),
                reference: "tui test".into(),
            },
        )
        .await;
        assert!(
            matches!(resp, Response::StockPosted { .. }),
            "{kind:?}: {resp:?}"
        );
    }
    assert_eq!(
        client.on_hand(created.id).await.unwrap(),
        Qty::from_milli(6500)
    );
    let movements = client.movements(created.id).await.unwrap();
    assert_eq!(movements.len(), 3);

    // Removing more than on hand is refused by the server too.
    let resp = execute(
        &client,
        Request::PostStock {
            kind: PostingKind::Issue,
            id: created.id,
            sku: sku.clone(),
            qty: Qty::from_milli(99_000),
            reference: String::new(),
        },
    )
    .await;
    assert!(
        matches!(&resp, Response::Failed { error: ApiError::Rejected { detail, .. }, .. } if detail.contains("Insufficient")),
        "{resp:?}"
    );

    // Someone edits the item "from the web app" while we hold a stale copy.
    let stale = created.clone();
    let mut web_edit = input.clone();
    web_edit.name = "Renamed on the web".into();
    client.update_product(created.id, &web_edit).await.unwrap();

    let mut ours = input.clone();
    ours.price = Money::from_cents(2499);
    let resp = execute(
        &client,
        Request::SaveProduct {
            id: Some(created.id),
            input: ours.clone(),
            expected: Some(stale),
        },
    )
    .await;
    let Response::ProductConflict(theirs) = resp else {
        panic!("expected conflict, got {resp:?}")
    };
    assert_eq!(theirs.name, "Renamed on the web");

    // Choosing "keep mine" re-saves against their version and succeeds.
    let resp = execute(
        &client,
        Request::SaveProduct {
            id: Some(created.id),
            input: ours,
            expected: Some(theirs),
        },
    )
    .await;
    let Response::ProductSaved(saved) = resp else {
        panic!("{resp:?}")
    };
    assert_eq!(saved.price, Money::from_cents(2499));
    assert_eq!(saved.last_price, Some(Money::from_cents(1999)));

    // Logistics sees the item.
    let logistics = client.logistics().await.unwrap();
    assert!(logistics.items.iter().any(|i| i.product_id == created.id));

    // Clean up.
    let resp = execute(&client, Request::DeleteProduct(created.id)).await;
    assert_eq!(resp, Response::ProductDeleted(created.id));
    assert!(matches!(
        client.product(created.id).await,
        Err(ApiError::NotFound(_))
    ));
    client.logout().await;
}

#[tokio::test]
async fn orders_decode() {
    let Some(live) = live() else { return };
    let client = signed_in(&live).await;
    let orders = client.orders().await.unwrap();
    // Every line's in-stock state is consistent with its flags.
    for o in &orders {
        assert_eq!(
            o.lines_in_stock(),
            o.lines
                .iter()
                .filter(|l| l.state.checked_in && l.state.processed)
                .count()
        );
    }
    client.logout().await;
}

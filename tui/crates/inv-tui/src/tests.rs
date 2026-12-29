//! `update()` tests (pure, no network) and 80x24 snapshots via `TestBackend`.
use inv_api::ApiError;
use inv_api::model::{
    Logistics, LogisticsItem, Order, OrderLine, Product, Timestamp, User, Vendor,
};
use inv_core::{
    LineState, Money, OrderId, OrderItemId, PostingKind, ProductId, Qty, Sku, StockStatus, VendorId,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::app::{AppState, ConfirmTag, Modal, Session, Severity};
use crate::cmd::{Cmd, LineFlag, Request, Response};
use crate::keymap::Action;
use crate::screens::Screen;
use crate::theme::Theme;
use crate::view::view;

fn q(units: i64) -> Qty {
    Qty::from_units(units).unwrap()
}

fn product(id: i64, sku: &str, name: &str, vendor: i64, price: i64) -> Product {
    Product {
        id: ProductId::new(id),
        sku: Sku::new(sku).unwrap(),
        name: name.into(),
        category: "food".into(),
        description: String::new(),
        unit: "each".into(),
        price: Money::from_cents(price),
        cost: Money::from_cents(price / 4),
        last_price: None,
        required_backstock: q(10),
        overhead_days: q(6),
        overhead_months: Qty::ZERO,
        duplicate_item_numbers: vec![],
        vendor_id: Some(VendorId::new(vendor)),
        vendor_item_id: format!("V-{id:04}"),
    }
}

fn vendor(id: i64, name: &str) -> Vendor {
    Vendor {
        id: VendorId::new(id),
        name: name.into(),
        contact_name: "Pat".into(),
        email: String::new(),
        phone: "555-0100".into(),
        address: String::new(),
        notes: String::new(),
    }
}

fn products() -> Vec<Product> {
    vec![
        product(1, "190", "Fish", 1, 595),
        product(2, "221", "Big Fish", 1, 325),
        product(6, "AURO-001", "Aurora Supply Co Item 1", 3, 5296),
        product(7, "AURO-002", "Aurora Supply Co Item 2", 3, 1547),
    ]
}

fn vendors() -> Vec<Vendor> {
    vec![vendor(1, "Elijah's Fishery"), vendor(3, "Aurora Supply Co")]
}

fn session() -> Session {
    Session {
        server: "192.168.1.10:8000".into(),
        demo: true,
        today: "12/28/26".into(),
    }
}

fn user() -> User {
    User {
        id: 1,
        name: "Administrator".into(),
        username: "admin".into(),
        is_admin: true,
    }
}

/// Signed in, at the main menu, with master files cached.
fn app() -> AppState {
    let mut app = AppState::new(session(), Theme::mono(), Some("admin".into()));
    respond(&mut app, Response::LoggedIn(user()));
    respond(&mut app, Response::Products(products()));
    respond(&mut app, Response::Vendors(vendors()));
    app.status = None;
    app
}

fn respond(app: &mut AppState, resp: Response) -> Vec<Cmd> {
    app.update(crate::cmd::Msg::Response(resp))
}

fn act(app: &mut AppState, actions: &[Action]) -> Vec<Cmd> {
    actions.iter().flat_map(|a| app.on_action(*a)).collect()
}

fn typed(app: &mut AppState, text: &str) -> Vec<Cmd> {
    text.chars()
        .flat_map(|c| app.on_action(Action::Char(c)))
        .collect()
}

fn requests(cmds: &[Cmd]) -> Vec<&Request> {
    cmds.iter()
        .filter_map(|c| if let Cmd::Api(r) = c { Some(r) } else { None })
        .collect()
}

fn render(app: &AppState) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view(app, f)).unwrap();
    terminal.backend().to_string()
}

fn top_title(app: &AppState) -> &'static str {
    app.top().map_or("", Screen::title)
}

fn item_screen(app: &AppState) -> &crate::screens::ItemScreen {
    match app.top() {
        Some(Screen::Item(s)) => s,
        _ => panic!("not on item screen: {}", top_title(app)),
    }
}

fn status_text(app: &AppState) -> String {
    app.status
        .as_ref()
        .map(|s| s.text.clone())
        .unwrap_or_default()
}

// ---- login ------------------------------------------------------------------

#[test]
fn login_submits_and_lands_on_menu() {
    let mut app = AppState::new(session(), Theme::mono(), None);
    insta::assert_snapshot!("login", render(&app));
    typed(&mut app, "admin");
    act(&mut app, &[Action::Enter]);
    let cmds = typed(&mut app, "secret-passkey");
    assert!(cmds.is_empty());
    let cmds = act(&mut app, &[Action::Enter]);
    assert_eq!(
        requests(&cmds),
        vec![&Request::Login {
            username: "admin".into(),
            passkey: "secret-passkey".into()
        }]
    );
    respond(&mut app, Response::LoggedIn(user()));
    assert_eq!(top_title(&app), "Main Menu");
    assert_eq!(
        app.user.as_ref().map(|u| u.username.as_str()),
        Some("admin")
    );
}

#[test]
fn failed_login_clears_passkey_and_shows_reason() {
    let mut app = AppState::new(session(), Theme::mono(), Some("admin".into()));
    typed(&mut app, "wrong");
    let cmds = act(&mut app, &[Action::Save]);
    let request = requests(&cmds)[0].clone();
    respond(
        &mut app,
        Response::Failed {
            request,
            error: ApiError::Rejected {
                status: 401,
                detail: "Invalid username or passkey".into(),
            },
        },
    );
    assert_eq!(top_title(&app), "Sign In");
    assert!(status_text(&app).contains("Invalid username or passkey"));
    let cmds = act(&mut app, &[Action::Save]);
    assert!(
        requests(&cmds).is_empty(),
        "empty passkey must not be submitted"
    );
}

// ---- menu ----------------------------------------------------------------------

#[test]
fn menu_path_1_1_opens_items_and_loads_master_files() {
    let mut app = app();
    insta::assert_snapshot!("menu", render(&app));
    let cmds = typed(&mut app, "1");
    insta::assert_snapshot!("menu_inventory_open", render(&app));
    assert!(cmds.is_empty());
    let cmds = typed(&mut app, "1");
    assert_eq!(top_title(&app), "Item Maintenance");
    assert_eq!(
        requests(&cmds),
        vec![&Request::LoadProducts, &Request::LoadVendors]
    );
    act(&mut app, &[Action::Back]);
    assert_eq!(top_title(&app), "Main Menu");
    // Paths typed after returning start from the top level again.
    typed(&mut app, "12");
    assert_eq!(top_title(&app), "Inventory Adjustments");
}

#[test]
fn menu_hotkeys_and_exit() {
    let mut app = app();
    typed(&mut app, "po");
    assert_eq!(top_title(&app), "Orders / Receiving");
    act(&mut app, &[Action::Back, Action::Back, Action::Back]);
    assert_eq!(top_title(&app), "Main Menu", "Esc at root must not exit");
    assert_eq!(typed(&mut app, "9"), vec![Cmd::Quit]);
}

// ---- item maintenance -----------------------------------------------------------

fn open_item(app: &mut AppState, sku: &str) {
    typed(app, "11");
    for r in [Response::Products(products()), Response::Vendors(vendors())] {
        respond(app, r);
    }
    typed(app, sku);
    let cmds = act(app, &[Action::Enter]);
    assert!(
        requests(&cmds)
            .iter()
            .any(|r| matches!(r, Request::LoadOnHand(_))),
        "loading an item fetches its on-hand"
    );
}

#[test]
fn item_loads_edits_and_saves_with_change_detection() {
    let mut app = app();
    open_item(&mut app, "auro-001"); // case-insensitive match
    respond(&mut app, Response::OnHand(ProductId::new(6), q(42)));
    let screen = item_screen(&app);
    assert!(screen.in_edit());
    assert_eq!(
        screen.form_value(crate::screens::ItemScreen::NAME),
        "Aurora Supply Co Item 1"
    );
    insta::assert_snapshot!("item_main", render(&app));

    act(&mut app, &[Action::Tab(2)]);
    act(&mut app, &[Action::ClearField]);
    typed(&mut app, "59.99");
    insta::assert_snapshot!("item_prices", render(&app));
    assert!(app.stack.iter().any(Screen::is_dirty));

    let cmds = act(&mut app, &[Action::Save]);
    let reqs = requests(&cmds);
    let Some(Request::SaveProduct {
        id,
        input,
        expected,
    }) = reqs.first()
    else {
        panic!("{reqs:?}")
    };
    assert_eq!(*id, Some(ProductId::new(6)));
    assert_eq!(input.price, Money::from_cents(5999));
    assert_eq!(input.sku.as_str(), "AURO-001");
    assert_eq!(
        expected.as_ref().map(|p| p.price),
        Some(Money::from_cents(5296))
    );

    // Double F10 while the save is in flight does not double-submit.
    assert!(requests(&act(&mut app, &[Action::Save])).is_empty());

    let mut saved = products()[2].clone();
    saved.price = Money::from_cents(5999);
    saved.last_price = Some(Money::from_cents(5296));
    respond(&mut app, Response::ProductSaved(saved));
    assert!(!app.stack.iter().any(Screen::is_dirty));
    assert_eq!(status_text(&app), "Item AURO-001 saved.");
    assert_eq!(
        app.cache.product(ProductId::new(6)).unwrap().price,
        Money::from_cents(5999)
    );
}

#[test]
fn item_conflict_offers_reload_or_overwrite() {
    let mut app = app();
    open_item(&mut app, "190");
    typed(&mut app, " fresh");
    act(&mut app, &[Action::Save]);

    let mut theirs = products()[0].clone();
    theirs.price = Money::from_cents(1);
    respond(&mut app, Response::ProductConflict(theirs.clone()));
    let Some(Modal::Confirm(c)) = &app.modal else {
        panic!("expected confirm")
    };
    assert!(c.prompt.contains("changed by another user"));
    insta::assert_snapshot!("item_conflict", render(&app));

    // N = keep mine; the next save is checked against *their* version.
    act(&mut app, &[Action::Char('n')]);
    assert!(app.modal.is_none());
    let cmds = act(&mut app, &[Action::Save]);
    let Some(Request::SaveProduct {
        expected, input, ..
    }) = requests(&cmds).first().copied()
    else {
        panic!()
    };
    assert_eq!(expected.as_ref(), Some(&theirs));
    assert_eq!(input.name, "Fish fresh");
}

#[test]
fn item_conflict_reload_discards_local_edits() {
    let mut app = app();
    open_item(&mut app, "190");
    typed(&mut app, "X");
    act(&mut app, &[Action::Save]);
    let mut theirs = products()[0].clone();
    theirs.name = "Fish (renamed on web)".into();
    respond(&mut app, Response::ProductConflict(theirs));
    act(&mut app, &[Action::Char('y')]);
    assert_eq!(
        item_screen(&app).form_value(crate::screens::ItemScreen::NAME),
        "Fish (renamed on web)"
    );
    assert!(!app.stack.iter().any(Screen::is_dirty));
}

#[test]
fn unknown_item_prompts_to_add_and_validates_required_fields() {
    let mut app = app();
    open_item_key(&mut app, "NEW-1");
    let Some(Modal::Confirm(c)) = &app.modal else {
        panic!()
    };
    assert_eq!(c.tag, ConfirmTag::AddItem);
    act(&mut app, &[Action::Char('y')]);
    assert!(item_screen(&app).in_edit());
    assert_eq!(item_screen(&app).current_id(), None);

    // Description is required.
    assert!(requests(&act(&mut app, &[Action::Save])).is_empty());
    assert!(status_text(&app).contains("Description is required"));
    typed(&mut app, "Widget");
    // Vendor is required and must exist.
    assert!(requests(&act(&mut app, &[Action::Save])).is_empty());
    assert!(status_text(&app).contains("Vendor # is required"));
    // The failed save focused Vendor # for us.
    assert_eq!(
        item_screen(&app).focus_for_test(),
        crate::screens::ItemScreen::VENDOR
    );
    typed(&mut app, "99");
    assert!(requests(&act(&mut app, &[Action::Save])).is_empty());
    assert!(status_text(&app).contains("Vendor 99 does not exist"));
    act(&mut app, &[Action::ClearField]);
    typed(&mut app, "3");
    let cmds = act(&mut app, &[Action::Save]);
    let Some(Request::SaveProduct {
        id: None,
        input,
        expected: None,
    }) = requests(&cmds).first().copied()
    else {
        panic!("{cmds:?}")
    };
    assert_eq!(input.sku.as_str(), "NEW-1");
    assert_eq!(input.vendor_id, VendorId::new(3));
    assert_eq!(input.unit, "each");
}

fn open_item_key(app: &mut AppState, sku: &str) {
    typed(app, "11");
    respond(app, Response::Products(products()));
    respond(app, Response::Vendors(vendors()));
    typed(app, sku);
    act(app, &[Action::Enter]);
}

#[test]
fn numeric_fields_reject_bad_keys() {
    let mut app = app();
    open_item(&mut app, "190");
    act(&mut app, &[Action::Tab(2)]);
    typed(&mut app, "a");
    assert_eq!(
        app.status.as_ref().map(|s| s.severity),
        Some(Severity::Error)
    );
    assert_eq!(status_text(&app), "Invalid number");
}

#[test]
fn pgdn_browses_in_item_order_and_blocks_when_dirty() {
    let mut app = app();
    open_item(&mut app, "190");
    act(&mut app, &[Action::PageDown]);
    assert_eq!(item_screen(&app).current_id(), Some(ProductId::new(2)));
    act(&mut app, &[Action::LastRecord]);
    assert_eq!(item_screen(&app).current_id(), Some(ProductId::new(7)));
    act(&mut app, &[Action::PageDown]);
    assert_eq!(status_text(&app), "End of file.");
    typed(&mut app, "!");
    act(&mut app, &[Action::PageUp]);
    assert_eq!(
        item_screen(&app).current_id(),
        Some(ProductId::new(7)),
        "dirty form must not navigate away"
    );
}

#[test]
fn item_lookup_returns_key() {
    let mut app = app();
    typed(&mut app, "11");
    respond(&mut app, Response::Products(products()));
    act(&mut app, &[Action::Lookup]);
    typed(&mut app, "au");
    insta::assert_snapshot!("item_lookup", render(&app));
    act(&mut app, &[Action::Down, Action::Enter]);
    assert_eq!(item_screen(&app).current_id(), Some(ProductId::new(7)));
}

#[test]
fn delete_requires_confirmation() {
    let mut app = app();
    open_item(&mut app, "221");
    let cmds = act(&mut app, &[Action::DeleteRecord]);
    assert!(requests(&cmds).is_empty());
    let cmds = act(&mut app, &[Action::Char('y')]);
    assert_eq!(
        requests(&cmds),
        vec![&Request::DeleteProduct(ProductId::new(2))]
    );
    respond(&mut app, Response::ProductDeleted(ProductId::new(2)));
    assert!(!item_screen(&app).in_edit());
    assert!(app.cache.product(ProductId::new(2)).is_none());
}

// ---- adjustments ------------------------------------------------------------------

#[test]
fn adjustment_validates_against_on_hand_then_posts() {
    let mut app = app();
    typed(&mut app, "12");
    assert_eq!(top_title(&app), "Inventory Adjustments");
    typed(&mut app, "190");
    let cmds = act(&mut app, &[Action::Enter]);
    assert_eq!(
        requests(&cmds),
        vec![&Request::LoadOnHand(ProductId::new(1))]
    );
    respond(&mut app, Response::OnHand(ProductId::new(1), q(5)));
    typed(&mut app, "6");
    let cmds = act(&mut app, &[Action::Save]);
    assert!(requests(&cmds).is_empty());
    assert!(
        status_text(&app).contains("insufficient stock"),
        "{}",
        status_text(&app)
    );

    act(&mut app, &[Action::ClearField]);
    typed(&mut app, "2.5");
    let cmds = act(&mut app, &[Action::Save]);
    assert_eq!(
        requests(&cmds),
        vec![&Request::PostStock {
            kind: PostingKind::Sale,
            id: ProductId::new(1),
            sku: Sku::new("190").unwrap(),
            qty: Qty::from_milli(2500),
            reference: "sale".into(),
        }]
    );
    respond(
        &mut app,
        Response::StockPosted {
            kind: PostingKind::Sale,
            id: ProductId::new(1),
            sku: Sku::new("190").unwrap(),
            qty: Qty::from_milli(2500),
            on_hand: Some(Qty::from_milli(2500)),
        },
    );
    assert!(status_text(&app).contains("On hand now 2.5"));
    insta::assert_snapshot!("adjustments", render(&app));
}

#[test]
fn adjustment_type_code_switches_default_reference() {
    let mut app = app();
    typed(&mut app, "12");
    act(&mut app, &[Action::PrevField]);
    typed(&mut app, "r");
    assert_eq!(app.top().unwrap().context(), "Type: Receipt");
    typed(&mut app, "z"); // focus moved on to Item #; 'z' is a valid item char
    act(&mut app, &[Action::PrevField, Action::ClearField]);
    let before = status_text(&app);
    typed(&mut app, "q");
    assert_ne!(status_text(&app), before);
    assert!(status_text(&app).starts_with("Invalid type"));
}

// ---- resilience ------------------------------------------------------------------

#[test]
fn unreachable_server_keeps_form_and_retries_on_f10() {
    let mut app = app();
    open_item(&mut app, "190");
    typed(&mut app, " edited");
    let cmds = act(&mut app, &[Action::Save]);
    let request = requests(&cmds)[0].clone();
    respond(
        &mut app,
        Response::Failed {
            request: request.clone(),
            error: ApiError::Unreachable("connection refused".into()),
        },
    );
    assert!(matches!(app.modal, Some(Modal::Unavailable { .. })));
    insta::assert_snapshot!("unavailable", render(&app));
    let cmds = act(&mut app, &[Action::Save]);
    assert_eq!(requests(&cmds), vec![&request]);
    assert!(app.modal.is_none());
    assert_eq!(
        item_screen(&app).form_value(crate::screens::ItemScreen::NAME),
        "Fish edited"
    );
}

#[test]
fn expired_session_signs_in_again_and_resumes() {
    let mut app = app();
    open_item(&mut app, "190");
    typed(&mut app, "!");
    let cmds = act(&mut app, &[Action::Save]);
    let request = requests(&cmds)[0].clone();
    respond(
        &mut app,
        Response::Failed {
            request: request.clone(),
            error: ApiError::Unauthorized,
        },
    );
    assert_eq!(top_title(&app), "Sign In");
    typed(&mut app, "passkey");
    let cmds = act(&mut app, &[Action::Enter]);
    assert!(matches!(requests(&cmds)[0], Request::Login { .. }));
    let cmds = respond(&mut app, Response::LoggedIn(user()));
    assert_eq!(top_title(&app), "Item Maintenance");
    assert_eq!(requests(&cmds), vec![&request]);
    assert_eq!(
        item_screen(&app).form_value(crate::screens::ItemScreen::NAME),
        "Fish!"
    );
}

#[test]
fn quit_with_unsaved_changes_asks_first() {
    let mut app = app();
    open_item(&mut app, "190");
    typed(&mut app, "!");
    assert!(act(&mut app, &[Action::Quit]).is_empty());
    assert!(matches!(&app.modal, Some(Modal::Confirm(c)) if c.tag == ConfirmTag::Quit));
    assert!(act(&mut app, &[Action::Char('n')]).is_empty());
    act(&mut app, &[Action::Quit]);
    assert_eq!(act(&mut app, &[Action::Char('y')]), vec![Cmd::Quit]);
}

#[test]
fn working_indicator_appears_after_a_tick() {
    let mut app = app();
    typed(&mut app, "11");
    assert!(app.pending > 0);
    assert!(!app.is_busy());
    app.update(crate::cmd::Msg::Tick);
    assert!(app.is_busy());
    assert!(render(&app).contains("Working..."));
}

#[test]
fn help_lists_ctrl_aliases() {
    let mut app = app();
    act(&mut app, &[Action::Help]);
    let screen = render(&app);
    assert!(screen.contains("F2 / Ctrl+L"));
    assert!(screen.contains("F10 / Ctrl+S"));
    insta::assert_snapshot!("help", screen);
    act(&mut app, &[Action::Char(' ')]);
    assert!(app.modal.is_none());
}

// ---- reports & orders -------------------------------------------------------------

fn logistics() -> Logistics {
    let item = |id: i64, sku: &str, name: &str, on_hand: i64, req: i64, status: StockStatus| {
        LogisticsItem {
            product_id: ProductId::new(id),
            sku: sku.into(),
            name: name.into(),
            vendor_name: Some("Elijah's Fishery".into()),
            on_hand: q(on_hand),
            required: q(req),
            shortage: q((req - on_hand).max(0)),
            order_quantity: q((req - on_hand).max(0)),
            cost: Money::from_cents(125),
            price: Money::from_cents(325),
            status: Some(status),
        }
    };
    Logistics {
        total_items: 3,
        total_on_hand: q(135),
        total_inventory_cost: Money::from_cents(16875),
        items: vec![
            item(2, "221", "Big Fish", 0, 50, StockStatus::OutOfStock),
            item(1, "190", "Fish", 35, 100, StockStatus::Critical),
            item(
                6,
                "AURO-001",
                "Aurora Supply Co Item 1",
                100,
                8,
                StockStatus::Healthy,
            ),
        ],
    }
}

#[test]
fn stock_status_filters_exports_and_drills_down() {
    let mut app = app();
    let cmds = typed(&mut app, "14");
    assert!(requests(&cmds).contains(&&Request::LoadLogistics));
    respond(&mut app, Response::Logistics(logistics()));
    insta::assert_snapshot!("stock_status", render(&app));
    act(&mut app, &[Action::Toggle]);
    assert!(!render(&app).contains("AURO-001"));
    let cmds = act(&mut app, &[Action::Export]);
    let Some(Cmd::Export { name, contents }) = cmds.first() else {
        panic!("{cmds:?}")
    };
    assert_eq!(name, "reorder");
    assert!(
        contents.lines().all(|l| l.chars().count() <= 80),
        "report must fit 80 columns"
    );
    assert!(contents.contains("2 line(s)"));
    let cmds = act(&mut app, &[Action::Down, Action::Enter]);
    assert_eq!(top_title(&app), "Item Inquiry");
    assert!(requests(&cmds).contains(&&Request::LoadInquiry(ProductId::new(1))));
}

fn order() -> Order {
    let line = |id: i64, pid: i64, sku: &str, state: LineState| OrderLine {
        id: OrderItemId::new(id),
        product_id: ProductId::new(pid),
        sku: sku.into(),
        name: format!("Item {sku}"),
        vendor_item_id: String::new(),
        quantity: q(12),
        unit_cost: Money::from_cents(125),
        expected: Some(Timestamp("2026-12-30T00:00:00".into())),
        state,
        checked_in_by: if state.checked_in {
            "bjorn".into()
        } else {
            String::new()
        },
        processed_by: String::new(),
    };
    Order {
        id: OrderId::new(103),
        placed_by: "Administrator".into(),
        order_date: Some(Timestamp("2026-12-20T12:46:01.6".into())),
        vendor_id: Some(VendorId::new(1)),
        vendor_name: Some("Elijah's Fishery".into()),
        tracking_number: "1Z999".into(),
        total_cost: Money::from_cents(3000),
        fulfilled: false,
        lines: vec![
            line(
                1,
                1,
                "190",
                LineState {
                    checked_in: true,
                    processed: false,
                },
            ),
            line(2, 2, "221", LineState::default()),
        ],
    }
}

#[test]
fn receiving_toggles_lines() {
    let mut app = app();
    typed(&mut app, "22");
    respond(&mut app, Response::Orders(vec![order()]));
    insta::assert_snapshot!("orders", render(&app));
    act(&mut app, &[Action::Enter]);
    insta::assert_snapshot!("order_detail", render(&app));
    let cmds = act(&mut app, &[Action::Process]);
    assert_eq!(
        requests(&cmds),
        vec![&Request::SetLine {
            order: OrderId::new(103),
            line: OrderItemId::new(1),
            flag: LineFlag::Processed,
            value: true
        }]
    );
    assert!(
        status_text(&app).contains("adds 12 to stock"),
        "{}",
        status_text(&app)
    );
    assert!(
        requests(&act(&mut app, &[Action::CheckIn])).is_empty(),
        "one line update at a time"
    );
    let mut updated = order();
    updated.lines[0].state.processed = true;
    respond(&mut app, Response::OrderUpdated(updated));
    assert!(status_text(&app).contains("in stock"));
    act(&mut app, &[Action::Down]);
    let cmds = act(&mut app, &[Action::CheckIn]);
    assert_eq!(
        requests(&cmds),
        vec![&Request::SetLine {
            order: OrderId::new(103),
            line: OrderItemId::new(2),
            flag: LineFlag::CheckedIn,
            value: true
        }]
    );
}

#[test]
fn vendor_new_and_save() {
    let mut app = app();
    typed(&mut app, "21");
    respond(&mut app, Response::Vendors(vendors()));
    act(&mut app, &[Action::NewRecord]);
    typed(&mut app, "aurora supply co");
    let cmds = act(&mut app, &[Action::Save]);
    assert!(
        requests(&cmds).is_empty(),
        "duplicate names are rejected client-side too"
    );
    act(&mut app, &[Action::ClearField]);
    typed(&mut app, "Northwind");
    let cmds = act(&mut app, &[Action::Save]);
    let Some(Request::SaveVendor {
        id: None, input, ..
    }) = requests(&cmds).first().copied()
    else {
        panic!()
    };
    assert_eq!(input.name, "Northwind");
    insta::assert_snapshot!("vendor_new", render(&app));
}

// ---- rendering invariants ---------------------------------------------------------

#[test]
fn every_screen_renders_at_80x24_with_hints_that_fit() {
    for path in ["11", "12", "13", "14", "21", "22", "23"] {
        let mut app = app();
        typed(&mut app, path);
        let screen = render(&app);
        assert!(!top_title(&app).is_empty());
        let bar = app
            .top()
            .unwrap()
            .hints()
            .iter()
            .map(|a| crate::keymap::hint(*a))
            .collect::<Vec<_>>()
            .join("  ");
        assert!(
            bar.chars().count() + 20 < 80,
            "status bar too long on {path}: {bar}"
        );
        assert_eq!(screen.lines().count(), 24);
    }
}

#[test]
fn too_small_terminal_says_so() {
    let app = app();
    let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
    terminal.draw(|f| view(&app, f)).unwrap();
    assert!(
        terminal
            .backend()
            .to_string()
            .contains("needs at least 80x24")
    );
}

#[test]
fn mono_theme_uses_no_colours() {
    let mut app = app();
    typed(&mut app, "11");
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view(&app, f)).unwrap();
    let buffer = terminal.backend().buffer();
    assert!(
        buffer
            .content
            .iter()
            .all(|c| c.fg == ratatui::style::Color::Reset && c.bg == ratatui::style::Color::Reset)
    );
}

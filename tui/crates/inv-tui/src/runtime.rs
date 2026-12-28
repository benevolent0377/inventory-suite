//! Event loop: terminal events + API responses + ticks in, `Cmd`s out.
//! API calls run as tokio tasks so the UI never blocks on the network.
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{Event, EventStream};
use futures_util::StreamExt;
use inv_api::model::Product;
use inv_api::{ApiError, Client};
use tokio::sync::mpsc;

use crate::app::AppState;
use crate::cmd::{Cmd, LineFlag, Msg, Request, Response};
use crate::view::view;

pub struct Runtime {
    pub client: Client,
    pub reports_dir: PathBuf,
}

impl Runtime {
    /// Run until the user quits. The caller owns terminal setup/teardown.
    pub async fn run(
        &self,
        terminal: &mut ratatui::DefaultTerminal,
        mut state: AppState,
    ) -> io::Result<()> {
        let (tx, mut rx) = mpsc::unbounded_channel::<Response>();
        let mut events = EventStream::new();
        let mut tick = tokio::time::interval(Duration::from_millis(100));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut busy_drawn = false;

        loop {
            terminal.draw(|f| view(&state, f))?;
            let msg = tokio::select! {
                event = events.next() => match event {
                    Some(Ok(Event::Key(key))) => Msg::Key(key),
                    Some(Ok(_)) => continue, // resize etc.: just redraw
                    Some(Err(e)) => return Err(e),
                    None => break,
                },
                Some(resp) = rx.recv() => Msg::Response(resp),
                _ = tick.tick() => {
                    state.update(Msg::Tick);
                    // Only redraw on ticks when the busy indicator changes.
                    if state.is_busy() != busy_drawn {
                        busy_drawn = state.is_busy();
                        continue;
                    }
                    continue;
                }
            };
            busy_drawn = state.is_busy();
            for cmd in state.update(msg) {
                match cmd {
                    Cmd::Quit => {
                        let _ = tokio::time::timeout(Duration::from_secs(2), self.client.logout())
                            .await;
                        return Ok(());
                    }
                    Cmd::Api(request) => {
                        let client = self.client.clone();
                        let tx = tx.clone();
                        tokio::spawn(async move {
                            let resp = execute(&client, request).await;
                            let _ = tx.send(resp);
                        });
                    }
                    Cmd::Export { name, contents } => {
                        let dir = self.reports_dir.clone();
                        let tx = tx.clone();
                        tokio::task::spawn_blocking(move || {
                            let resp = match write_report(&dir, &name, &contents) {
                                Ok(path) => Response::Exported(path.display().to_string()),
                                Err(e) => Response::ExportFailed(e.to_string()),
                            };
                            let _ = tx.send(resp);
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

fn write_report(dir: &std::path::Path, stem: &str, contents: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = dir.join(format!("{stem}-{stamp}.txt"));
    std::fs::write(&path, contents)?;
    Ok(path)
}

/// Perform one request. Never panics; failures become `Response::Failed`.
pub async fn execute(client: &Client, request: Request) -> Response {
    match run_request(client, &request).await {
        Ok(resp) => resp,
        Err(error) => Response::Failed { request, error },
    }
}

async fn run_request(client: &Client, request: &Request) -> Result<Response, ApiError> {
    Ok(match request {
        Request::Login { username, passkey } => {
            Response::LoggedIn(client.login(username, passkey).await?)
        }
        Request::LoadProducts => Response::Products(client.products().await?),
        Request::LoadVendors => Response::Vendors(client.vendors().await?),
        Request::LoadOnHand(id) => Response::OnHand(*id, client.on_hand(*id).await?),
        Request::LoadInquiry(id) => {
            let (on_hand, movements) =
                tokio::try_join!(client.on_hand(*id), client.movements(*id))?;
            Response::Inquiry {
                id: *id,
                on_hand,
                movements,
            }
        }
        Request::SaveProduct {
            id: None, input, ..
        } => Response::ProductSaved(client.create_product(input).await?),
        Request::SaveProduct {
            id: Some(id),
            input,
            expected,
        } => {
            // Emulated optimistic locking: the backend has no row versions,
            // so compare the server copy with what the user started from.
            let current: Product = client.product(*id).await?;
            if expected.as_ref().is_some_and(|e| *e != current) {
                Response::ProductConflict(current)
            } else {
                Response::ProductSaved(client.update_product(*id, input).await?)
            }
        }
        Request::DeleteProduct(id) => {
            client.delete_product(*id).await?;
            Response::ProductDeleted(*id)
        }
        Request::SaveVendor {
            id: None, input, ..
        } => Response::VendorSaved(client.create_vendor(input).await?),
        Request::SaveVendor {
            id: Some(id),
            input,
            expected,
        } => {
            let current = client.vendors().await?.into_iter().find(|v| v.id == *id);
            match (current, expected) {
                (None, _) => {
                    return Err(ApiError::NotFound(
                        "Vendor was deleted by another user".into(),
                    ));
                }
                (Some(cur), Some(exp)) if cur != *exp => Response::VendorConflict(cur),
                _ => Response::VendorSaved(client.update_vendor(*id, input).await?),
            }
        }
        Request::DeleteVendor(id) => {
            client.delete_vendor(*id).await?;
            Response::VendorDeleted(*id)
        }
        Request::PostStock {
            kind,
            id,
            sku,
            qty,
            reference,
        } => {
            client.post_stock(*kind, *id, sku, *qty, reference).await?;
            // The post succeeded; a failed re-read must not look like a failed post.
            let on_hand = client.on_hand(*id).await.ok();
            Response::StockPosted {
                kind: *kind,
                id: *id,
                sku: sku.clone(),
                qty: *qty,
                on_hand,
            }
        }
        Request::LoadOrders => Response::Orders(client.orders().await?),
        Request::SetLine {
            order,
            line,
            flag,
            value,
        } => Response::OrderUpdated(match flag {
            LineFlag::CheckedIn => client.set_checked_in(*order, *line, *value).await?,
            LineFlag::Processed => client.set_processed(*order, *line, *value).await?,
        }),
        Request::LoadLogistics => Response::Logistics(client.logistics().await?),
    })
}

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::{mpsc as std_mpsc, Arc};
use tokio::sync::{mpsc, Mutex};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub const FCHAT_WS_URL: &str = "wss://chat.f-list.net/chat2";

#[derive(Debug, Clone)]
pub struct FChatEvent {
    pub cmd: String,
    pub data: Value,
}

#[derive(Clone)]
pub struct WsConnection {
    tx: Arc<Mutex<Option<mpsc::UnboundedSender<String>>>>,
}

impl WsConnection {
    pub fn new() -> Self {
        Self {
            tx: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn connect(
        &self,
        event_tx: std_mpsc::Sender<FChatEvent>,
        ctx: egui::Context,
        account: String,
        ticket: String,
        character: String,
    ) -> Result<(), String> {
        self.disconnect().await;

        let (ws_stream, _) = connect_async(FCHAT_WS_URL)
            .await
            .map_err(|e| format!("WebSocket connection failed: {e}"))?;

        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();

        {
            let mut guard = self.tx.lock().await;
            *guard = Some(tx.clone());
        }

        let idn_payload = json!({
            "method": "ticket",
            "account": account,
            "ticket": ticket,
            "character": character,
            "cname": "Skub-Chat",
            "cversion": "1.01a"
        });
        let _ = tx.send(format!("IDN {idn_payload}"));

        tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if write.send(Message::Text(msg.into())).await.is_err() {
                    break;
                }
            }
            let _ = write.close().await;
        });

        let tx_for_ping = tx.clone();
        let self_tx_ref = self.tx.clone();
        tokio::spawn(async move {
            while let Some(msg_res) = read.next().await {
                match msg_res {
                    Ok(Message::Text(text)) => {
                        let text_str = text.as_str();
                        let Some(cmd) = text_str.get(..3) else {
                            continue;
                        };
                        let body = if let Some(rest) = text_str.get(4..) {
                            serde_json::from_str::<Value>(rest).unwrap_or(Value::Null)
                        } else {
                            Value::Null
                        };

                        if cmd == "PIN" {
                            let _ = tx_for_ping.send("PIN".to_string());
                            continue;
                        }

                        let _ = event_tx.send(FChatEvent {
                            cmd: cmd.to_string(),
                            data: body,
                        });
                        ctx.request_repaint();
                    }
                    Ok(Message::Close(_)) => break,
                    Err(_) => break,
                    _ => {}
                }
            }

            let was_active = {
                let mut guard = self_tx_ref.lock().await;
                if guard
                    .as_ref()
                    .is_some_and(|cur| cur.same_channel(&tx_for_ping))
                {
                    *guard = None;
                    true
                } else {
                    false
                }
            };
            if was_active {
                let _ = event_tx.send(FChatEvent {
                    cmd: "DISCONNECTED".to_string(),
                    data: Value::Null,
                });
                ctx.request_repaint();
            }
        });

        Ok(())
    }

    pub async fn send_raw(&self, cmd: &str, data: Option<Value>) -> Result<(), String> {
        let guard = self.tx.lock().await;
        let tx = guard
            .as_ref()
            .ok_or_else(|| "Not connected to F-Chat".to_string())?;

        let msg = match data {
            Some(val) if !val.is_null() => format!("{cmd} {val}"),
            _ => cmd.to_string(),
        };

        tx.send(msg).map_err(|e| format!("Send failed: {e}"))
    }

    pub async fn disconnect(&self) {
        let mut guard = self.tx.lock().await;
        *guard = None;
    }
}

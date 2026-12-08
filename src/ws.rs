use crate::app::{self, AppState, Command};
use crate::protocol::{ClientMsg, ServerMsg};
use axum::extract::connect_info::ConnectInfo;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{State, WebSocketUpgrade};
use axum::response::IntoResponse;
use futures_util::{SinkExt, StreamExt};
use std::net::SocketAddr;
use tokio::sync::mpsc;

fn normalize_ip(ip: std::net::IpAddr) -> String {
    match ip {
        std::net::IpAddr::V4(v4) => v4.to_string(),
        std::net::IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                mapped.to_string()
            } else {
                v6.to_string()
            }
        }
    }
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    let ip = normalize_ip(addr.ip());
    ws.on_upgrade(move |socket| handle_socket(socket, state, ip))
}

async fn handle_socket(socket: WebSocket, state: AppState, ip: String) {
    let conn_id = app::new_id();
    let (mut ws_tx, mut ws_rx) = socket.split();

    // Channel for direct messages to this client
    let (direct_tx, mut direct_rx) = mpsc::unbounded_channel::<ServerMsg>();

    // Subscribe to broadcasts
    let mut bcast_rx = state.bcast_tx.subscribe();
    let conn_id_for_send = conn_id.clone();

    // Forward outgoing messages to websocket
    let mut send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                Some(msg) = direct_rx.recv() => {
                    if !send_ws(&mut ws_tx, &msg).await {
                        break;
                    }
                }
                result = bcast_rx.recv() => {
                    match result {
                        Ok(msg) => {
                            let msg = personalize_you(msg, &conn_id_for_send);
                            if !send_ws(&mut ws_tx, &msg).await {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            // missed some messages; client will catch up on next state
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
                else => break,
            }
        }
    });

    // Register connection
    let _ = state.cmd_tx.send(Command::Join {
        conn_id: conn_id.clone(),
        name: None,
        ip,
        reply: direct_tx.clone(),
    });

    // Read incoming messages
    let cmd_tx = state.cmd_tx.clone();
    let conn_id_for_read = conn_id.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws_rx.next().await {
            match msg {
                Message::Text(text) => {
                    if let Ok(client_msg) = serde_json::from_str::<ClientMsg>(&text) {
                        let cmd = match client_msg {
                            ClientMsg::Hello { name } => name.map(|n| Command::SetName {
                                conn_id: conn_id_for_read.clone(),
                                name: n,
                            }),
                            ClientMsg::SetName { name } => Some(Command::SetName {
                                conn_id: conn_id_for_read.clone(),
                                name,
                            }),
                            ClientMsg::SetColor { color } => Some(Command::SetColor {
                                conn_id: conn_id_for_read.clone(),
                                color,
                            }),
                            ClientMsg::SetReady { ready } => Some(Command::SetReady {
                                conn_id: conn_id_for_read.clone(),
                                ready,
                            }),
                            ClientMsg::SetWatching { watching } => Some(Command::SetWatching {
                                conn_id: conn_id_for_read.clone(),
                                watching,
                            }),
                            ClientMsg::Kick { target_id } => Some(Command::Kick {
                                conn_id: conn_id_for_read.clone(),
                                target_id,
                            }),
                            ClientMsg::Input { action } => Some(Command::Input {
                                conn_id: conn_id_for_read.clone(),
                                action,
                            }),
                            ClientMsg::PlayAgain {} => Some(Command::PlayAgain {
                                conn_id: conn_id_for_read.clone(),
                            }),
                            ClientMsg::BackToLobby {} => Some(Command::BackToLobby {
                                conn_id: conn_id_for_read.clone(),
                            }),
                            ClientMsg::Quit {} => Some(Command::Quit {
                                conn_id: conn_id_for_read.clone(),
                            }),
                        };
                        if let Some(cmd) = cmd {
                            if cmd_tx.send(cmd).is_err() {
                                break;
                            }
                        }
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    });

    // Wait for either task to end
    tokio::select! {
        _ = &mut send_task => { recv_task.abort(); }
        _ = &mut recv_task => { send_task.abort(); }
    }

    let _ = state.cmd_tx.send(Command::Disconnect { conn_id });
}

async fn send_ws(ws_tx: &mut futures_util::stream::SplitSink<WebSocket, Message>, msg: &ServerMsg) -> bool {
    match serde_json::to_string(msg) {
        Ok(text) => ws_tx.send(Message::Text(text.into())).await.is_ok(),
        Err(_) => true,
    }
}

fn personalize_you(msg: ServerMsg, conn_id: &str) -> ServerMsg {
    match msg {
        ServerMsg::State { mut snapshot } => {
            snapshot.you = Some(conn_id.to_string());
            ServerMsg::State { snapshot }
        }
        other => other,
    }
}

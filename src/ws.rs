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
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (direct_tx, mut direct_rx) = mpsc::unbounded_channel::<ServerMsg>();

    let mut conn_id = app::new_id();
    let mut pending_name: Option<String> = None;
    let mut pending_player_id: Option<String> = None;

    // Wait briefly for hello so we can use stable player_id.
    let first_msg = tokio::time::timeout(std::time::Duration::from_secs(2), ws_rx.next()).await;
    let mut first_other: Option<ClientMsg> = None;
    if let Ok(Some(Ok(Message::Text(text)))) = first_msg {
        if let Ok(msg) = serde_json::from_str::<ClientMsg>(&text) {
            match msg {
                ClientMsg::Hello { name, player_id } => {
                    pending_name = name;
                    pending_player_id = player_id;
                }
                other => { first_other = Some(other); }
            }
        }
    }
    if let Some(pid) = pending_player_id.clone() {
        let pid = pid.trim().to_string();
        if !pid.is_empty() {
            conn_id = pid.chars().take(64).collect();
        }
    }

    let mut send_task = tokio::spawn(async move {
        while let Some(msg) = direct_rx.recv().await {
            if !send_ws(&mut ws_tx, &msg).await {
                break;
            }
        }
    });

    let _ = state.cmd_tx.send(Command::Join {
        conn_id: conn_id.clone(),
        name: pending_name.clone(),
        ip: ip.clone(),
        requested_id: Some(conn_id.clone()),
        reply: direct_tx.clone(),
    });

    let cmd_tx = state.cmd_tx.clone();
    let conn_id_for_read = conn_id.clone();
    let mut recv_task = tokio::spawn(async move {
        let mut handle = |client_msg: ClientMsg| -> bool {
            let cmd = match client_msg {
                ClientMsg::Hello { name, .. } => name.map(|n| Command::SetName {
                    conn_id: conn_id_for_read.clone(),
                    name: n,
                }),
                ClientMsg::ListRooms {} => Some(Command::ListRooms { conn_id: conn_id_for_read.clone() }),
                ClientMsg::CreateRoom { name, password } => Some(Command::CreateRoom {
                    conn_id: conn_id_for_read.clone(), name, password,
                }),
                ClientMsg::JoinRoom { name, password } => Some(Command::JoinRoom {
                    conn_id: conn_id_for_read.clone(), name, password,
                }),
                ClientMsg::DeleteRoom { name } => Some(Command::DeleteRoom { conn_id: conn_id_for_read.clone(), name }),
                ClientMsg::LeaveRoom {} => Some(Command::LeaveRoom { conn_id: conn_id_for_read.clone() }),
                ClientMsg::SetName { name } => Some(Command::SetName { conn_id: conn_id_for_read.clone(), name }),
                ClientMsg::SetColor { color } => Some(Command::SetColor { conn_id: conn_id_for_read.clone(), color }),
                ClientMsg::SetReady { ready } => Some(Command::SetReady { conn_id: conn_id_for_read.clone(), ready }),
                ClientMsg::SetWatching { watching } => Some(Command::SetWatching { conn_id: conn_id_for_read.clone(), watching }),
                ClientMsg::Kick { target_id } => Some(Command::Kick { conn_id: conn_id_for_read.clone(), target_id }),
                ClientMsg::Input { action } => Some(Command::Input { conn_id: conn_id_for_read.clone(), action }),
                ClientMsg::PlayAgain {} => Some(Command::PlayAgain { conn_id: conn_id_for_read.clone() }),
                ClientMsg::BackToLobby {} => Some(Command::BackToLobby { conn_id: conn_id_for_read.clone() }),
                ClientMsg::Quit {} => Some(Command::Quit { conn_id: conn_id_for_read.clone() }),
            };
            if let Some(cmd) = cmd { cmd_tx.send(cmd).is_ok() } else { true }
        };

        if let Some(msg) = first_other {
            if !handle(msg) { return; }
        }

        while let Some(Ok(msg)) = ws_rx.next().await {
            match msg {
                Message::Text(text) => {
                    if let Ok(client_msg) = serde_json::from_str::<ClientMsg>(&text) {
                        if !handle(client_msg) { break; }
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    });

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

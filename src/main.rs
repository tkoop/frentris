mod app;
mod board;
mod game;
mod protocol;
mod tetromino;
mod ws;

use app::AppState;
use axum::routing::get;
use axum::Router;
use std::net::SocketAddr;
use tokio::sync::{broadcast, mpsc};
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (bcast_tx, _bcast_rx) = broadcast::channel(256);

    app::spawn_game_loop(cmd_rx, bcast_tx.clone());

    let state = AppState { cmd_tx, bcast_tx };

    let static_dir = ServeDir::new("static").not_found_service(ServeFile::new("static/index.html"));

    let app = Router::new()
        .route("/ws", get(ws::ws_handler))
        .fallback_service(static_dir)
        .with_state(state);

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("Frentris listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .unwrap();
}

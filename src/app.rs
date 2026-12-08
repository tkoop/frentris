use crate::game::{Game, Phase, Player};
use crate::protocol::{PlayerInfo, ServerMsg};
use crate::tetromino;
use rand::Rng;
use std::collections::HashMap;
use tokio::sync::{broadcast, mpsc};

#[derive(Debug)]
pub enum Command {
    Join {
        conn_id: String,
        name: Option<String>,
        ip: String,
        requested_id: Option<String>,
        reply: mpsc::UnboundedSender<ServerMsg>,
    },
    Disconnect {
        conn_id: String,
    },
    SetName {
        conn_id: String,
        name: String,
    },
    SetColor {
        conn_id: String,
        color: String,
    },
    SetReady {
        conn_id: String,
        ready: bool,
    },
    SetWatching {
        conn_id: String,
        watching: bool,
    },
    Kick {
        conn_id: String,
        target_id: String,
    },
    Input {
        conn_id: String,
        action: String,
    },
    PlayAgain {
        conn_id: String,
    },
    BackToLobby {
        conn_id: String,
    },
    Quit {
        conn_id: String,
    },
    Tick,
}

#[derive(Clone)]
pub struct AppState {
    pub cmd_tx: mpsc::UnboundedSender<Command>,
    pub bcast_tx: broadcast::Sender<ServerMsg>,
}

pub struct ServerState {
    pub players: Vec<Player>,
    pub game: Game,
    // per-connection sender for targeted messages (welcome)
    pub conns: HashMap<String, mpsc::UnboundedSender<ServerMsg>>,
}

impl ServerState {
    pub fn new() -> Self {
        Self {
            players: Vec::new(),
            game: Game::empty(),
            conns: HashMap::new(),
        }
    }

    fn player_infos(&self) -> Vec<PlayerInfo> {
        self.players.iter().filter(|p| p.connected).map(|p| p.info()).collect()
    }

    fn broadcast_lobby(&self, bcast_tx: &broadcast::Sender<ServerMsg>) {
        let _ = bcast_tx.send(ServerMsg::LobbyUpdate {
            players: self.player_infos(),
            phase: self.game.phase.as_str().to_string(),
        });
    }

    fn broadcast_state(&self, bcast_tx: &broadcast::Sender<ServerMsg>) {
        let snapshot = self.game.snapshot(None, &self.players);
        let _ = bcast_tx.send(ServerMsg::State { snapshot });
    }

    fn send_to(&self, conn_id: &str, msg: ServerMsg) {
        if let Some(tx) = self.conns.get(conn_id) {
            let _ = tx.send(msg);
        }
    }

    fn make_unique_name(&self, desired: &str) -> String {
        let base = desired.trim();
        let base = if base.is_empty() { "Player" } else { base };
        let base = &base.chars().take(24).collect::<String>();
        let mut name = base.clone();
        let mut n = 2;
        while self.players.iter().any(|p| p.connected && p.name.eq_ignore_ascii_case(&name)) {
            name = format!("{}{}", base, n);
            n += 1;
        }
        name
    }

    fn normalize_name(&self, desired: &str) -> String {
        let base = desired.trim();
        let base = if base.is_empty() { "Player" } else { base };
        base.chars().take(24).collect()
    }

    fn make_unique_color(&self) -> String {
        for _ in 0..20 {
            let c = tetromino::random_pastel_color();
            if !self.players.iter().any(|p| p.connected && p.color == c) {
                return c;
            }
        }
        tetromino::random_pastel_color()
    }

    fn all_ready(&self) -> bool {
        let active: Vec<&Player> = self.players.iter().filter(|p| p.connected && !p.watching).collect();
        !active.is_empty() && active.iter().all(|p| p.ready)
    }

    fn reset_players_ready(&mut self) {
        for p in &mut self.players {
            p.ready = false;
        }
    }
}

pub fn spawn_game_loop(mut cmd_rx: mpsc::UnboundedReceiver<Command>, bcast_tx: broadcast::Sender<ServerMsg>) {
    tokio::spawn(async move {
        let mut state = ServerState::new();
        let mut current_ms: u64 = 800;
        let mut tick_interval = tokio::time::interval(std::time::Duration::from_millis(current_ms));
        tick_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // consume the immediate first tick
        tick_interval.tick().await;

        loop {
            tokio::select! {
                _ = tick_interval.tick() => {
                    if state.game.phase == Phase::Playing {
                        let _changed = state.game.tick(&state.players);
                        state.broadcast_state(&bcast_tx);

                        if state.game.phase == Phase::GameOver {
                            let _ = bcast_tx.send(ServerMsg::GameOver {
                                score: state.game.score,
                                lines: state.game.lines,
                                level: state.game.level,
                                scores: state.game.scores.clone(),
                                killer_id: state.game.killer_id.clone(),
                            });
                            state.reset_players_ready();
                        } else {
                            let ms = state.game.tick_interval_ms();
                            if ms != current_ms {
                                current_ms = ms;
                                tick_interval = tokio::time::interval(std::time::Duration::from_millis(current_ms));
                                tick_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                                // consume immediate first tick so we don't double-tick
                                tick_interval.tick().await;
                            }
                        }
                    }
                }
                Some(cmd) = cmd_rx.recv() => {
                    handle_command(cmd, &mut state, &bcast_tx, &mut tick_interval);
                    // If a game just started, sync interval
                    if state.game.phase == Phase::Playing {
                        let ms = state.game.tick_interval_ms();
                        if ms != current_ms {
                            current_ms = ms;
                            tick_interval = tokio::time::interval(std::time::Duration::from_millis(current_ms));
                            tick_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                            tick_interval.tick().await;
                        }
                    }
                }
                else => break,
            }
        }
    });
}

fn sanitize_color(input: &str) -> Option<String> {
    let s = input.trim();
    if s.len() != 7 || !s.starts_with('#') {
        return None;
    }
    if s[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        Some(s.to_lowercase())
    } else {
        None
    }
}

fn handle_command(
    cmd: Command,
    state: &mut ServerState,
    bcast_tx: &broadcast::Sender<ServerMsg>,
    _tick_interval: &mut tokio::time::Interval,
) {
    match cmd {
        Command::Join { conn_id, name, ip, requested_id, reply } => {
            let ip = ip.trim().to_string();
            if ip.is_empty() {
                let _ = reply.send(ServerMsg::Error { message: "Could not determine your IP address.".to_string() });
                return;
            }
            // Prefer stable client-provided player_id (stored in localStorage) so refresh reconnects same person,
            // while multiple different people from same IP are allowed.
            let stable_id = requested_id
                .unwrap_or_else(|| conn_id.clone())
                .trim()
                .chars()
                .take(64)
                .collect::<String>();
            let conn_id = if stable_id.is_empty() { conn_id } else { stable_id };

            // Reconnect: if same player_id already exists, replace that session.
            let old_same_player: Vec<Player> = state.players.iter()
                .filter(|p| p.connected && p.id == conn_id)
                .cloned()
                .collect();
            for old in &old_same_player {
                state.conns.remove(&old.id);
                if let Some(p) = state.players.iter_mut().find(|p| p.id == old.id) {
                    p.connected = false;
                }
                if state.game.phase == Phase::Playing {
                    state.game.remove_player_piece(&old.id);
                }
            }
            // Remove disconnected players
            state.players.retain(|p| p.connected);
            if state.game.phase == Phase::Playing && state.game.active_pieces.is_empty() {
                let _ = bcast_tx.send(ServerMsg::GameOver {
                    score: state.game.score,
                    lines: state.game.lines,
                    level: state.game.level,
                    scores: state.game.scores.clone(),
                    killer_id: state.game.killer_id.clone(),
                });
                state.game.reset_to_lobby();
                state.reset_players_ready();
            }

            // Prefer saved name sent by client; otherwise reuse previous name for this player; otherwise random.
            let previous = old_same_player.first();
            let desired = name
                .filter(|n| !n.trim().is_empty())
                .or_else(|| previous.map(|p| p.name.clone()))
                .unwrap_or_else(tetromino::random_name);
            let desired = state.normalize_name(&desired);
            let name = if state.players.iter().any(|p| p.connected && p.id != conn_id && p.name.eq_ignore_ascii_case(&desired)) {
                state.make_unique_name(&desired)
            } else {
                desired
            };
            let color = previous.map(|p| p.color.clone()).unwrap_or_else(|| state.make_unique_color());
            let watching = previous.map(|p| p.watching).unwrap_or(false);

            let player = Player {
                id: conn_id.clone(),
                name: name.clone(),
                color: color.clone(),
                ip: ip.clone(),
                ready: false,
                watching,
                connected: true,
            };
            // remove any stale entry with same id (shouldn't happen)
            state.players.retain(|p| p.id != conn_id);
            state.players.push(player.clone());
            state.conns.insert(conn_id.clone(), reply.clone());

            let snapshot = if state.game.phase == Phase::Playing {
                Some(state.game.snapshot(Some(&conn_id), &state.players))
            } else {
                None
            };
            let _ = reply.send(ServerMsg::Welcome {
                you: player.info(),
                phase: state.game.phase.as_str().to_string(),
                players: state.player_infos(),
                game: snapshot,
            });
            state.broadcast_lobby(bcast_tx);
            if state.game.phase == Phase::Playing {
                // if we removed someone's piece due to reconnect, sync game state
                state.broadcast_state(bcast_tx);
            }
        }
        Command::Disconnect { conn_id } => {
            state.conns.remove(&conn_id);
            if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id) {
                p.connected = false;
                p.ready = false;
            }
            // remove from active game
            if state.game.phase == Phase::Playing {
                state.game.remove_player_piece(&conn_id);
                // if no active pieces/players left, reset
                let any_connected = state.players.iter().any(|p| p.connected);
                if !any_connected {
                    state.game.reset_to_lobby();
                    state.players.clear();
                } else if state.game.active_pieces.is_empty() {
                    // end round
                    let _ = bcast_tx.send(ServerMsg::GameOver {
                                score: state.game.score,
                                lines: state.game.lines,
                                level: state.game.level,
                                scores: state.game.scores.clone(),
                                killer_id: state.game.killer_id.clone(),
                            });
                    state.game.reset_to_lobby();
                    state.reset_players_ready();
                    state.broadcast_lobby(bcast_tx);
                    return;
                } else {
                    state.broadcast_state(bcast_tx);
                }
            } else {
                // in lobby, just drop disconnected players
                state.players.retain(|p| p.connected);
                if state.players.is_empty() {
                    state.game.reset_to_lobby();
                }
            }
            state.broadcast_lobby(bcast_tx);
        }
        Command::SetName { conn_id, name } => {
            let desired = state.normalize_name(&name);
            let my_ip = state.players.iter().find(|p| p.id == conn_id).map(|p| p.ip.clone());
            // If name conflicts with another same-IP session (stale), evict it.
            let evicted: Vec<String> = state.players.iter()
                .filter(|p| p.connected && p.id != conn_id && p.name.eq_ignore_ascii_case(&desired))
                .filter(|p| my_ip.as_ref().map(|ip| &p.ip == ip).unwrap_or(false))
                .map(|p| p.id.clone())
                .collect();
            for eid in evicted {
                state.conns.remove(&eid);
                if let Some(p) = state.players.iter_mut().find(|p| p.id == eid) {
                    p.connected = false;
                    p.ready = false;
                }
                if state.game.phase == Phase::Playing {
                    state.game.remove_player_piece(&eid);
                }
            }
            state.players.retain(|p| p.connected || p.id == conn_id);
            let name = if state.players.iter().any(|p| p.connected && p.id != conn_id && p.name.eq_ignore_ascii_case(&desired)) {
                // Different person has this name: make ours unique.
                state.make_unique_name(&desired)
            } else {
                desired
            };
            if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id && p.connected) {
                p.name = name;
            }
            state.broadcast_lobby(bcast_tx);
            if state.game.phase == Phase::Playing {
                state.broadcast_state(bcast_tx);
            }
        }
        Command::SetColor { conn_id, color } => {
            if let Some(color) = sanitize_color(&color) {
                if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id && p.connected) {
                    p.color = color.clone();
                }
                if let Some(piece) = state.game.active_pieces.get_mut(&conn_id) {
                    piece.color = color;
                }
                state.broadcast_lobby(bcast_tx);
                if state.game.phase == Phase::Playing || state.game.phase == Phase::GameOver {
                    state.broadcast_state(bcast_tx);
                }
            }
        }
        Command::SetReady { conn_id, ready } => {
            if state.game.phase != Phase::Lobby {
                // can only ready in lobby
                return;
            }
            if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id && p.connected) {
                p.ready = ready;
                if ready { p.watching = false; }
            }
            state.broadcast_lobby(bcast_tx);
            if state.all_ready() {
                let players_snapshot = state.players.clone();
                match state.game.start(&players_snapshot) {
                    Ok(()) => {
                        let _ = bcast_tx.send(ServerMsg::GameStart {
                            board_width: state.game.board.width,
                            board_height: state.game.board.height,
                        });
                        state.broadcast_state(bcast_tx);
                        if state.game.phase == Phase::GameOver {
                            let _ = bcast_tx.send(ServerMsg::GameOver {
                                score: state.game.score,
                                lines: state.game.lines,
                                level: state.game.level,
                                scores: state.game.scores.clone(),
                                killer_id: state.game.killer_id.clone(),
                            });
                            state.reset_players_ready();
                        }
                    }
                    Err(e) => {
                        state.send_to(&conn_id, ServerMsg::Error { message: e });
                    }
                }
            }
        }
        Command::SetWatching { conn_id, watching } => {
            if state.game.phase != Phase::Lobby {
                return;
            }
            if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id && p.connected) {
                p.watching = watching;
                if watching { p.ready = false; }
            }
            state.broadcast_lobby(bcast_tx);
            if state.all_ready() {
                let players_snapshot = state.players.clone();
                match state.game.start(&players_snapshot) {
                    Ok(()) => {
                        let _ = bcast_tx.send(ServerMsg::GameStart {
                            board_width: state.game.board.width,
                            board_height: state.game.board.height,
                        });
                        state.broadcast_state(bcast_tx);
                        if state.game.phase == Phase::GameOver {
                            let _ = bcast_tx.send(ServerMsg::GameOver {
                                score: state.game.score,
                                lines: state.game.lines,
                                level: state.game.level,
                                scores: state.game.scores.clone(),
                                killer_id: state.game.killer_id.clone(),
                            });
                            state.reset_players_ready();
                        }
                    }
                    Err(e) => {
                        state.send_to(&conn_id, ServerMsg::Error { message: e });
                    }
                }
            }
        }
        Command::Kick { conn_id, target_id } => {
            if state.game.phase != Phase::Lobby {
                return;
            }
            if conn_id == target_id {
                return;
            }
            // Only connected players can kick
            if !state.players.iter().any(|p| p.id == conn_id && p.connected) {
                return;
            }
            if let Some(target) = state.players.iter_mut().find(|p| p.id == target_id && p.connected) {
                target.connected = false;
                target.ready = false;
            } else {
                return;
            }
            state.send_to(&target_id, ServerMsg::Kicked {
                message: "You were kicked from the lobby. You can refresh to reconnect.".to_string(),
            });
            state.conns.remove(&target_id);
            state.players.retain(|p| p.connected);
            state.broadcast_lobby(bcast_tx);
        }
        Command::Input { conn_id, action } => {
            if state.game.phase != Phase::Playing {
                return;
            }
            let changed = state.game.apply_input(&conn_id, &action, &state.players);
            if changed {
                state.broadcast_state(bcast_tx);
                if state.game.phase == Phase::GameOver {
                    let _ = bcast_tx.send(ServerMsg::GameOver {
                                score: state.game.score,
                                lines: state.game.lines,
                                level: state.game.level,
                                scores: state.game.scores.clone(),
                                killer_id: state.game.killer_id.clone(),
                            });
                    state.reset_players_ready();
                }
            }
        }
        Command::PlayAgain { conn_id } => {
            // "Play again" on game over = same as readying up for next round.
            if state.game.phase == Phase::GameOver {
                if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id && p.connected) {
                    p.ready = true;
                }
                state.broadcast_lobby(bcast_tx);
                if state.all_ready() {
                    let players_snapshot = state.players.clone();
                    match state.game.start(&players_snapshot) {
                        Ok(()) => {
                            let _ = bcast_tx.send(ServerMsg::GameStart {
                                board_width: state.game.board.width,
                                board_height: state.game.board.height,
                            });
                            state.broadcast_state(bcast_tx);
                            if state.game.phase == Phase::GameOver {
                                let _ = bcast_tx.send(ServerMsg::GameOver {
                                    score: state.game.score,
                                    lines: state.game.lines,
                                    level: state.game.level,
                                    scores: state.game.scores.clone(),
                                    killer_id: state.game.killer_id.clone(),
                                });
                                state.reset_players_ready();
                            }
                        }
                        Err(e) => {
                            state.send_to(&conn_id, ServerMsg::Error { message: e });
                        }
                    }
                }
            } else if state.game.phase == Phase::Lobby {
                let _ = conn_id;
            }
        }
        Command::BackToLobby { conn_id } => {
            // "Back to lobby": return everyone to lobby and make this person not ready.
            if state.game.phase == Phase::GameOver {
                state.game.reset_to_lobby();
                state.reset_players_ready();
                if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id && p.connected) {
                    p.ready = false;
                }
                state.broadcast_lobby(bcast_tx);
            } else if state.game.phase == Phase::Lobby {
                if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id && p.connected) {
                    p.ready = false;
                }
                state.broadcast_lobby(bcast_tx);
            }
        }
        Command::Quit { conn_id } => {
            // Remove the player entirely.
            state.conns.remove(&conn_id);
            if let Some(p) = state.players.iter_mut().find(|p| p.id == conn_id) {
                p.connected = false;
                p.ready = false;
            }
            if state.game.phase == Phase::Playing {
                state.game.remove_player_piece(&conn_id);
                let any_connected = state.players.iter().any(|p| p.connected);
                if !any_connected {
                    state.game.reset_to_lobby();
                    state.players.clear();
                } else if state.game.active_pieces.is_empty() {
                    let _ = bcast_tx.send(ServerMsg::GameOver {
                        score: state.game.score,
                        lines: state.game.lines,
                        level: state.game.level,
                        scores: state.game.scores.clone(),
                        killer_id: state.game.killer_id.clone(),
                    });
                    state.game.reset_to_lobby();
                    state.reset_players_ready();
                    state.broadcast_lobby(bcast_tx);
                    return;
                } else {
                    state.broadcast_state(bcast_tx);
                }
            } else {
                state.players.retain(|p| p.connected);
                if state.players.is_empty() {
                    state.game.reset_to_lobby();
                }
            }
            state.broadcast_lobby(bcast_tx);
        }
        Command::Tick => {
            // handled in select loop
        }
    }
}

pub fn new_id() -> String {
    let mut rng = rand::thread_rng();
    let n: u64 = rng.gen();
    format!("{:016x}", n)
}

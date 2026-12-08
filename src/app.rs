use crate::game::{Game, Phase, Player};
use crate::protocol::{PlayerInfo, RoomSummary, ServerMsg};
use crate::tetromino;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc};

#[derive(Debug)]
pub enum Command {
    Join {
        conn_id: String,
        name: Option<String>,
        ip: String,
        requested_id: Option<String>,
        reply: mpsc::UnboundedSender<ServerMsg>,
    },
    Disconnect { conn_id: String },
    ListRooms { conn_id: String },
    CreateRoom { conn_id: String, name: String, password: Option<String> },
    JoinRoom { conn_id: String, name: String, password: Option<String> },
    DeleteRoom { conn_id: String, name: String },
    LeaveRoom { conn_id: String },
    SetName { conn_id: String, name: String },
    SetColor { conn_id: String, color: String },
    SetReady { conn_id: String, ready: bool },
    SetWatching { conn_id: String, watching: bool },
    Kick { conn_id: String, target_id: String },
    Input { conn_id: String, action: String },
    PlayAgain { conn_id: String },
    BackToLobby { conn_id: String },
    Quit { conn_id: String },
    Tick,
}

#[derive(Clone)]
pub struct AppState {
    pub cmd_tx: mpsc::UnboundedSender<Command>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RoomMetaPersist {
    name: String,
    password: Option<String>,
    created_at: i64,
    abandoned_at: Option<i64>,
}

struct Room {
    meta: RoomMetaPersist,
    players: Vec<Player>,
    game: Game,
    conns: HashMap<String, mpsc::UnboundedSender<ServerMsg>>,
}

impl Room {
    fn new(meta: RoomMetaPersist) -> Self {
        Self { meta, players: Vec::new(), game: Game::empty(), conns: HashMap::new() }
    }
    fn player_infos(&self) -> Vec<PlayerInfo> {
        self.players.iter().filter(|p| p.connected).map(|p| p.info()).collect()
    }
    fn connected_count(&self) -> usize {
        self.players.iter().filter(|p| p.connected).count()
    }
}

#[derive(Clone)]
struct ConnInfo {
    reply: mpsc::UnboundedSender<ServerMsg>,
    player_id: String,
    name: String,
    color: String,
    ip: String,
    room: Option<String>,
}

pub struct ServerState {
    rooms: HashMap<String, Room>,
    conns: HashMap<String, ConnInfo>, // conn_id -> info
    persist_path: PathBuf,
}

fn now_ts() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

fn sanitize_room_name(name: &str) -> String {
    name.trim().chars().take(64).collect::<String>()
}

fn normalize_password(pw: Option<String>) -> Option<String> {
    match pw {
        Some(p) => {
            let t = p.trim().to_string();
            if t.is_empty() { None } else { Some(t.chars().take(64).collect()) }
        }
        None => None,
    }
}

impl ServerState {
    fn new(persist_path: PathBuf) -> Self {
        let mut s = Self { rooms: HashMap::new(), conns: HashMap::new(), persist_path };
        s.load_rooms();
        s
    }

    fn load_rooms(&mut self) {
        if let Ok(data) = fs::read_to_string(&self.persist_path) {
            if let Ok(metas) = serde_json::from_str::<Vec<RoomMetaPersist>>(&data) {
                let now = now_ts();
                for mut m in metas {
                    // drop rooms abandoned more than 8 days ago
                    if let Some(ab) = m.abandoned_at {
                        if now - ab > 8 * 24 * 60 * 60 { continue; }
                    }
                    if m.abandoned_at.is_none() {
                        // persisted but no connected players after restart => mark abandoned now
                        m.abandoned_at = Some(now);
                    }
                    let name = m.name.clone();
                    self.rooms.insert(name, Room::new(m));
                }
            }
        }
    }

    fn save_rooms(&self) {
        let mut metas: Vec<RoomMetaPersist> = self.rooms.values().map(|r| r.meta.clone()).collect();
        metas.sort_by(|a,b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        if let Some(parent) = self.persist_path.parent() { let _ = fs::create_dir_all(parent); }
        if let Ok(data) = serde_json::to_string_pretty(&metas) {
            let _ = fs::write(&self.persist_path, data);
        }
    }

    fn send_to(&self, conn_id: &str, msg: ServerMsg) {
        if let Some(c) = self.conns.get(conn_id) { let _ = c.reply.send(msg); }
    }

    fn send_room(&self, room_name: &str, msg: &ServerMsg) {
        if let Some(room) = self.rooms.get(room_name) {
            for cid in room.conns.keys() {
                if let Some(c) = self.conns.get(cid) { let _ = c.reply.send(msg.clone()); }
            }
        }
    }

    fn rooms_list(&self) -> Vec<RoomSummary> {
        let mut list: Vec<RoomSummary> = self.rooms.values().map(|r| RoomSummary {
            name: r.meta.name.clone(),
            has_password: r.meta.password.is_some(),
            player_count: r.connected_count(),
        }).collect();
        list.sort_by(|a,b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        list
    }

    fn broadcast_rooms_list(&self) {
        let msg = ServerMsg::RoomsList { rooms: self.rooms_list() };
        // send to conns not in a room
        for c in self.conns.values() {
            if c.room.is_none() { let _ = c.reply.send(msg.clone()); }
        }
    }

    fn cleanup_rooms(&mut self) {
        let now = now_ts();
        let mut to_remove = Vec::new();
        for (name, room) in self.rooms.iter() {
            if room.connected_count() == 0 {
                if let Some(ab) = room.meta.abandoned_at {
                    if now - ab > 8 * 24 * 60 * 60 { to_remove.push(name.clone()); }
                }
            }
        }
        for name in to_remove { self.rooms.remove(&name); }
        self.save_rooms();
    }

    fn make_unique_name(&self, room: &Room, conn_id: &str, desired: &str) -> String {
        let base = desired.trim();
        let base = if base.is_empty() { "Player" } else { base };
        let base: String = base.chars().take(24).collect();
        if room.players.iter().any(|p| p.connected && p.id != conn_id && p.name.eq_ignore_ascii_case(&base)) {
            let mut n = 2;
            loop {
                let name = format!("{}{}", base, n);
                if !room.players.iter().any(|p| p.connected && p.id != conn_id && p.name.eq_ignore_ascii_case(&name)) { return name; }
                n += 1;
            }
        }
        base
    }

    fn room_mut(&mut self, room_name: &str) -> Option<&mut Room> { self.rooms.get_mut(room_name) }
    fn room(&self, room_name: &str) -> Option<&Room> { self.rooms.get(room_name) }

    fn broadcast_lobby(&self, room_name: &str) {
        if let Some(room) = self.room(room_name) {
            self.send_room(room_name, &ServerMsg::LobbyUpdate {
                room: room_name.to_string(),
                players: room.player_infos(),
                phase: room.game.phase.as_str().to_string(),
            });
        }
    }

    fn broadcast_state(&self, room_name: &str) {
        if let Some(room) = self.room(room_name) {
            for cid in room.conns.keys() {
                let snap = room.game.snapshot(Some(cid), &room.players);
                self.send_to(cid, ServerMsg::State { snapshot: snap });
            }
        }
    }

    fn send_welcome(&self, conn_id: &str, room_name: &str) {
        let Some(room) = self.room(room_name) else { return; };
        let Some(player) = room.players.iter().find(|p| p.id == conn_id) else { return; };
        let snapshot = if room.game.phase == Phase::Playing || room.game.phase == Phase::GameOver {
            Some(room.game.snapshot(Some(conn_id), &room.players))
        } else { None };
        self.send_to(conn_id, ServerMsg::Welcome {
            you: player.info(),
            room: room_name.to_string(),
            phase: room.game.phase.as_str().to_string(),
            players: room.player_infos(),
            game: snapshot,
        });
    }

    fn leave_room_internal(&mut self, conn_id: &str, notify: bool) {
        let room_name = self.conns.get(conn_id).and_then(|c| c.room.clone());
        let Some(room_name) = room_name else { return; };
        if let Some(conn) = self.conns.get_mut(conn_id) { conn.room = None; }
        let mut should_game_over = false;
        let mut became_empty = false;
        if let Some(room) = self.rooms.get_mut(&room_name) {
            room.conns.remove(conn_id);
            if let Some(p) = room.players.iter_mut().find(|p| p.id == conn_id) {
                p.connected = false;
                p.ready = false;
            }
            if room.game.phase == Phase::Playing {
                room.game.remove_player_piece(conn_id);
                let any_connected = room.players.iter().any(|p| p.connected);
                if !any_connected {
                    room.game.reset_to_lobby();
                    room.players.clear();
                } else if room.game.active_pieces.is_empty() {
                    should_game_over = true;
                }
            } else {
                room.players.retain(|p| p.connected);
                if room.players.is_empty() { room.game.reset_to_lobby(); }
            }
            if room.connected_count() == 0 {
                room.meta.abandoned_at = Some(now_ts());
                became_empty = true;
            }
        }
        if should_game_over {
            if let Some(room) = self.rooms.get_mut(&room_name) {
                room.game.phase = Phase::GameOver;
                // game over without a clear killer
            }
            // broadcast game over
            if let Some(room) = self.rooms.get(&room_name) {
                let msg = ServerMsg::GameOver {
                    score: room.game.score,
                    lines: room.game.lines,
                    level: room.game.level,
                    scores: room.game.scores.clone(),
                    killer_id: room.game.killer_id.clone(),
                };
                self.send_room(&room_name, &msg);
                if let Some(room) = self.rooms.get_mut(&room_name) { room.game.reset_to_lobby(); room.players.iter_mut().for_each(|p| p.ready=false); }
            }
        }
        if notify {
            self.broadcast_lobby(&room_name);
            if self.rooms.get(&room_name).map(|r| r.game.phase == Phase::Playing).unwrap_or(false) {
                self.broadcast_state(&room_name);
            }
        }
        if became_empty { self.save_rooms(); }
        self.broadcast_rooms_list();
    }
}

pub fn new_id() -> String {
    let mut n: u64 = rand::random();
    if n == 0 { n = 1; }
    format!("{:016x}", n)
}

fn sanitize_color(input: &str) -> Option<String> {
    let s = input.trim();
    if s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit()) { Some(s.to_lowercase()) } else { None }
}

pub fn spawn_game_loop(mut cmd_rx: mpsc::UnboundedReceiver<Command>) {
    tokio::spawn(async move {
        let persist_path = std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("data").join("rooms.json");
        let mut state = ServerState::new(persist_path);
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(120));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut cleanup = tokio::time::interval(std::time::Duration::from_secs(60));
        cleanup.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_normal: std::collections::HashMap<String, std::time::Instant> = std::collections::HashMap::new();
        let mut last_fast: std::collections::HashMap<String, std::time::Instant> = std::collections::HashMap::new();
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    handle_tick(&mut state, &mut last_normal, &mut last_fast);
                }
                _ = cleanup.tick() => {
                    state.cleanup_rooms();
                    state.broadcast_rooms_list();
                }
                Some(cmd) = cmd_rx.recv() => {
                    handle_command(cmd, &mut state);
                }
                else => break,
            }
        }
    });
}

fn handle_tick(state: &mut ServerState, last_normal: &mut std::collections::HashMap<String, std::time::Instant>, last_fast: &mut std::collections::HashMap<String, std::time::Instant>) {
    let now = std::time::Instant::now();
    let room_names: Vec<String> = state.rooms.keys().cloned().collect();
    for room_name in room_names {
        let (is_playing, interval_ms, has_fast) = if let Some(room) = state.rooms.get(&room_name) {
            (room.game.phase == Phase::Playing || room.game.phase == Phase::Ending, room.game.tick_interval_ms(), room.game.has_fast_pieces())
        } else { continue; };
        if !is_playing { continue; }

        // Normal tick on room's interval
        let do_normal = match last_normal.get(&room_name) {
            Some(t) => now.duration_since(*t).as_millis() as u64 >= interval_ms,
            None => true,
        };
        if do_normal {
            last_normal.insert(room_name.clone(), now);
            let mut game_over_msg: Option<ServerMsg> = None;
            let mut changed = false;
            let mut bubble_hits: Vec<crate::game::BubbleHit> = Vec::new();
            if let Some(room) = state.rooms.get_mut(&room_name) {
                if room.game.phase == Phase::Playing || room.game.phase == Phase::Ending {
                    let (c, hits) = room.game.tick(&room.players);
                    changed = c;
                    bubble_hits = hits;
                    if room.game.phase == Phase::GameOver {
                        record_recent_scores(room);
                        game_over_msg = Some(ServerMsg::GameOver {
                            score: room.game.score,
                            lines: room.game.lines,
                            level: room.game.level,
                            scores: room.game.scores.clone(),
                            killer_id: room.game.killer_id.clone(),
                        });
                        room.players.iter_mut().for_each(|p| p.ready = false);
                    }
                }
            }
            for hit in bubble_hits {
                state.send_room(&room_name, &ServerMsg::BubbleHit { kind: hit.kind.as_str().to_string(), by: hit.by, x: hit.x, y: hit.y });
            }
            if let Some(msg) = game_over_msg {
                state.send_room(&room_name, &msg);
                state.broadcast_lobby(&room_name);
            } else if changed {
                state.broadcast_state(&room_name);
            }
        }

        // Fast extra gravity ticks (smooth fast effect)
        let has_fast = state.rooms.get(&room_name).map(|r| r.game.has_fast_pieces()).unwrap_or(false);
        if has_fast {
            let do_fast = match last_fast.get(&room_name) {
                Some(t) => now.duration_since(*t).as_millis() >= 150,
                None => true,
            };
            if do_fast {
                last_fast.insert(room_name.clone(), now);
                let mut game_over_msg: Option<ServerMsg> = None;
                let mut changed = false;
                let mut bubble_hits: Vec<crate::game::BubbleHit> = Vec::new();
                if let Some(room) = state.rooms.get_mut(&room_name) {
                    if room.game.phase == Phase::Playing {
                        let (c, hits) = room.game.tick_fast(&room.players);
                        changed = c;
                        bubble_hits = hits;
                        if room.game.phase == Phase::GameOver {
                            record_recent_scores(room);
                            game_over_msg = Some(ServerMsg::GameOver {
                                score: room.game.score, lines: room.game.lines, level: room.game.level,
                                scores: room.game.scores.clone(), killer_id: room.game.killer_id.clone(),
                            });
                            room.players.iter_mut().for_each(|p| p.ready = false);
                        }
                    }
                }
                for hit in bubble_hits {
                    state.send_room(&room_name, &ServerMsg::BubbleHit { kind: hit.kind.as_str().to_string(), by: hit.by, x: hit.x, y: hit.y });
                }
                if let Some(msg) = game_over_msg {
                    state.send_room(&room_name, &msg);
                    state.broadcast_lobby(&room_name);
                } else if changed {
                    state.broadcast_state(&room_name);
                }
            }
        }
    }
}

fn handle_command(cmd: Command, state: &mut ServerState) {
    match cmd {
        Command::Join { conn_id, name, ip, requested_id, reply } => {
            let ip = ip.trim().to_string();
            if ip.is_empty() { let _ = reply.send(ServerMsg::Error { message: "Could not determine your IP address.".to_string() }); return; }
            let stable_id = requested_id.unwrap_or_else(|| conn_id.clone()).trim().chars().take(64).collect::<String>();
            let player_id = if stable_id.is_empty() { conn_id.clone() } else { stable_id };
            let desired = name.unwrap_or_else(tetromino::random_name);
            let base = desired.trim();
            let base = if base.is_empty() { "Player" } else { base };
            let base: String = base.chars().take(24).collect();
            let color = tetromino::random_pastel_color();
            state.conns.insert(conn_id.clone(), ConnInfo {
                reply: reply.clone(),
                player_id: player_id.clone(),
                name: base,
                color,
                ip,
                room: None,
            });
            let _ = reply.send(ServerMsg::RoomsList { rooms: state.rooms_list() });
        }
        Command::ListRooms { conn_id } => {
            state.send_to(&conn_id, ServerMsg::RoomsList { rooms: state.rooms_list() });
        }
        Command::CreateRoom { conn_id, name, password } => {
            let room_name = sanitize_room_name(&name);
            if room_name.is_empty() { state.send_to(&conn_id, ServerMsg::Error { message: "Room name is required.".into() }); return; }
            let password = normalize_password(password);
            if state.rooms.contains_key(&room_name) {
                state.send_to(&conn_id, ServerMsg::Error { message: "That room already exists".into() });
                return;
            }
            let pw_for_join = password.clone();
            state.rooms.insert(room_name.clone(), Room::new(RoomMetaPersist {
                name: room_name.clone(),
                password,
                created_at: now_ts(),
                abandoned_at: Some(now_ts()),
            }));
            state.save_rooms();
            // join it (creator knows the password)
            handle_command(Command::JoinRoom { conn_id: conn_id.clone(), name: room_name, password: pw_for_join }, state);
            state.broadcast_rooms_list();
        }
        Command::JoinRoom { conn_id, name, password } => {
            let room_name = sanitize_room_name(&name);
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let (exists, needs_pw, pw_ok) = if let Some(room) = state.rooms.get(&room_name) {
                let ok = match &room.meta.password {
                    None => true,
                    Some(expected) => password.as_ref().map(|p| p.trim() == expected).unwrap_or(false),
                };
                (true, room.meta.password.is_some(), ok)
            } else { (false, false, false) };
            if !exists { state.send_to(&conn_id, ServerMsg::Error { message: "Room not found.".into() }); return; }
            if !pw_ok { state.send_to(&conn_id, ServerMsg::Error { message: if needs_pw { "Password required.".into() } else { "Could not join room.".into() } }); return; }
            // leave current room first
            state.leave_room_internal(&conn_id, true);
            if let Some(c) = state.conns.get_mut(&conn_id) { c.room = Some(room_name.clone()); }

            let mut should_start_as_watcher = false;
            let mut snapshot_for_joiner: Option<ServerMsg> = None;
            if let Some(room) = state.rooms.get_mut(&room_name) {
                room.meta.abandoned_at = None;
                room.conns.insert(conn_id.clone(), conn.reply.clone());
                // remove stale same player id
                let old_same: Vec<Player> = room.players.iter().filter(|p| p.connected && p.id == conn.player_id).cloned().collect();
                for old in &old_same {
                    if let Some(p) = room.players.iter_mut().find(|p| p.id == old.id) { p.connected = false; }
                    if room.game.phase == Phase::Playing { room.game.remove_player_piece(&old.id); }
                }
                room.players.retain(|p| p.connected);
                let desired = conn.name.clone();
                let name = state_make_unique_name(room, &conn.player_id, &desired);
                let color = old_same.first().map(|p| p.color.clone()).unwrap_or_else(|| tetromino::random_pastel_color());
                let watching = if room.game.phase == Phase::Playing { true } else { old_same.first().map(|p| p.watching).unwrap_or(false) };
                let ready = false;
                let recent_scores = old_same.first().map(|p| p.recent_scores.clone()).unwrap_or_default();
                let player = Player { id: conn.player_id.clone(), name, color, ip: conn.ip.clone(), ready, watching, connected: true, recent_scores };
                room.players.retain(|p| p.id != conn.player_id);
                room.players.push(player);
            }
            state.save_rooms();
            state.send_welcome(&conn_id, &room_name);
            state.broadcast_lobby(&room_name);
            if state.rooms.get(&room_name).map(|r| r.game.phase == Phase::Playing).unwrap_or(false) {
                state.broadcast_state(&room_name);
            }
            state.broadcast_rooms_list();
        }
        Command::DeleteRoom { conn_id, name } => {
            let room_name = sanitize_room_name(&name);
            if room_name.is_empty() { return; }
            let can_delete = state.rooms.get(&room_name).map(|r| r.connected_count() == 0).unwrap_or(false);
            if !can_delete {
                state.send_to(&conn_id, ServerMsg::Error { message: "Room can only be deleted when nobody is in it.".into() });
                return;
            }
            state.rooms.remove(&room_name);
            state.save_rooms();
            state.broadcast_rooms_list();
            state.send_to(&conn_id, ServerMsg::RoomsList { rooms: state.rooms_list() });
        }
        Command::LeaveRoom { conn_id } => {
            state.leave_room_internal(&conn_id, true);
            state.send_to(&conn_id, ServerMsg::RoomsList { rooms: state.rooms_list() });
        }
        Command::Disconnect { conn_id } => {
            state.leave_room_internal(&conn_id, true);
            state.conns.remove(&conn_id);
        }
        Command::SetName { conn_id, name } => {
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let Some(room_name) = conn.room.clone() else { return; };
            let desired = name.trim().chars().take(24).collect::<String>();
            let desired = if desired.is_empty() { "Player".to_string() } else { desired };
            if let Some(room) = state.rooms.get_mut(&room_name) {
                let name = state_make_unique_name(room, &conn.player_id, &desired);
                if let Some(p) = room.players.iter_mut().find(|p| p.id == conn.player_id && p.connected) { p.name = name.clone(); }
                if let Some(c) = state.conns.get_mut(&conn_id) { c.name = name; }
            }
            state.broadcast_lobby(&room_name);
        }
        Command::SetColor { conn_id, color } => {
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let Some(room_name) = conn.room.clone() else { return; };
            if let Some(color) = sanitize_color(&color) {
                if let Some(room) = state.rooms.get_mut(&room_name) {
                    if let Some(p) = room.players.iter_mut().find(|p| p.id == conn.player_id && p.connected) { p.color = color.clone(); }
                    if let Some(piece) = room.game.active_pieces.get_mut(&conn.player_id) { piece.color = color.clone(); }
                }
                if let Some(c) = state.conns.get_mut(&conn_id) { c.color = color; }
                state.broadcast_lobby(&room_name);
                if state.rooms.get(&room_name).map(|r| r.game.phase == Phase::Playing).unwrap_or(false) { state.broadcast_state(&room_name); }
            }
        }
        Command::SetReady { conn_id, ready } => {
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let Some(room_name) = conn.room.clone() else { return; };
            let mut should_start = false;
            if let Some(room) = state.rooms.get_mut(&room_name) {
                if room.game.phase != Phase::Lobby { return; }
                if let Some(p) = room.players.iter_mut().find(|p| p.id == conn.player_id && p.connected) { p.ready = ready; if ready { p.watching = false; } }
                let active: Vec<&Player> = room.players.iter().filter(|p| p.connected && !p.watching).collect();
                should_start = !active.is_empty() && active.iter().all(|p| p.ready);
            }
            state.broadcast_lobby(&room_name);
            if should_start { start_room_game(state, &room_name); }
        }
        Command::SetWatching { conn_id, watching } => {
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let Some(room_name) = conn.room.clone() else { return; };
            let mut should_start = false;
            if let Some(room) = state.rooms.get_mut(&room_name) {
                if room.game.phase != Phase::Lobby { return; }
                if let Some(p) = room.players.iter_mut().find(|p| p.id == conn.player_id && p.connected) { p.watching = watching; if watching { p.ready = false; } }
                let active: Vec<&Player> = room.players.iter().filter(|p| p.connected && !p.watching).collect();
                should_start = !active.is_empty() && active.iter().all(|p| p.ready);
            }
            state.broadcast_lobby(&room_name);
            if should_start { start_room_game(state, &room_name); }
        }
        Command::Kick { conn_id, target_id } => {
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let Some(room_name) = conn.room.clone() else { return; };
            if conn.player_id == target_id { return; }
            // target_id is player id
            if let Some(room) = state.rooms.get_mut(&room_name) {
                if room.game.phase != Phase::Lobby { return; }
                if let Some(p) = room.players.iter_mut().find(|p| p.id == target_id && p.connected) {
                    p.connected = false;
                    p.ready = false;
                }
                room.players.retain(|p| p.connected);
            }
            let target_cid = state.conns.iter().find(|(_,c)| c.player_id == target_id && c.room.as_deref() == Some(&room_name)).map(|(k,_)| k.clone());
            if let Some(cid) = target_cid {
                state.send_to(&cid, ServerMsg::Kicked { message: "You were kicked from the lobby. You can join again if you want.".to_string() });
                if let Some(c) = state.conns.get_mut(&cid) { c.room = None; }
                if let Some(room) = state.rooms.get_mut(&room_name) { room.conns.remove(&cid); }
            }
            state.broadcast_lobby(&room_name);
            state.broadcast_rooms_list();
        }
        Command::Input { conn_id, action } => {
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let Some(room_name) = conn.room.clone() else { return; };
            let mut game_over = None;
            let mut changed = false;
            let mut bubble_hits: Vec<crate::game::BubbleHit> = Vec::new();
            if let Some(room) = state.rooms.get_mut(&room_name) {
                if room.game.phase != Phase::Playing { return; }
                let (c, hits) = room.game.apply_input(&conn.player_id, &action, &room.players);
                changed = c;
                bubble_hits = hits;
                if room.game.phase == Phase::GameOver {
                    record_recent_scores(room);
                    game_over = Some(ServerMsg::GameOver {
                        score: room.game.score, lines: room.game.lines, level: room.game.level,
                        scores: room.game.scores.clone(), killer_id: room.game.killer_id.clone(),
                    });
                    room.players.iter_mut().for_each(|p| p.ready = false);
                }
            }
            for hit in bubble_hits {
                state.send_room(&room_name, &ServerMsg::BubbleHit { kind: hit.kind.as_str().to_string(), by: hit.by, x: hit.x, y: hit.y });
            }
            if let Some(msg) = game_over {
                state.send_room(&room_name, &msg);
                state.broadcast_lobby(&room_name); // keep phase=game_over until players choose
            } else if changed {
                state.broadcast_state(&room_name);
            }
        }
        Command::PlayAgain { conn_id } => {
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let Some(room_name) = conn.room.clone() else { return; };
            let mut should_start = false;
            if let Some(room) = state.rooms.get_mut(&room_name) {
                if room.game.phase == Phase::GameOver {
                    if let Some(p) = room.players.iter_mut().find(|p| p.id == conn.player_id && p.connected) { p.ready = true; p.watching = false; }
                    let active: Vec<&Player> = room.players.iter().filter(|p| p.connected && !p.watching).collect();
                    should_start = !active.is_empty() && active.iter().all(|p| p.ready);
                }
            }
            state.broadcast_lobby(&room_name);
            if should_start { start_room_game(state, &room_name); }
        }
        Command::BackToLobby { conn_id } => {
            let Some(conn) = state.conns.get(&conn_id).cloned() else { return; };
            let Some(room_name) = conn.room.clone() else { return; };
            if let Some(room) = state.rooms.get_mut(&room_name) {
                if room.game.phase == Phase::GameOver {
                    room.game.reset_to_lobby();
                    room.players.iter_mut().for_each(|p| p.ready = false);
                    if let Some(p) = room.players.iter_mut().find(|p| p.id == conn.player_id && p.connected) { p.ready = false; }
                } else if room.game.phase == Phase::Lobby {
                    if let Some(p) = room.players.iter_mut().find(|p| p.id == conn.player_id && p.connected) { p.ready = false; }
                }
            }
            state.broadcast_lobby(&room_name);
        }
        Command::Quit { conn_id } => {
            state.leave_room_internal(&conn_id, true);
            state.send_to(&conn_id, ServerMsg::RoomsList { rooms: state.rooms_list() });
        }
        Command::Tick => {}
    }
}

fn state_make_unique_name(room: &Room, conn_id: &str, desired: &str) -> String {
    let base = desired.trim();
    let base = if base.is_empty() { "Player" } else { base };
    let base: String = base.chars().take(24).collect();
    if room.players.iter().any(|p| p.connected && p.id != conn_id && p.name.eq_ignore_ascii_case(&base)) {
        let mut n = 2;
        loop {
            let name = format!("{}{}", base, n);
            if !room.players.iter().any(|p| p.connected && p.id != conn_id && p.name.eq_ignore_ascii_case(&name)) { return name; }
            n += 1;
        }
    }
    base
}

fn record_recent_scores(room: &mut Room) {
    // Record final scores for players who participated in this round.
    for p in room.players.iter_mut() {
        if let Some(score) = room.game.scores.get(&p.id) {
            p.recent_scores.push(*score);
            if p.recent_scores.len() > 5 {
                let start = p.recent_scores.len() - 5;
                p.recent_scores = p.recent_scores[start..].to_vec();
            }
        }
    }
}

fn start_room_game(state: &mut ServerState, room_name: &str) {
    let mut game_over = None;
    {
        let Some(room) = state.rooms.get_mut(room_name) else { return; };
        let players_snapshot = room.players.clone();
        if let Err(e) = room.game.start(&players_snapshot) {
            let _ = e;
            return;
        }
    }
    if let Some(room) = state.rooms.get(room_name) {
        state.send_room(room_name, &ServerMsg::GameStart { board_width: room.game.board.width, board_height: room.game.board.height });
    }
    if let Some(room) = state.rooms.get_mut(room_name) {
        if room.game.phase == Phase::GameOver {
            record_recent_scores(room);
            game_over = Some(ServerMsg::GameOver { score: room.game.score, lines: room.game.lines, level: room.game.level, scores: room.game.scores.clone(), killer_id: room.game.killer_id.clone() });
            room.players.iter_mut().for_each(|p| p.ready=false);
        }
    }
    state.broadcast_state(room_name);
    if let Some(msg) = game_over {
        state.send_room(room_name, &msg);
        state.broadcast_lobby(room_name); // keep phase=game_over until players choose
    }
}

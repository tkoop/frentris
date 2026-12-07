use crate::board::{self, ActivePiece, Board};
use crate::protocol::{GameSnapshot, PlayerInfo};
use crate::tetromino::Kind;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Lobby,
    Playing,
    GameOver,
}

impl Phase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Phase::Lobby => "lobby",
            Phase::Playing => "playing",
            Phase::GameOver => "game_over",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Player {
    pub id: String,
    pub name: String,
    pub color: String,
    pub ip: String,
    pub ready: bool,
    pub connected: bool,
}

impl Player {
    pub fn info(&self) -> PlayerInfo {
        PlayerInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            color: self.color.clone(),
            ip: self.ip.clone(),
            ready: self.ready,
            connected: self.connected,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Game {
    pub phase: Phase,
    pub board: Board,
    pub active_pieces: HashMap<String, ActivePiece>,
    pub bags: HashMap<String, BagState>,
    pub previews: HashMap<String, Kind>,
    pub spawn_xs: HashMap<String, i32>,
    pub score: u32,
    pub lines: u32,
    pub level: u32,
}

impl Game {
    pub fn empty() -> Self {
        Self {
            phase: Phase::Lobby,
            board: Board::new(10, 20),
            active_pieces: HashMap::new(),
            bags: HashMap::new(),
            previews: HashMap::new(),
            spawn_xs: HashMap::new(),
            score: 0,
            lines: 0,
            level: 1,
        }
    }

    pub fn reset_to_lobby(&mut self) {
        self.phase = Phase::Lobby;
        self.board = Board::new(10, 20);
        self.active_pieces.clear();
        self.bags.clear();
        self.previews.clear();
        self.spawn_xs.clear();
        self.score = 0;
        self.lines = 0;
        self.level = 1;
    }

    pub fn start(&mut self, players: &[Player]) -> Result<(), String> {
        let active: Vec<&Player> = players.iter().filter(|p| p.connected).collect();
        if active.is_empty() {
            return Err("No players to start".to_string());
        }
        let n = active.len() as i32;
        let width = 8 * n;
        let height = 20;
        self.board = Board::new(width, height);
        self.active_pieces.clear();
        self.bags.clear();
        self.previews.clear();
        self.score = 0;
        self.lines = 0;
        self.level = 1;
        self.phase = Phase::Playing;
        self.rebuild_bags_and_pieces(&active);
        Ok(())
    }

    fn rebuild_bags_and_pieces(&mut self, active: &[&Player]) {
        let width = self.board.width;
        self.active_pieces.clear();
        self.bags.clear();
        self.previews.clear();
        self.spawn_xs.clear();
        let mut rng = rand::thread_rng();
        for (i, p) in active.iter().enumerate() {
            let mut queue = shuffled_bag(&mut rng);
            let cur = queue.remove(0);
            if queue.is_empty() {
                queue.extend(shuffled_bag(&mut rng));
            }
            let pre = queue[0];
            let spawn_x = board::spawn_x_for_player(i, active.len(), width);
            self.spawn_xs.insert(p.id.clone(), spawn_x);
            let piece = ActivePiece {
                owner_id: p.id.clone(),
                color: p.color.clone(),
                kind: cur,
                rotation: 0,
                x: spawn_x,
                y: 0,
            };
            let can = board::can_place(&self.board, piece.kind, piece.rotation, piece.x, piece.y, &piece.owner_id, &self.active_pieces);
            self.active_pieces.insert(p.id.clone(), piece);
            self.bags.insert(p.id.clone(), BagState { queue });
            self.previews.insert(p.id.clone(), pre);
            if !can {
                self.phase = Phase::GameOver;
            }
        }
    }

    pub fn snapshot(&self, you: Option<&str>, players: &[Player]) -> GameSnapshot {
        let mut previews = HashMap::new();
        for (pid, k) in &self.previews {
            previews.insert(pid.clone(), k.as_str().to_string());
        }
        GameSnapshot {
            board_width: self.board.width,
            board_height: self.board.height,
            locked: self.board.locked_view(),
            active_pieces: self.active_pieces.values().map(|p| p.view()).collect(),
            players: players.iter().map(|p| p.info()).collect(),
            score: self.score,
            lines: self.lines,
            level: self.level,
            phase: self.phase.as_str().to_string(),
            previews,
            you: you.map(|s| s.to_string()),
        }
    }

    pub fn player_ids_with_pieces(&self) -> Vec<String> {
        self.active_pieces.keys().cloned().collect()
    }

    pub fn remove_player_piece(&mut self, player_id: &str) {
        self.active_pieces.remove(player_id);
        self.bags.remove(player_id);
        self.previews.remove(player_id);
    }

    pub fn ensure_piece_for_player(&mut self, player: &Player, _all_players: &[Player]) {
        if self.phase != Phase::Playing {
            return;
        }
        if self.active_pieces.contains_key(&player.id) {
            return;
        }
        // mid-game joiners don't get a piece (they wait in lobby) - but just in case
    }

    pub fn apply_input(&mut self, player_id: &str, action: &str, players: &[Player]) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }
        let Some(piece) = self.active_pieces.get(player_id).cloned() else {
            return false;
        };
        let mut changed = false;
        match action {
            "left" => {
                if board::can_place(&self.board, piece.kind, piece.rotation, piece.x - 1, piece.y, player_id, &self.active_pieces) {
                    if let Some(p) = self.active_pieces.get_mut(player_id) { p.x -= 1; changed = true; }
                }
            }
            "right" => {
                if board::can_place(&self.board, piece.kind, piece.rotation, piece.x + 1, piece.y, player_id, &self.active_pieces) {
                    if let Some(p) = self.active_pieces.get_mut(player_id) { p.x += 1; changed = true; }
                }
            }
            "rotate" => {
                let new_rot = (piece.rotation + 1) % 4;
                for (kx, ky) in [(0,0), (-1,0), (1,0), (-2,0), (2,0), (0,-1)] {
                    if board::can_place(&self.board, piece.kind, new_rot, piece.x + kx, piece.y + ky, player_id, &self.active_pieces) {
                        if let Some(p) = self.active_pieces.get_mut(player_id) {
                            p.rotation = new_rot;
                            p.x += kx;
                            p.y += ky;
                            changed = true;
                        }
                        break;
                    }
                }
            }
            "soft_drop" => {
                changed = self.try_gravity_one(player_id, players);
            }
            "hard_drop" => {
                let mut moved = false;
                loop {
                    let Some(cur) = self.active_pieces.get(player_id).cloned() else { break; };
                    if board::can_place(&self.board, cur.kind, cur.rotation, cur.x, cur.y + 1, player_id, &self.active_pieces) {
                        if let Some(p) = self.active_pieces.get_mut(player_id) { p.y += 1; }
                        moved = true;
                    } else {
                        // blocked - lock only if blocked by floor/locked
                        if !board::can_place_ignore_active(&self.board, cur.kind, cur.rotation, cur.x, cur.y + 1) {
                            self.lock_and_spawn(player_id, players);
                            return true;
                        }
                        // else blocked by active piece only: stop but don't lock
                        break;
                    }
                }
                changed = moved;
            }
            _ => {}
        }
        changed
    }

    // Returns true if something changed (moved or locked/spawned)
    pub fn try_gravity_one(&mut self, player_id: &str, players: &[Player]) -> bool {
        let Some(piece) = self.active_pieces.get(player_id).cloned() else { return false; };
        if board::can_place(&self.board, piece.kind, piece.rotation, piece.x, piece.y + 1, player_id, &self.active_pieces) {
            if let Some(p) = self.active_pieces.get_mut(player_id) { p.y += 1; }
            return true;
        }
        // can't move down. Is it blocked by floor/locked?
        if !board::can_place_ignore_active(&self.board, piece.kind, piece.rotation, piece.x, piece.y + 1) {
            self.lock_and_spawn(player_id, players);
            return true;
        }
        // blocked only by another active piece: do not lock
        false
    }

    pub fn tick(&mut self, players: &[Player]) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }
        // process bottom-most pieces first
        let mut ids: Vec<String> = self.active_pieces.keys().cloned().collect();
        ids.sort_by(|a, b| {
            let ya = self.active_pieces.get(a).map(|p| p.y).unwrap_or(0);
            let yb = self.active_pieces.get(b).map(|p| p.y).unwrap_or(0);
            yb.cmp(&ya).then(a.cmp(b))
        });
        let mut changed = false;
        for id in ids {
            if self.phase != Phase::Playing { break; }
            if !self.active_pieces.contains_key(&id) { continue; }
            if self.try_gravity_one(&id, players) {
                changed = true;
            }
        }
        changed
    }

    fn lock_and_spawn(&mut self, player_id: &str, players: &[Player]) {
        let Some(piece) = self.active_pieces.get(player_id).cloned() else { return; };
        // if any part is above visible board (y < 0) when locking, that's game over condition too
        let locks_above = piece.cells().iter().any(|(_, y)| *y < 0);
        board::lock_piece(&mut self.board, &piece);

        let cleared = board::clear_full_lines(&mut self.board);
        if cleared > 0 {
            let add = match cleared {
                1 => 100,
                2 => 300,
                3 => 500,
                _ => 800,
            } * self.level;
            self.score += add;
            self.lines += cleared;
            self.level = (self.lines / 10) + 1;
        }

        if locks_above {
            self.active_pieces.remove(player_id);
            self.phase = Phase::GameOver;
            return;
        }

        // Move this player's spawn point 1 square to the right (wrap around) after each piece locks.
        if let Some(sx) = self.spawn_xs.get_mut(player_id) {
            let w = self.board.width.max(1);
            *sx = ((*sx + 1) % w + w) % w;
        }

        // spawn next for this player
        self.spawn_next_for(player_id, players);

        // check if spawned piece collides -> game over
        if let Some(newp) = self.active_pieces.get(player_id).cloned() {
            if !board::can_place(&self.board, newp.kind, newp.rotation, newp.x, newp.y, player_id, &self.active_pieces) {
                self.phase = Phase::GameOver;
            }
        }
    }

    fn spawn_next_for(&mut self, player_id: &str, players: &[Player]) {
        let Some(player) = players.iter().find(|p| p.id == player_id).cloned() else {
            self.active_pieces.remove(player_id);
            return;
        };
        let mut bag = self
            .bags
            .get(player_id)
            .cloned()
            .unwrap_or_else(|| BagState {
                queue: shuffled_bag(&mut rand::thread_rng()),
            });
        if bag.queue.is_empty() {
            bag.queue.extend(shuffled_bag(&mut rand::thread_rng()));
        }
        let kind = bag.queue.remove(0);
        if bag.queue.is_empty() {
            bag.queue.extend(shuffled_bag(&mut rand::thread_rng()));
        }
        let preview = bag.queue[0];
        let spawn_x = if let Some(sx) = self.spawn_xs.get(player_id) {
            *sx
        } else {
            let connected: Vec<&Player> = players.iter().filter(|p| p.connected).collect();
            let index = connected.iter().position(|p| p.id == player_id).unwrap_or(0);
            let sx = board::spawn_x_for_player(index, connected.len().max(1), self.board.width);
            self.spawn_xs.insert(player_id.to_string(), sx);
            sx
        };

        let piece = ActivePiece {
            owner_id: player_id.to_string(),
            color: player.color.clone(),
            kind,
            rotation: 0,
            x: spawn_x,
            y: 0,
        };
        self.active_pieces.insert(player_id.to_string(), piece);
        self.previews.insert(player_id.to_string(), preview);
        self.bags.insert(player_id.to_string(), bag);
    }

    pub fn tick_interval_ms(&self) -> u64 {
        // simple curve: start 800ms, -50ms per level, min 120ms
        let base: i64 = 800 - ((self.level as i64 - 1) * 50);
        base.max(120) as u64
    }
}

#[derive(Debug, Clone)]
pub struct BagState {
    pub queue: Vec<Kind>,
}

fn shuffled_bag(rng: &mut impl rand::Rng) -> Vec<Kind> {
    use rand::seq::SliceRandom;
    let mut kinds = Kind::all().to_vec();
    kinds.shuffle(rng);
    kinds
}

// not used but kept simple
fn make_bag_starting_after(_cur: Kind, _pre: Kind) -> BagState {
    let mut rng = rand::thread_rng();
    let mut q = shuffled_bag(&mut rng);
    // ensure preview is at front
    if let Some(pos) = q.iter().position(|k| *k == _pre) {
        q.remove(pos);
    }
    let mut queue = vec![_pre];
    queue.extend(q);
    queue.extend(shuffled_bag(&mut rng));
    BagState { queue }
}

use crate::board::{self, ActivePiece, Board};
use crate::protocol::{BubbleInfo, GameSnapshot, PlayerInfo};
use crate::tetromino::{self, Kind};
use std::collections::HashMap;
use rand::Rng;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Lobby,
    Playing,
    Ending,
    GameOver,
}

impl Phase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Phase::Lobby => "lobby",
            Phase::Playing => "playing",
            Phase::Ending => "ending",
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
    pub watching: bool,
    pub connected: bool,
    pub recent_scores: Vec<i32>,
}

impl Player {
    pub fn info(&self) -> PlayerInfo {
        PlayerInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            color: self.color.clone(),
            ip: self.ip.clone(),
            ready: self.ready,
            watching: self.watching,
            connected: self.connected,
            recent_scores: self.recent_scores.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BubbleKind {
    Black, White, Red, Orange, Purple, Yellow, Brown, Blue, Green, Grey, Beige,
}

impl BubbleKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            BubbleKind::Black => "black",
            BubbleKind::White => "white",
            BubbleKind::Red => "red",
            BubbleKind::Orange => "orange",
            BubbleKind::Purple => "purple",
            BubbleKind::Yellow => "yellow",
            BubbleKind::Brown => "brown",
            BubbleKind::Blue => "blue",
            BubbleKind::Green => "green",
            BubbleKind::Grey => "grey",
            BubbleKind::Beige => "beige",
        }
    }
    pub fn all() -> [BubbleKind; 11] {
        [BubbleKind::Black,BubbleKind::White,BubbleKind::Red,BubbleKind::Orange,BubbleKind::Purple,BubbleKind::Yellow,BubbleKind::Brown,BubbleKind::Blue,BubbleKind::Green,BubbleKind::Grey,BubbleKind::Beige]
    }
}

#[derive(Debug, Clone)]
pub struct Bubble {
    pub id: String,
    pub kind: BubbleKind,
    pub x: i32,
    pub y: i32,
    pub expires_at: u64,
}

#[derive(Debug, Clone)]
pub struct BubbleHit {
    pub kind: BubbleKind,
    pub by: String,
    pub x: i32,
    pub y: i32,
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
    pub scores: HashMap<String, i32>,
    pub killer_id: Option<String>,
    pub bubbles: Vec<Bubble>,
    pub tick_count: u64,
    pub next_bubble_tick: u64,
    pub hidden_respawn: Vec<(String, u64)>, // (player_id, tick_count_when)
    pub ending_ticks: u8,
    pub level_pause_ms: u16,
    pub level_banner: Option<u32>,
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
            scores: HashMap::new(),
            killer_id: None,
            bubbles: Vec::new(),
            tick_count: 0,
            next_bubble_tick: 8,
            hidden_respawn: Vec::new(),
            ending_ticks: 0,
            level_pause_ms: 0,
            level_banner: None,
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
        self.scores.clear();
        self.killer_id = None;
        self.bubbles.clear();
        self.tick_count = 0;
        self.next_bubble_tick = 8;
        self.hidden_respawn.clear();
        self.ending_ticks = 0;
        self.level_pause_ms = 0;
        self.level_banner = None;
    }

    pub fn start(&mut self, players: &[Player]) -> Result<(), String> {
        let active: Vec<&Player> = players.iter().filter(|p| p.connected && !p.watching).collect();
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
        self.level_pause_ms = 2000;
        self.level_banner = Some(1);
        self.rebuild_bags_and_pieces(&active);
        if self.phase != Phase::Playing {
            self.level_pause_ms = 0;
            self.level_banner = None;
        }
        Ok(())
    }

    fn rebuild_bags_and_pieces(&mut self, active: &[&Player]) {
        let width = self.board.width;
        self.active_pieces.clear();
        self.bags.clear();
        self.previews.clear();
        self.spawn_xs.clear();
        self.scores.clear();
        self.killer_id = None;
        let mut rng = rand::thread_rng();
        for (i, p) in active.iter().enumerate() {
            self.scores.insert(p.id.clone(), 0);
            let mut queue = shuffled_bag(&mut rng);
            let cur = queue.remove(0);
            if queue.is_empty() {
                queue.extend(shuffled_bag(&mut rng));
            }
            let pre = queue[0];
            let spawn_x = board::spawn_x_for_player(i, active.len(), width);
            self.spawn_xs.insert(p.id.clone(), spawn_x);
            let mut piece = ActivePiece::new(p.id.clone(), p.color.clone(), cur, 0, spawn_x, 0);
            // Adjust left/right to avoid other active pieces or out-of-bounds, but not locked pieces.
            let base_x = piece.x;
            if !board::can_place(&self.board, piece.kind, piece.rotation, piece.x, piece.y, &piece.owner_id, &self.active_pieces) {
                let mut found = false;
                'nudge: for offset in 1..=self.board.width.max(10) {
                    for cand in [base_x + offset, base_x - offset] {
                        if board::can_place_ignore_active(&self.board, piece.kind, piece.rotation, cand, piece.y)
                            && board::can_place(&self.board, piece.kind, piece.rotation, cand, piece.y, &piece.owner_id, &self.active_pieces) {
                            piece.x = cand;
                            found = true;
                            break 'nudge;
                        }
                    }
                }
                if !found {
                    // last resort: nudge up (still not avoiding locked pieces)
                    let mut guard = 0;
                    while guard < 8 && !board::can_place(&self.board, piece.kind, piece.rotation, piece.x, piece.y, &piece.owner_id, &self.active_pieces) {
                        if !board::can_place_ignore_active(&self.board, piece.kind, piece.rotation, piece.x, piece.y - 1) { break; }
                        piece.y -= 1;
                        guard += 1;
                    }
                }
            }
            let blocked_by_locked = !board::can_place_ignore_active(&self.board, piece.kind, piece.rotation, piece.x, piece.y);
            self.active_pieces.insert(p.id.clone(), piece);
            self.bags.insert(p.id.clone(), BagState { queue });
            self.previews.insert(p.id.clone(), pre);
            if blocked_by_locked {
                self.killer_id = Some(p.id.clone());
                self.phase = Phase::GameOver;
                self.apply_game_over_penalty();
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
            active_pieces: self.active_pieces.values().filter(|p| p.hidden_ticks == 0).map(|p| p.view()).collect(),
            players: players.iter().map(|p| p.info()).collect(),
            score: self.score,
            lines: self.lines,
            level: self.level,
            phase: self.phase.as_str().to_string(),
            previews,
            spawn_xs: self.spawn_xs.clone(),
            scores: self.scores.clone(),
            killer_id: self.killer_id.clone(),
            you: you.map(|s| s.to_string()),
            bubbles: self.bubbles.iter().map(|b| BubbleInfo { id: b.id.clone(), kind: b.kind.as_str().to_string(), x: b.x, y: b.y }).collect(),
            level_banner: self.level_banner,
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

    pub fn apply_input(&mut self, player_id: &str, action: &str, players: &[Player]) -> (bool, Vec<BubbleHit>) {
        if self.phase != Phase::Playing {
            return (false, Vec::new());
        }
        if self.level_pause_ms > 0 {
            return (false, Vec::new());
        }
        let Some(piece) = self.active_pieces.get(player_id).cloned() else {
            return (false, Vec::new());
        };
        if piece.hidden_ticks > 0 { return (false, Vec::new()); }
        let mut changed = false;
        let mut hits = Vec::new();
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
                let (c, h) = self.try_gravity_one(player_id, players);
                changed = c; hits.extend(h);
            }
            "hard_drop" => {
                let mut moved = false;
                loop {
                    let Some(cur) = self.active_pieces.get(player_id).cloned() else { break; };
                    if cur.hidden_ticks > 0 { break; }
                    if board::can_place(&self.board, cur.kind, cur.rotation, cur.x, cur.y + 1, player_id, &self.active_pieces) {
                        if let Some(p) = self.active_pieces.get_mut(player_id) { p.y += 1; }
                        moved = true;
                        hits.extend(self.collect_bubble_hits_for_piece(player_id));
                        self.apply_destruction_for_piece(player_id);
                    } else {
                        if !board::can_place_ignore_active(&self.board, cur.kind, cur.rotation, cur.x, cur.y + 1) {
                            self.lock_and_spawn(player_id, players);
                            return (true, hits);
                        }
                        break;
                    }
                }
                changed = moved;
            }
            _ => {}
        }
        if changed && action != "soft_drop" && action != "hard_drop" {
            hits.extend(self.collect_bubble_hits_for_piece(player_id));
            self.apply_destruction_for_piece(player_id);
        }
        (changed || !hits.is_empty(), hits)
    }

    // Returns (changed, bubble_hits)
    pub fn try_gravity_one(&mut self, player_id: &str, players: &[Player]) -> (bool, Vec<BubbleHit>) {
        let Some(piece) = self.active_pieces.get(player_id).cloned() else { return (false, Vec::new()); };
        if piece.hidden_ticks > 0 { return (false, Vec::new()); }
        let mut hits = Vec::new();

        if piece.chomping {
            // Chomper: plunge downward, destroying locked blocks and other falling pieces in the way.
            let next_cells = board::piece_cells(piece.kind, piece.rotation, piece.x, piece.y + 1);
            // Floor / out-of-bounds means we've reached the bottom.
            if next_cells.iter().any(|(cx, cy)| *cx < 0 || *cx >= self.board.width || *cy >= self.board.height) {
                if let Some(p) = self.active_pieces.get_mut(player_id) { p.chomping = false; }
                self.lock_and_spawn(player_id, players);
                return (true, hits);
            }
            // Destroy locked blocks in the path.
            for (cx, cy) in next_cells {
                if cy >= 0 { self.destroy_locked_at(cx, cy); }
            }
            // Destroy other active pieces in the path.
            let mut to_remove: Vec<String> = Vec::new();
            for (oid, other) in self.active_pieces.iter() {
                if oid == player_id { continue; }
                if other.hidden_ticks > 0 { continue; }
                if other.cells().iter().any(|(ox, oy)| next_cells.iter().any(|(cx, cy)| ox == cx && oy == cy)) {
                    to_remove.push(oid.clone());
                }
            }
            for oid in to_remove {
                self.active_pieces.remove(&oid);
                self.hidden_respawn.retain(|(pid, _)| pid != &oid);
                self.hidden_respawn.push((oid.clone(), self.tick_count + 1));
            }
            // Move down into the cleared space.
            if let Some(p) = self.active_pieces.get_mut(player_id) { p.y += 1; }
            hits.extend(self.collect_bubble_hits_for_piece(player_id));
            return (true, hits);
        }

        if board::can_place(&self.board, piece.kind, piece.rotation, piece.x, piece.y + 1, player_id, &self.active_pieces) {
            if let Some(p) = self.active_pieces.get_mut(player_id) { p.y += 1; }
            hits.extend(self.collect_bubble_hits_for_piece(player_id));
            self.apply_destruction_for_piece(player_id);
            return (true, hits);
        }
        if !board::can_place_ignore_active(&self.board, piece.kind, piece.rotation, piece.x, piece.y + 1) {
            self.lock_and_spawn(player_id, players);
            return (true, hits);
        }
        (false, hits)
    }

    pub fn tick(&mut self, players: &[Player]) -> (bool, Vec<BubbleHit>) {
        if self.phase == Phase::Ending {
            self.tick_count += 1;
            if self.ending_ticks > 0 { self.ending_ticks -= 1; }
            if self.ending_ticks == 0 {
                self.phase = Phase::GameOver;
            }
            return (true, Vec::new());
        }
        if self.phase != Phase::Playing {
            return (false, Vec::new());
        }
        if self.level_pause_ms > 0 {
            let step = self.tick_interval_ms() as u16;
            self.level_pause_ms = self.level_pause_ms.saturating_sub(step);
            if self.level_pause_ms == 0 {
                self.level_banner = None;
            }
            return (true, Vec::new());
        }
        self.tick_count += 1;
        self.process_hidden_respawns(players);
        // expire bubbles
        self.bubbles.retain(|b| b.expires_at > self.tick_count);
        self.maybe_spawn_bubble();
        let mut ids: Vec<String> = self.active_pieces.keys().cloned().collect();
        ids.sort_by(|a, b| {
            let ya = self.active_pieces.get(a).map(|p| p.y).unwrap_or(0);
            let yb = self.active_pieces.get(b).map(|p| p.y).unwrap_or(0);
            yb.cmp(&ya).then(a.cmp(b))
        });
        let mut changed = false;
        let mut hits = Vec::new();
        for id in ids {
            if self.phase != Phase::Playing { break; }
            if !self.active_pieces.contains_key(&id) { continue; }
            let (slow, fast) = self.active_pieces.get(&id).map(|p| (p.slow_left, p.fast_left)).unwrap_or((0,0));
            if slow > 0 {
                if let Some(p) = self.active_pieces.get_mut(&id) { p.slow_left = p.slow_left.saturating_sub(1); }
                // fall only every 5 ticks
                if self.tick_count % 5 != 0 { continue; }
            }
            if fast > 0 { if let Some(p) = self.active_pieces.get_mut(&id) { p.fast_left = p.fast_left.saturating_sub(1); } }
            // normal tick: 1 drop (fast pieces get extra smooth drops via tick_fast)
            {
                if self.phase != Phase::Playing { break; }
                if !self.active_pieces.contains_key(&id) { continue; }
                let (c,h) = self.try_gravity_one(&id, players);
                if c { changed = true; }
                hits.extend(h);
            }
        }
        (changed || !hits.is_empty(), hits)
    }

    pub fn has_fast_pieces(&self) -> bool {
        self.phase == Phase::Playing && self.level_pause_ms == 0 && self.active_pieces.values().any(|p| (p.fast_left > 0 || p.chomping) && p.hidden_ticks == 0)
    }

    pub fn tick_fast(&mut self, players: &[Player]) -> (bool, Vec<BubbleHit>) {
        if self.phase != Phase::Playing { return (false, Vec::new()); }
        if self.level_pause_ms > 0 { return (false, Vec::new()); }
        let mut ids: Vec<String> = self.active_pieces.iter().filter(|(_,p)| (p.fast_left > 0 || p.chomping) && p.hidden_ticks == 0).map(|(id,_)| id.clone()).collect();
        ids.sort_by(|a, b| {
            let ya = self.active_pieces.get(a).map(|p| p.y).unwrap_or(0);
            let yb = self.active_pieces.get(b).map(|p| p.y).unwrap_or(0);
            yb.cmp(&ya).then(a.cmp(b))
        });
        let mut changed = false;
        let mut hits = Vec::new();
        for id in ids {
            if self.phase != Phase::Playing { break; }
            if !self.active_pieces.contains_key(&id) { continue; }
            let (c,h) = self.try_gravity_one(&id, players);
            if c { changed = true; }
            hits.extend(h);
        }
        (changed, hits)
    }

    fn apply_game_over_penalty(&mut self) {
        if let Some(killer) = self.killer_id.clone() {
            let entry = self.scores.entry(killer).or_insert(0);
            *entry -= 20;
        }
    }

    fn award_piece_point(&mut self, player_id: &str) {
        let entry = self.scores.entry(player_id.to_string()).or_insert(0);
        *entry += 1;
    }

    fn trigger_game_over(&mut self, killer_id: &str) {
        if self.phase == Phase::GameOver || self.phase == Phase::Ending {
            return;
        }
        self.killer_id = Some(killer_id.to_string());
        self.apply_game_over_penalty();
        self.phase = Phase::Ending;
        let ms = self.tick_interval_ms().max(1);
        self.ending_ticks = ((1500 + ms - 1) / ms).clamp(2, 20) as u8; // ~1.5s
    }

    fn lock_and_spawn(&mut self, player_id: &str, players: &[Player]) {
        let Some(piece) = self.active_pieces.get(player_id).cloned() else { return; };
        // if any part is above visible board (y < 0) when locking, that's game over condition too
        let locks_above = piece.cells().iter().any(|(_, y)| *y < 0);
        board::lock_piece(&mut self.board, &piece);
        // +1 point for every piece you put down
        self.award_piece_point(player_id);

        let cleared = board::clear_full_lines(&mut self.board);
        if cleared > 0 {
            // If cleared rows shifted locked blocks into active pieces, nudge them up.
            for piece in self.active_pieces.values_mut() {
                let mut guard = 0;
                while guard < 20 && piece.cells().iter().any(|(cx, cy)| *cy >= 0 && self.board.get(*cx, *cy).is_some()) {
                    piece.y -= 1;
                    guard += 1;
                }
            }
            let add = match cleared {
                1 => 100,
                2 => 300,
                3 => 500,
                _ => 800,
            } * self.level;
            self.score += add;
            self.lines += cleared;
            let new_level = (self.lines / 10) + 1;
            if new_level > self.level {
                self.level = new_level;
                self.level_pause_ms = 2000;
                self.level_banner = Some(new_level);
            } else {
                self.level = new_level;
            }
        }

        if locks_above {
            self.active_pieces.remove(player_id);
            self.trigger_game_over(player_id);
            return;
        }

        // Move this player's spawn point 3 squares to the right (wrap around) after each piece locks.
        if let Some(sx) = self.spawn_xs.get_mut(player_id) {
            let w = self.board.width.max(1);
            *sx = ((*sx + 3) % w + w) % w;
        }

        // spawn next for this player
        self.spawn_next_for(player_id, players);

        // check if spawned piece collides -> game over only if blocked by locked/floor.
        if let Some(newp) = self.active_pieces.get(player_id).cloned() {
            if !board::can_place_ignore_active(&self.board, newp.kind, newp.rotation, newp.x, newp.y) {
                self.trigger_game_over(player_id);
            } else if !board::can_place(&self.board, newp.kind, newp.rotation, newp.x, newp.y, player_id, &self.active_pieces) {
                // Blocked only by another active piece: nudge up until free.
                let mut guard = 0;
                loop {
                    if guard >= 8 { break; }
                    let Some(p) = self.active_pieces.get(player_id).cloned() else { break; };
                    if board::can_place(&self.board, p.kind, p.rotation, p.x, p.y, player_id, &self.active_pieces) { break; }
                    if !board::can_place_ignore_active(&self.board, p.kind, p.rotation, p.x, p.y - 1) { break; }
                    if let Some(pm) = self.active_pieces.get_mut(player_id) { pm.y -= 1; }
                    guard += 1;
                }
                if let Some(p2) = self.active_pieces.get(player_id).cloned() {
                    if !board::can_place_ignore_active(&self.board, p2.kind, p2.rotation, p2.x, p2.y) {
                        self.trigger_game_over(player_id);
                    }
                }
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
        let base_spawn_x = if let Some(sx) = self.spawn_xs.get(player_id) {
            *sx
        } else {
            let connected: Vec<&Player> = players.iter().filter(|p| p.connected).collect();
            let index = connected.iter().position(|p| p.id == player_id).unwrap_or(0);
            let sx = board::spawn_x_for_player(index, connected.len().max(1), self.board.width);
            self.spawn_xs.insert(player_id.to_string(), sx);
            sx
        };

        // Try the logical spawn point first.
        // You may adjust left/right to avoid other active pieces,
        // but NOT to avoid locked/settled pieces (that means board is filled up).
        let mut spawn_x = base_spawn_x;
        let mut spawn_y = 0i32;
        let mut found = false;
        let max_off = self.board.width.max(10);

        // First pass: find a spot near base that is free of locked/bounds AND free of active pieces.
        // (We may nudge left/right for bounds or active pieces; locked blocks mean game over.)
        'search: for offset in 0..=max_off {
            for cand in [base_spawn_x + offset, base_spawn_x - offset] {
                if !board::can_place_ignore_active(&self.board, kind, 0, cand, 0) {
                    continue; // out of bounds or blocked by locked pieces
                }
                if board::can_place(&self.board, kind, 0, cand, 0, player_id, &self.active_pieces) {
                    spawn_x = cand;
                    spawn_y = 0;
                    found = true;
                    break 'search;
                }
            }
        }

        // Second pass: if all valid (non-locked) spots are occupied by active pieces, try nudging up.
        if !found {
            'up: for y_try in [-1, -2, -3, -4] {
                for offset in 0..=max_off {
                    for cand in [base_spawn_x + offset, base_spawn_x - offset] {
                        if !board::can_place_ignore_active(&self.board, kind, 0, cand, y_try) {
                            continue;
                        }
                        if board::can_place(&self.board, kind, 0, cand, y_try, player_id, &self.active_pieces) {
                            spawn_x = cand;
                            spawn_y = y_try;
                            found = true;
                            break 'up;
                        }
                    }
                }
            }
        }

        if !found {
            // No legal spawn found. If the base spot is blocked by locked pieces, it's game over.
            // Otherwise keep base (caller will handle).
            spawn_x = base_spawn_x;
            spawn_y = 0;
        }

        let piece = ActivePiece::new(player_id.to_string(), player.color.clone(), kind, 0, spawn_x, spawn_y);
        self.active_pieces.insert(player_id.to_string(), piece);
        self.previews.insert(player_id.to_string(), preview);
        self.bags.insert(player_id.to_string(), bag);
    }

    pub fn tick_interval_ms(&self) -> u64 {
        // simple curve: start 800ms, -50ms per level, min 120ms
        let base: i64 = 800 - ((self.level as i64 - 1) * 50);
        base.max(120) as u64
    }

    fn random_empty_cell(&self) -> Option<(i32,i32)> {
        let mut rng = rand::thread_rng();
        for _ in 0..60 {
            let x = rng.gen_range(0..self.board.width);
            let y = rng.gen_range(1..self.board.height); // never on top row
            if self.board.get(x, y).is_some() { continue; }
            if self.bubbles.iter().any(|b| b.x == x && b.y == y) { continue; }
            if self.active_pieces.values().any(|p| p.hidden_ticks == 0 && p.cells().iter().any(|(cx,cy)| *cx==x && *cy==y)) { continue; }
            return Some((x,y));
        }
        None
    }

    pub fn maybe_spawn_bubble(&mut self) {
        if self.phase != Phase::Playing { return; }
        if self.tick_count < self.next_bubble_tick { return; }
        if self.bubbles.len() >= 5 { self.next_bubble_tick = self.tick_count + 6; return; }
        if let Some((x,y)) = self.random_empty_cell() {
            let mut rng = rand::thread_rng();
            let all = BubbleKind::all();
            let kind = all[rng.gen_range(0..all.len())];
            let id = format!("b{:x}{:x}", self.tick_count, rng.gen::<u32>());
            let expires_at = self.tick_count + rng.gen_range(10..22); // random lifetime
            self.bubbles.push(Bubble { id, kind, x, y, expires_at });
        }
        let mut rng = rand::thread_rng();
        self.next_bubble_tick = self.tick_count + rng.gen_range(8..16);
    }

    pub fn take_bubble_hits(&mut self) -> Vec<BubbleHit> {
        // handled inline; kept for API completeness
        Vec::new()
    }

    fn bubble_at(&self, x:i32, y:i32) -> Option<usize> {
        self.bubbles.iter().position(|b| b.x==x && b.y==y)
    }

    pub fn collect_bubble_hits_for_piece(&mut self, player_id: &str) -> Vec<BubbleHit> {
        let mut hits = Vec::new();
        let Some(piece) = self.active_pieces.get(player_id).cloned() else { return hits; };
        if piece.hidden_ticks > 0 { return hits; }
        let cells = piece.cells();
        let mut consumed: Vec<usize> = Vec::new();
        for (cx,cy) in cells {
            if let Some(idx) = self.bubble_at(cx,cy) {
                if !consumed.contains(&idx) { consumed.push(idx); }
            }
        }
        // process in reverse order to remove safely
        consumed.sort();
        consumed.dedup();
        for idx in consumed.into_iter().rev() {
            let b = self.bubbles.remove(idx);
            hits.push(BubbleHit { kind: b.kind, by: player_id.to_string(), x: b.x, y: b.y });
            self.apply_bubble_effect(player_id, b.kind, b.x, b.y);
        }
        hits
    }

    fn apply_bubble_effect(&mut self, player_id: &str, kind: BubbleKind, bubble_x: i32, bubble_y: i32) {
        match kind {
            BubbleKind::Black => {
                if let Some(p) = self.active_pieces.get_mut(player_id) { p.fast_left = 60; p.slow_left = 0; }
            }
            BubbleKind::White => {
                if let Some(p) = self.active_pieces.get_mut(player_id) { p.slow_left = 60; p.fast_left = 0; }
            }
            BubbleKind::Red => {
                if let Some(p) = self.active_pieces.get_mut(player_id) {
                    p.chomping = true;
                    p.destructive_left = 0;
                    p.slow_left = 0;
                    p.fast_left = 0;
                }
                // Immediately chomp anything already overlapped at the point of contact.
                if let Some(piece) = self.active_pieces.get(player_id).cloned() {
                    for (cx, cy) in piece.cells() {
                        if cy >= 0 { self.destroy_locked_at(cx, cy); }
                    }
                    let mut to_remove: Vec<String> = Vec::new();
                    for (oid, other) in self.active_pieces.iter() {
                        if oid == player_id { continue; }
                        if other.hidden_ticks > 0 { continue; }
                        if other.cells().iter().any(|(ox, oy)| piece.cells().iter().any(|(cx, cy)| ox == cx && oy == cy)) {
                            to_remove.push(oid.clone());
                        }
                    }
                    for oid in to_remove {
                        self.active_pieces.remove(&oid);
                        self.hidden_respawn.retain(|(pid, _)| pid != &oid);
                        self.hidden_respawn.push((oid, self.tick_count + 1));
                    }
                }
            }
            BubbleKind::Orange => {
                let mut rng = rand::thread_rng();
                let kinds = Kind::all();
                let cur = self.active_pieces.get(player_id).map(|p| p.kind);
                let mut options: Vec<Kind> = kinds.iter().copied().filter(|k| Some(*k) != cur).collect();
                if options.is_empty() { options = kinds.to_vec(); }
                let new_kind = options[rng.gen_range(0..options.len())];
                if let Some(p) = self.active_pieces.get_mut(player_id) {
                    p.kind = new_kind;
                    // try to keep in bounds
                    for (kx,ky) in [(0,0),(-1,0),(1,0),(0,-1),(0,-2),(-2,0),(2,0)] {
                        if board::can_place_ignore_active(&self.board, p.kind, p.rotation, p.x+kx, p.y+ky) {
                            p.x += kx; p.y += ky; break;
                        }
                    }
                }
            }
            BubbleKind::Purple => {
                // rotate pieces among player slots (changes owner+color+control)
                let mut ids: Vec<String> = self.active_pieces.keys().cloned().collect();
                ids.sort();
                if ids.len() > 1 {
                    let mut pieces: Vec<ActivePiece> = ids.iter().filter_map(|id| self.active_pieces.get(id).cloned()).collect();
                    if pieces.len() == ids.len() {
                        // rotate pieces to the right: each player gets previous player's piece
                        let last = pieces.pop().unwrap();
                        pieces.insert(0, last);
                        for (id, mut piece) in ids.iter().zip(pieces.into_iter()) {
                            piece.owner_id = id.clone();
                            // keep piece color as-is? better set to that player's color
                            // find player color from current players not available here; keep existing color
                            self.active_pieces.insert(id.clone(), piece);
                        }
                        // fix colors to match actual player colors by looking up from remaining info
                        // (colors will update on next state; keep as-is)
                    }
                }
            }
            BubbleKind::Yellow => {
                let ids: Vec<String> = self.active_pieces.keys().cloned().collect();
                for id in ids {
                    if let Some(p) = self.active_pieces.get_mut(&id) { p.y -= 7; }
                }
            }
            BubbleKind::Brown => {
                let ids: Vec<String> = self.active_pieces.keys().cloned().collect();
                for id in ids {
                    for _ in 0..3 {
                        let Some(cur) = self.active_pieces.get(&id).cloned() else { break; };
                        if board::can_place_ignore_active(&self.board, cur.kind, cur.rotation, cur.x, cur.y + 1) {
                            if let Some(p) = self.active_pieces.get_mut(&id) { p.y += 1; }
                        } else { break; }
                    }
                }
            }
            BubbleKind::Blue => {
                if let Some(p) = self.active_pieces.get_mut(player_id) {
                    let old_kind = p.kind; let old_rot = p.rotation; let old_x = p.x; let old_y = p.y;
                    p.kind = Kind::I; p.rotation = 1;
                    // Align the 1-wide vertical I (rotation 1 column is x+2) to the bubble's square.
                    p.x = bubble_x - 2;
                    p.y = bubble_y - 1;
                    if !board::can_place_ignore_active(&self.board, p.kind, p.rotation, p.x, p.y) {
                        // try nudges (prefer keeping column aligned)
                        let mut ok = false;
                        for (kx,ky) in [(0,0),(0,-1),(0,1),(0,-2),(0,2),(-1,0),(1,0),(-2,0),(2,0)] {
                            if board::can_place_ignore_active(&self.board, p.kind, p.rotation, p.x+kx, p.y+ky) { p.x+=kx; p.y+=ky; ok=true; break; }
                        }
                        if !ok { p.kind = old_kind; p.rotation = old_rot; p.x = old_x; p.y = old_y; }
                    }
                }
            }
            BubbleKind::Green => {
                // remove 3 rows off the bottom: shift everything down by 3, top becomes empty
                let w = self.board.width; let h = self.board.height;
                for _ in 0..3 {
                    // remove bottom row by shifting all rows down
                    for y in (1..h).rev() {
                        for x in 0..w {
                            let cell = self.board.get(x, y-1).cloned();
                            self.board.set(x, y, cell);
                        }
                    }
                    for x in 0..w { self.board.set(x, 0, None); }
                }
                // nudge active pieces down if possible? they should fall naturally; but keep them.
                let ids: Vec<String> = self.active_pieces.keys().cloned().collect();
                for id in ids {
                    if let Some(p) = self.active_pieces.get_mut(&id) {
                        p.y += 3;
                    }
                }
            }
            BubbleKind::Grey => {
                let others: Vec<String> = self.active_pieces.keys().filter(|id| *id != &player_id).cloned().collect();
                for id in others {
                    self.active_pieces.remove(&id);
                    self.hidden_respawn.retain(|(pid,_)| pid != &id);
                    self.hidden_respawn.push((id, self.tick_count + 5)); // ~4s at 800ms
                }
            }
            BubbleKind::Beige => {
                let ids: Vec<String> = self.active_pieces.keys().cloned().collect();
                for id in ids {
                    if let Some(p) = self.active_pieces.get_mut(&id) {
                        let old_kind = p.kind; let old_rot = p.rotation;
                        p.kind = Kind::I; p.rotation = 1;
                        if !board::can_place_ignore_active(&self.board, p.kind, p.rotation, p.x, p.y) {
                            let mut ok = false;
                            for (kx,ky) in [(0,0),(-1,0),(1,0),(-2,0),(2,0),(0,-1),(0,1)] {
                                if board::can_place_ignore_active(&self.board, p.kind, p.rotation, p.x+kx, p.y+ky) { p.x+=kx; p.y+=ky; ok=true; break; }
                            }
                            if !ok { p.kind = old_kind; p.rotation = old_rot; }
                        }
                    }
                    self.previews.insert(id, Kind::I);
                }
            }
        }
    }

    fn destroy_locked_at(&mut self, x:i32, y:i32) -> bool {
        if self.board.get(x,y).is_some() { self.board.set(x,y,None); return true; }
        false
    }

    pub fn apply_destruction_for_piece(&mut self, player_id:&str) {
        let Some(piece) = self.active_pieces.get(player_id).cloned() else { return; };
        if piece.destructive_left == 0 { return; }
        let mut left = piece.destructive_left;
        // destroy locked cells overlapped
        for (cx,cy) in piece.cells() {
            if left == 0 { break; }
            if self.destroy_locked_at(cx,cy) { left -= 1; }
        }
        // destroy other active pieces' cells by removing those pieces (harsh but simple)
        let mut to_remove: Vec<String> = Vec::new();
        for (oid, other) in self.active_pieces.iter() {
            if oid == player_id { continue; }
            if other.hidden_ticks > 0 { continue; }
            let hit = other.cells().iter().any(|(cx,cy)| piece.cells().iter().any(|(px,py)| px==cx && py==cy));
            if hit && left > 0 { to_remove.push(oid.clone()); left = left.saturating_sub(4); }
        }
        for oid in to_remove { self.active_pieces.remove(&oid); self.hidden_respawn.push((oid.clone(), self.tick_count + 1)); }
        if let Some(p) = self.active_pieces.get_mut(player_id) { p.destructive_left = left; }
    }

    pub fn process_hidden_respawns(&mut self, players: &[Player]) {
        let due: Vec<String> = self.hidden_respawn.iter().filter(|(_,t)| *t <= self.tick_count).map(|(id,_)| id.clone()).collect();
        if due.is_empty() { return; }
        self.hidden_respawn.retain(|(_,t)| *t > self.tick_count);
        for id in due {
            if let Some(p) = self.active_pieces.get_mut(&id) { p.hidden_ticks = 0; }
            if !self.active_pieces.contains_key(&id) {
                // respawn if player still connected
                if players.iter().any(|pl| pl.id == id && pl.connected) {
                    self.spawn_next_for(&id, players);
                }
            }
        }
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

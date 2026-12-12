use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub id: String,
    pub name: String,
    pub color: String,
    pub ip: String,
    pub ready: bool,
    pub watching: bool,
    pub connected: bool,
    pub recent_scores: Vec<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellView {
    pub color: String,
    pub owner_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivePieceView {
    pub owner_id: String,
    pub color: String,
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub rotation: u8,
    pub cells: Vec<[i32; 2]>, // [x, y] board coordinates
    #[serde(default)]
    pub chomping: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BubbleInfo {
    pub id: String,
    pub kind: String,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomSummary {
    pub name: String,
    pub has_password: bool,
    pub player_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Hello { name: Option<String>, player_id: Option<String> },
    ListRooms {},
    CreateRoom { name: String, password: Option<String> },
    JoinRoom { name: String, password: Option<String> },
    DeleteRoom { name: String },
    LeaveRoom {},
    SetName { name: String },
    SetColor { color: String },
    SetReady { ready: bool },
    SetWatching { watching: bool },
    Kick { target_id: String },
    Input { action: String },
    PlayAgain {},
    BackToLobby {},
    Quit {},
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyState {
    pub players: Vec<PlayerInfo>,
    pub phase: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameSnapshot {
    pub board_width: i32,
    pub board_height: i32,
    pub locked: Vec<Option<CellView>>, // row-major, len = width*height
    pub active_pieces: Vec<ActivePieceView>,
    pub players: Vec<PlayerInfo>,
    pub score: u32,
    pub lines: u32,
    pub level: u32,
    pub phase: String,
    pub previews: std::collections::HashMap<String, String>, // player_id -> kind
    pub spawn_xs: std::collections::HashMap<String, i32>, // player_id -> next spawn x
    pub scores: std::collections::HashMap<String, i32>, // per-player points
    pub killer_id: Option<String>,
    pub you: Option<String>,
    pub bubbles: Vec<BubbleInfo>,
    #[serde(default)]
    pub level_banner: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Welcome {
        you: PlayerInfo,
        room: String,
        phase: String,
        players: Vec<PlayerInfo>,
        game: Option<GameSnapshot>,
    },
    RoomsList {
        rooms: Vec<RoomSummary>,
    },
    RoomJoined {
        room: String,
        has_password: bool,
        phase: String,
        players: Vec<PlayerInfo>,
        game: Option<GameSnapshot>,
    },
    LobbyUpdate {
        room: String,
        players: Vec<PlayerInfo>,
        phase: String,
    },
    GameStart {
        board_width: i32,
        board_height: i32,
    },
    State {
        snapshot: GameSnapshot,
    },
    GameOver {
        score: u32,
        lines: u32,
        level: u32,
        scores: std::collections::HashMap<String, i32>,
        killer_id: Option<String>,
    },
    Kicked {
        message: String,
    },
    BubbleHit {
        kind: String,
        by: String,
        x: i32,
        y: i32,
    },
    Error {
        message: String,
    },
}

use crate::protocol::{ActivePieceView, CellView};
use crate::tetromino::{self, Kind};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Cell {
    pub color: String,
    pub owner_id: String,
}

#[derive(Debug, Clone)]
pub struct ActivePiece {
    pub owner_id: String,
    pub color: String,
    pub kind: Kind,
    pub rotation: u8,
    pub x: i32,
    pub y: i32,
    pub destructive_left: u8,
    pub slow_left: u16,
    pub fast_left: u16,
    pub hidden_ticks: u16,
    pub chomping: bool,
}

impl ActivePiece {
    pub fn new(owner_id: String, color: String, kind: Kind, rotation: u8, x: i32, y: i32) -> Self {
        Self { owner_id, color, kind, rotation, x, y, destructive_left: 0, slow_left: 0, fast_left: 0, hidden_ticks: 0, chomping: false }
    }

    pub fn cells(&self) -> [(i32, i32); 4] {
        let offs = tetromino::cells(self.kind, self.rotation);
        [
            (self.x + offs[0].0, self.y + offs[0].1),
            (self.x + offs[1].0, self.y + offs[1].1),
            (self.x + offs[2].0, self.y + offs[2].1),
            (self.x + offs[3].0, self.y + offs[3].1),
        ]
    }

    pub fn view(&self) -> ActivePieceView {
        ActivePieceView {
            owner_id: self.owner_id.clone(),
            color: self.color.clone(),
            kind: self.kind.as_str().to_string(),
            x: self.x,
            y: self.y,
            rotation: self.rotation,
            cells: self.cells().iter().map(|(x, y)| [*x, *y]).collect(),
            chomping: self.chomping,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Board {
    pub width: i32,
    pub height: i32,
    pub cells: Vec<Option<Cell>>, // row-major, y*width+x
}

impl Board {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            cells: vec![None; (width * height) as usize],
        }
    }

    pub fn idx(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || x >= self.width || y < 0 || y >= self.height {
            return None;
        }
        Some((y * self.width + x) as usize)
    }

    pub fn get(&self, x: i32, y: i32) -> Option<&Cell> {
        self.idx(x, y).and_then(|i| self.cells[i].as_ref())
    }

    pub fn set(&mut self, x: i32, y: i32, cell: Option<Cell>) {
        if let Some(i) = self.idx(x, y) {
            self.cells[i] = cell;
        }
    }

    pub fn is_locked(&self, x: i32, y: i32) -> bool {
        if x < 0 || x >= self.width || y >= self.height {
            return true; // walls/floor
        }
        if y < 0 {
            return false; // above board is free (spawn buffer)
        }
        self.get(x, y).is_some()
    }

    pub fn locked_view(&self) -> Vec<Option<CellView>> {
        self.cells
            .iter()
            .map(|c| {
                c.as_ref().map(|cell| CellView {
                    color: cell.color.clone(),
                    owner_id: cell.owner_id.clone(),
                })
            })
            .collect()
    }
}

pub fn piece_cells(kind: Kind, rotation: u8, x: i32, y: i32) -> [(i32, i32); 4] {
    let offs = tetromino::cells(kind, rotation);
    [
        (x + offs[0].0, y + offs[0].1),
        (x + offs[1].0, y + offs[1].1),
        (x + offs[2].0, y + offs[2].1),
        (x + offs[3].0, y + offs[3].1),
    ]
}

pub fn can_place(
    board: &Board,
    kind: Kind,
    rotation: u8,
    x: i32,
    y: i32,
    owner_id: &str,
    active_pieces: &HashMap<String, ActivePiece>,
) -> bool {
    for (cx, cy) in piece_cells(kind, rotation, x, y) {
        // walls/floor
        if cx < 0 || cx >= board.width || cy >= board.height {
            return false;
        }
        // above board is allowed
        if cy >= 0 && board.get(cx, cy).is_some() {
            return false;
        }
        // collision with other active pieces
        for (oid, other) in active_pieces.iter() {
            if oid == owner_id {
                continue;
            }
            for (ox, oy) in other.cells() {
                if ox == cx && oy == cy {
                    return false;
                }
            }
        }
    }
    true
}

pub fn can_place_ignore_active(
    board: &Board,
    kind: Kind,
    rotation: u8,
    x: i32,
    y: i32,
) -> bool {
    for (cx, cy) in piece_cells(kind, rotation, x, y) {
        if cx < 0 || cx >= board.width || cy >= board.height {
            return false;
        }
        if cy >= 0 && board.get(cx, cy).is_some() {
            return false;
        }
    }
    true
}

pub fn lock_piece(board: &mut Board, piece: &ActivePiece) {
    for (cx, cy) in piece.cells() {
        if cy >= 0 && cy < board.height && cx >= 0 && cx < board.width {
            board.set(
                cx,
                cy,
                Some(Cell {
                    color: piece.color.clone(),
                    owner_id: piece.owner_id.clone(),
                }),
            );
        }
    }
}

pub fn clear_full_lines(board: &mut Board) -> u32 {
    let mut cleared = 0u32;
    let mut y = board.height - 1;
    while y >= 0 {
        let full = (0..board.width).all(|x| board.get(x, y).is_some());
        if full {
            // remove row y and shift everything above down
            for row in (1..=y).rev() {
                for x in 0..board.width {
                    let above = board.get(x, row - 1).cloned();
                    board.set(x, row, above);
                }
            }
            // clear top row
            for x in 0..board.width {
                board.set(x, 0, None);
            }
            cleared += 1;
            // don't decrement y, recheck same row
        } else {
            y -= 1;
        }
    }
    cleared
}

pub fn spawn_x_for_player(index: usize, total: usize, board_width: i32) -> i32 {
    if total == 0 {
        return 0;
    }
    let segment = board_width as f32 / total as f32;
    let center = (index as f32 + 0.5) * segment;
    (center.round() as i32) - 2 // tetromino shapes are ~4 wide
}

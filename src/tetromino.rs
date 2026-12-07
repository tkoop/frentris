use rand::seq::SliceRandom;
use rand::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    I,
    O,
    T,
    S,
    Z,
    J,
    L,
}

impl Kind {
    pub fn all() -> [Kind; 7] {
        [Kind::I, Kind::O, Kind::T, Kind::S, Kind::Z, Kind::J, Kind::L]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Kind::I => "I",
            Kind::O => "O",
            Kind::T => "T",
            Kind::S => "S",
            Kind::Z => "Z",
            Kind::J => "J",
            Kind::L => "L",
        }
    }
}

// Rotation states: 0,1,2,3 (clockwise). Each returns 4 (x,y) offsets.
pub fn cells(kind: Kind, rotation: u8) -> [(i32, i32); 4] {
    let r = rotation % 4;
    match kind {
        Kind::I => match r {
            0 => [(0, 1), (1, 1), (2, 1), (3, 1)],
            1 => [(2, 0), (2, 1), (2, 2), (2, 3)],
            2 => [(0, 2), (1, 2), (2, 2), (3, 2)],
            _ => [(1, 0), (1, 1), (1, 2), (1, 3)],
        },
        Kind::O => [(1, 0), (2, 0), (1, 1), (2, 1)],
        Kind::T => match r {
            0 => [(1, 0), (0, 1), (1, 1), (2, 1)],
            1 => [(1, 0), (1, 1), (2, 1), (1, 2)],
            2 => [(0, 1), (1, 1), (2, 1), (1, 2)],
            _ => [(1, 0), (0, 1), (1, 1), (1, 2)],
        },
        Kind::S => match r {
            0 => [(1, 0), (2, 0), (0, 1), (1, 1)],
            1 => [(1, 0), (1, 1), (2, 1), (2, 2)],
            2 => [(1, 1), (2, 1), (0, 2), (1, 2)],
            _ => [(0, 0), (0, 1), (1, 1), (1, 2)],
        },
        Kind::Z => match r {
            0 => [(0, 0), (1, 0), (1, 1), (2, 1)],
            1 => [(2, 0), (1, 1), (2, 1), (1, 2)],
            2 => [(0, 1), (1, 1), (1, 2), (2, 2)],
            _ => [(1, 0), (0, 1), (1, 1), (0, 2)],
        },
        Kind::J => match r {
            0 => [(0, 0), (0, 1), (1, 1), (2, 1)],
            1 => [(1, 0), (2, 0), (1, 1), (1, 2)],
            2 => [(0, 1), (1, 1), (2, 1), (2, 2)],
            _ => [(1, 0), (1, 1), (0, 2), (1, 2)],
        },
        Kind::L => match r {
            0 => [(2, 0), (0, 1), (1, 1), (2, 1)],
            1 => [(1, 0), (1, 1), (1, 2), (2, 2)],
            2 => [(0, 1), (1, 1), (2, 1), (0, 2)],
            _ => [(0, 0), (1, 0), (1, 1), (1, 2)],
        },
    }
}

#[derive(Debug, Clone)]
pub struct Bag {
    queue: Vec<Kind>,
}

impl Bag {
    pub fn new() -> Self {
        let mut b = Bag { queue: Vec::new() };
        b.refill();
        b
    }

    fn refill(&mut self) {
        let mut kinds = Kind::all().to_vec();
        let mut rng = rand::thread_rng();
        kinds.shuffle(&mut rng);
        // append so front is next
        let mut new_queue = kinds;
        new_queue.extend(self.queue.drain(..));
        self.queue = new_queue;
    }

    pub fn next(&mut self) -> Kind {
        if self.queue.is_empty() {
            self.refill();
        }
        // ensure there's always something after
        if self.queue.len() <= 1 {
            // refill but keep current front
            let front = self.queue.pop();
            self.refill();
            if let Some(f) = front {
                // put front back at front
                let mut q = vec![f];
                q.extend(self.queue.drain(..));
                self.queue = q;
            }
        }
        let k = self.queue.remove(0);
        if self.queue.is_empty() {
            self.refill();
        }
        k
    }

    pub fn peek(&self) -> Kind {
        self.queue.first().copied().unwrap_or(Kind::T)
    }
}

pub fn random_pastel_color() -> String {
    let mut rng = rand::thread_rng();
    // pastel: high lightness via mixing with white
    let r: u8 = rng.gen_range(120..=255);
    let g: u8 = rng.gen_range(120..=255);
    let b: u8 = rng.gen_range(120..=255);
    // bias toward pastel by averaging with 210
    let r = ((r as u16 + 210) / 2) as u8;
    let g = ((g as u16 + 210) / 2) as u8;
    let b = ((b as u16 + 210) / 2) as u8;
    format!("#{:02x}{:02x}{:02x}", r, g, b)
}

pub fn random_name() -> String {
    let mut rng = rand::thread_rng();
    let adjs = [
        "Happy", "Sunny", "Bouncy", "Cozy", "Mellow", "Fuzzy", "Zippy", "Peppy", "Jolly",
        "Snappy", "Chill", "Dandy", "Perky", "Witty", "Brisk", "Lucky", "Plucky", "Cheery",
    ];
    let nouns = [
        "Otter", "Panda", "Lemon", "Mochi", "Waffle", "Pixel", "Cloud", "Comet", "Koala",
        "Dolphin", "Peach", "Noodle", "Sprout", "Biscuit", "Puffin", "Button", "Mango", "Rocket",
    ];
    let n: u16 = rng.gen_range(10..=99);
    format!("{}{}{}", adjs[rng.gen_range(0..adjs.len())], nouns[rng.gen_range(0..nouns.len())], n)
}

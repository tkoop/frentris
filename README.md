# Frentris

A friendly multiplayer Tetris where everyone plays on the same board.

- **Backend:** Rust (Axum HTTP + WebSockets)
- **Frontend:** Plain JavaScript (no build step)
- **State:** In-memory (no database)

## Run

From the project directory:

```bash
cargo run
```

Then open <http://localhost:3000> in multiple browser tabs/devices.

To use a different port:

```bash
PORT=8080 cargo run
```

## How it works

- Create or join a room to play with others.
- Enter a name (a random one is suggested) and hit **Ready**.
- When everyone connected is ready, the game starts.
- The board is **8 columns wide per player** (height 20). All players' pieces fall on the same board and collide with each other.
- Each player gets their own next-piece preview and controls their own piece.

### Controls

- `←` / `→` move
- `↑` rotate
- `↓` soft drop
- `Space` hard drop

### Rules

- Active pieces are solid to each other (no overlapping), but a piece locks only when it lands on the floor or locked blocks.
- A full row across the whole board clears for everyone (shared score/lines/level).
- If the board tops out, the round ends for everyone and you can go back to the lobby for another round.

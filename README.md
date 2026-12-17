# Chess Mate — Opening Pattern Trainer & P2P Play

A fast, local-first Rust (`Axum` + `SQLite` + `shakmaty` + **Stockfish 19** + **`iroh`** encrypted P2P) chess pattern recognition trainer and computer-to-computer multiplayer app — no accounts, no subscriptions, no central game servers.

## Features

1. **Opening-Scoped Pattern Trainer (1,200 Bundled Puzzles)**
   - **4 balanced core openings (2 White, 2 Black):**
     - **White:** **London System** (300 puzzles) & **Ruy Lopez** (300 puzzles)
     - **Black:** **King's Indian Defense** (300 puzzles) & **Caro-Kann Defense** (300 puzzles)
   - **Blueprint-First Coaching (ChessPage1-inspired):** Compressed opening blueprints with visual plan arrows, golden rules, key pawn breaks, opponent-signal variant cards, and post-solve breakdowns with a highlighted **Rule of thumb**.
   - **6 Campaign Levels (`Lv 1 Foundations` → `Lv 6 Grandmaster Trial`):** 50 puzzles per level in every opening, 1–3★ star ratings, XP, daily goals, and sequential unlocks (or toggle *Unlock All Levels* in Settings).
   - **10 Tactical Skill Breakdowns:** Independent `Lv 1–5` tracks (*Novice → Master*) for **Mate in 1**, **Mate in 2**, **Mate in 3+**, **Forks**, **Pins**, **Discovered Attacks**, **Skewers & Deflection**, **Sacrifices**, **Kingside & Back-Rank**, and **Traps & Endgames**.
   - **Live Stockfish 19 Coaching:** Green arrows for exact moves, blue arrows for winning alternatives, red arrows showing Stockfish's exact punishment when you blunder, progressive hints, toggleable Eval Bar, and MultiPV lines.
   - **Woodpecker Speed Cycles & SM-2 Spaced Repetition:** Drill fixed sets faster across cycles while missed tactics resurface automatically.
   - **My Games & Blunder Mining:** Import from **Lichess**, **Chess.com**, or **PGN** (plus extra Lichess puzzle CSV rows), detect openings you play most often, and mine missed tactics into personal puzzles with Stockfish 19.
   - **Two 2D Piece Sets:** Switch anytime in `⚙ Settings` between **Plastic Army (Toy Soldiers)** (with piece-specific audio & optional 2D side-view battlefield strip) and **Dubrovnik 1950 (Classic Wood)**.

2. **Direct Play with Friends (Iroh P2P)**
   - Built-in encrypted peer-to-peer networking (QUIC + NAT hole-punching + relay fallback) — no port forwarding or VPN setup required.
   - **How to play a friend in 3 steps:**
     1. Open the **Friends** tab and click **Copy** on your `chess-invite:v1:...` invite address.
     2. Send it to a friend running Chess Mate over any chat app.
     3. They paste it under **Connect to a Friend**, save or challenge you, and play live with clocks, encrypted table chat, rematches, and automatic game saving to **My Games** for puzzle mining.

## Quick Start

**Requirements:** [Rust](https://rustup.rs) (1.85+) — or `mise`.

```bash
git clone https://github.com/CelsoDeSa/chess-mate.git
cd chess-mate
./bin/dev
```

`./bin/dev` automatically downloads **Stockfish** (Linux x86_64/arm64, or installs via Homebrew on macOS) if it isn't already installed, compiles the app, seeds all 1,200 puzzles locally into `.data/chess.db`, and starts the web UI at:

**http://127.0.0.1:4200**

To run a second independent peer locally on the same computer (for testing P2P):

```bash
./bin/dev --port 4201 --data-dir .data-peer2 --name "Friend"
```

## Testing

```bash
# Rust unit & integration suite (verifies all 1,200 puzzles, Stockfish, and live 2-node Iroh P2P)
cargo test

# Full build + 2-node Chromium Playwright E2E test
./bin/test
```

## Credits

- **Puzzles:** Curated from the [Lichess Open Puzzle Database](https://database.lichess.org/#puzzles) (CC0 Public Domain).
- **Chess Engine:** [Stockfish](https://stockfishchess.org/) (GPLv3), downloaded locally at runtime via `bin/setup-stockfish`.
- **2D Dubrovnik 1950 Piece Set (`dubrovny`):** Crafted by **sadsnake1** (via [Lichess](https://github.com/lichess-org/lila/tree/master/public/piece/dubrovny)), licensed under [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).

use crate::chess_rules::{
    apply_uci_move, detect_basic_themes, parse_fen, position_to_fen, uci_to_san,
};
use serde::{Deserialize, Serialize};
use shakmaty::{Color, Position};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineLine {
    pub multipv: u8,
    pub depth: u8,
    /// Score in centipawns from the side-to-move's perspective (mate encoded as +/- 10000 - ply)
    pub score_cp: i32,
    /// Score in centipawns normalized to White's perspective (positive = White better)
    pub eval_white_cp: i32,
    /// Forced mate in N moves from side-to-move's perspective (positive = side to move mates)
    pub mate_in: Option<i32>,
    pub pv_uci: Vec<String>,
    pub best_move_uci: String,
    pub best_move_san: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineAnalysis {
    pub fen: String,
    pub depth: u8,
    pub lines: Vec<EngineLine>,
    pub engine_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum CoachMoveFeedback {
    BestMove {
        played_uci: String,
        played_san: String,
        eval_white_cp: Option<i32>,
        message: String,
    },
    StrongAlternative {
        played_uci: String,
        played_san: String,
        expected_uci: String,
        expected_san: String,
        eval_white_cp: i32,
        message: String,
    },
    Blunder {
        played_uci: String,
        played_san: String,
        refutation_uci: Option<String>,
        refutation_san: Option<String>,
        eval_white_cp: Option<i32>,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinedPuzzle {
    pub fen: String,
    pub setup_move_uci: String,
    pub solution_uci: Vec<String>,
    pub rating: i32,
    pub eval_cp: i32,
    pub themes: Vec<String>,
    pub ply: usize,
    pub title: String,
    pub concept_summary: String,
    pub explanation: String,
}

struct StockfishProcess {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    name: String,
}

impl StockfishProcess {
    async fn spawn(bin_path: &Path) -> Result<Self, String> {
        let mut child = Command::new(bin_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Failed to spawn Stockfish at {}: {e}", bin_path.display()))?;

        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Stockfish stdin unavailable".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Stockfish stdout unavailable".to_string())?;
        let mut reader = BufReader::new(stdout);

        stdin
            .write_all(b"uci\n")
            .await
            .map_err(|e| format!("Failed writing uci: {e}"))?;
        stdin.flush().await.ok();

        let mut name = "Stockfish".to_string();
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader
                .read_line(&mut line)
                .await
                .map_err(|e| format!("Failed reading uci: {e}"))?;
            if n == 0 {
                return Err("Stockfish exited during uci handshake".to_string());
            }
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("id name ") {
                name = rest.to_string();
            }
            if trimmed == "uciok" {
                break;
            }
        }

        // Tune reasonable threads/hash so local coaching is snappy and responsive
        let threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(1, 6))
            .unwrap_or(2);
        let init_cmds = format!(
            "setoption name Threads value {}\nsetoption name Hash value 128\nisready\n",
            threads
        );
        stdin
            .write_all(init_cmds.as_bytes())
            .await
            .map_err(|e| format!("Failed writing init options: {e}"))?;
        stdin.flush().await.ok();

        loop {
            line.clear();
            let n = reader
                .read_line(&mut line)
                .await
                .map_err(|e| format!("Failed reading readyok: {e}"))?;
            if n == 0 {
                return Err("Stockfish exited during isready".to_string());
            }
            if line.trim() == "readyok" {
                break;
            }
        }

        Ok(Self {
            _child: child,
            stdin,
            stdout: reader,
            name,
        })
    }

    async fn analyze(
        &mut self,
        fen: &str,
        depth: u8,
        multipv: u8,
    ) -> Result<EngineAnalysis, String> {
        let pos = parse_fen(fen).map_err(|e| e.to_string())?;
        // Vacuously true / terminal position guard: 0 legal moves -> return immediately without stalling engine
        if pos.is_game_over() {
            return Ok(EngineAnalysis {
                fen: fen.to_string(),
                depth: 0,
                lines: Vec::new(),
                engine_name: self.name.clone(),
            });
        }

        let side_is_white = pos.turn() == Color::White;
        let mpv = multipv.clamp(1, 5);
        let d = depth.clamp(6, 22);

        let cmd = format!(
            "setoption name MultiPV value {}\nposition fen {}\ngo depth {}\n",
            mpv, fen, d
        );
        self.stdin
            .write_all(cmd.as_bytes())
            .await
            .map_err(|e| format!("Failed writing go command: {e}"))?;
        self.stdin.flush().await.ok();

        let mut lines_by_pv: std::collections::BTreeMap<u8, EngineLine> =
            std::collections::BTreeMap::new();
        let mut buf = String::new();

        // Bounded deadline guarantees deadlock freedom & liveness even if engine hangs
        let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
        loop {
            buf.clear();
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                let _ = self.stdin.write_all(b"stop\n").await;
                return Err("Stockfish analysis timed out".to_string());
            }
            let n = tokio::time::timeout(remaining, self.stdout.read_line(&mut buf))
                .await
                .map_err(|_| "Stockfish analysis timed out".to_string())?
                .map_err(|e| format!("Failed reading engine output: {e}"))?;
            if n == 0 {
                return Err("Stockfish process terminated unexpectedly".to_string());
            }
            let trimmed = buf.trim();
            if trimmed.starts_with("info ") && trimmed.contains(" pv ") {
                if let Some(parsed) = parse_info_line(trimmed, fen, side_is_white) {
                    lines_by_pv.insert(parsed.multipv, parsed);
                }
            } else if trimmed.starts_with("bestmove ") {
                break;
            }
        }

        let lines: Vec<EngineLine> = lines_by_pv.into_values().collect();
        Ok(EngineAnalysis {
            fen: fen.to_string(),
            depth: d,
            lines,
            engine_name: self.name.clone(),
        })
    }
}

fn parse_info_line(line: &str, fen: &str, side_is_white: bool) -> Option<EngineLine> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let mut multipv: u8 = 1;
    let mut depth: u8 = 0;
    let mut score_cp: Option<i32> = None;
    let mut mate_in: Option<i32> = None;
    let mut pv_idx: Option<usize> = None;

    let mut i = 0;
    while i < tokens.len() {
        match tokens[i] {
            "depth" if i + 1 < tokens.len() => {
                depth = tokens[i + 1].parse().unwrap_or(0);
                i += 2;
            }
            "multipv" if i + 1 < tokens.len() => {
                multipv = tokens[i + 1].parse().unwrap_or(1);
                i += 2;
            }
            "score" if i + 2 < tokens.len() => {
                match tokens[i + 1] {
                    "cp" => {
                        score_cp = tokens[i + 2].parse::<i32>().ok();
                    }
                    "mate" => {
                        if let Ok(m) = tokens[i + 2].parse::<i32>() {
                            mate_in = Some(m);
                            score_cp = Some(if m > 0 {
                                10000 - m.min(100) * 10
                            } else {
                                -10000 - m.max(-100) * 10
                            });
                        }
                    }
                    _ => {}
                }
                i += 3;
            }
            "pv" => {
                pv_idx = Some(i + 1);
                break;
            }
            _ => i += 1,
        }
    }

    let pv_start = pv_idx?;
    let pv_uci: Vec<String> = tokens[pv_start..].iter().map(|s| s.to_string()).collect();
    let best_move_uci = pv_uci.first()?.clone();
    let cp = score_cp?;
    let eval_white_cp = if side_is_white { cp } else { -cp };
    let best_move_san = uci_to_san(fen, &best_move_uci);

    Some(EngineLine {
        multipv,
        depth,
        score_cp: cp,
        eval_white_cp,
        mate_in,
        pv_uci,
        best_move_uci,
        best_move_san,
    })
}

#[derive(Clone)]
pub struct StockfishManager {
    bin_path: Option<PathBuf>,
    proc: Arc<Mutex<Option<StockfishProcess>>>,
    engine_name: Arc<Mutex<Option<String>>>,
}

impl StockfishManager {
    pub async fn new(explicit_path: Option<PathBuf>) -> Self {
        let bin_path = find_stockfish_binary(explicit_path);
        let mgr = Self {
            bin_path: bin_path.clone(),
            proc: Arc::new(Mutex::new(None)),
            engine_name: Arc::new(Mutex::new(None)),
        };

        if let Some(path) = bin_path {
            match StockfishProcess::spawn(&path).await {
                Ok(p) => {
                    info!("Stockfish ready: {} ({})", p.name, path.display());
                    *mgr.engine_name.lock().await = Some(p.name.clone());
                    *mgr.proc.lock().await = Some(p);
                }
                Err(e) => {
                    warn!("Could not start Stockfish: {e}");
                }
            }
        } else {
            warn!("No Stockfish binary found. Run bin/setup-stockfish to enable live engine coaching.");
        }

        mgr
    }

    pub async fn status(&self) -> (bool, Option<String>, Option<String>) {
        let name = self.engine_name.lock().await.clone();
        let path = self.bin_path.as_ref().map(|p| p.display().to_string());
        (name.is_some(), name, path)
    }

    pub async fn analyze(
        &self,
        fen: &str,
        depth: u8,
        multipv: u8,
    ) -> Result<EngineAnalysis, String> {
        let mut guard = self.proc.lock().await;
        if guard.is_none() {
            if let Some(ref path) = self.bin_path {
                let p = StockfishProcess::spawn(path).await?;
                *self.engine_name.lock().await = Some(p.name.clone());
                *guard = Some(p);
            } else {
                return Err("Stockfish is not installed".to_string());
            }
        }

        let proc = guard.as_mut().unwrap();
        match proc.analyze(fen, depth, multipv).await {
            Ok(res) => Ok(res),
            Err(first_err) => {
                // Retry once by respawning
                *guard = None;
                if let Some(ref path) = self.bin_path {
                    let mut p = StockfishProcess::spawn(path).await?;
                    let res = p.analyze(fen, depth, multipv).await?;
                    *guard = Some(p);
                    Ok(res)
                } else {
                    Err(first_err)
                }
            }
        }
    }

    /// Evaluates a user's candidate move in a puzzle:
    /// - Exact match -> BestMove (green arrow)
    /// - Alternative winning move (still >= +180cp or forced mate for mover) -> StrongAlternative (blue arrow)
    /// - Otherwise -> Blunder with Stockfish's exact punishment move (red arrow!)
    pub async fn evaluate_puzzle_move(
        &self,
        fen_before: &str,
        expected_uci: &str,
        played_uci: &str,
    ) -> Result<CoachMoveFeedback, String> {
        let (pos_after, _, played_san) =
            apply_uci_move(fen_before, played_uci).map_err(|e| e.to_string())?;
        let expected_san =
            uci_to_san(fen_before, expected_uci).unwrap_or_else(|| expected_uci.to_string());

        if played_uci.eq_ignore_ascii_case(expected_uci) {
            let eval_white_cp = if pos_after.is_checkmate() {
                Some(if pos_after.turn() == Color::Black {
                    10000
                } else {
                    -10000
                })
            } else {
                self.analyze(&position_to_fen(&pos_after), 10, 1)
                    .await
                    .ok()
                    .and_then(|a| a.lines.first().map(|l| l.eval_white_cp))
            };
            return Ok(CoachMoveFeedback::BestMove {
                played_uci: played_uci.to_string(),
                played_san: played_san.clone(),
                eval_white_cp,
                message: format!("Boom — {}! That's the exact crushing shot here.", played_san),
            });
        }

        // If the user's alternative move itself delivers immediate checkmate, accept it as BestMove!
        if pos_after.is_checkmate() {
            return Ok(CoachMoveFeedback::BestMove {
                played_uci: played_uci.to_string(),
                played_san: played_san.clone(),
                eval_white_cp: Some(if pos_after.turn() == Color::Black {
                    10000
                } else {
                    -10000
                }),
                message: format!("Checkmate with {}! Clean, fast, zero mercy.", played_san),
            });
        }

        let fen_after = position_to_fen(&pos_after);
        // Analyze from opponent's turn after user's move
        if let Ok(after_analysis) = self.analyze(&fen_after, 13, 1).await {
            if let Some(opp_best) = after_analysis.lines.first() {
                // opp_best.score_cp is from OPPONENT's perspective -> negate to get MOVER's score!
                let mover_cp = -opp_best.score_cp;
                let mover_has_mate = opp_best.mate_in.map(|m| m < 0).unwrap_or(false);

                if mover_has_mate || mover_cp >= 200 {
                    return Ok(CoachMoveFeedback::StrongAlternative {
                        played_uci: played_uci.to_string(),
                        played_san: played_san.clone(),
                        expected_uci: expected_uci.to_string(),
                        expected_san: expected_san.clone(),
                        eval_white_cp: opp_best.eval_white_cp,
                        message: format!(
                            "Nice eye! {} also stays completely winning ({:+.1}), though {} is the knockout blow. Can you spot the sharpest finish?",
                            played_san,
                            mover_cp as f64 / 100.0,
                            expected_san
                        ),
                    });
                }

                let ref_san = opp_best
                    .best_move_san
                    .clone()
                    .unwrap_or_else(|| opp_best.best_move_uci.clone());
                let score_str = if let Some(m) = opp_best.mate_in {
                    if m > 0 {
                        format!("Mate in {}", m)
                    } else {
                        format!("M{}", -m)
                    }
                } else {
                    format!("{:+.2}", opp_best.eval_white_cp as f64 / 100.0)
                };

                return Ok(CoachMoveFeedback::Blunder {
                    played_uci: played_uci.to_string(),
                    played_san: played_san.clone(),
                    refutation_uci: Some(opp_best.best_move_uci.clone()),
                    refutation_san: Some(ref_san.clone()),
                    eval_white_cp: Some(opp_best.eval_white_cp),
                    message: format!(
                        "Careful — {} lets them off the hook because they answer with {} ({}). Check your forcing moves first: checks, captures, and threats!",
                        played_san, ref_san, score_str
                    ),
                });
            }
        }

        // Fallback if Stockfish isn't installed
        Ok(CoachMoveFeedback::Blunder {
            played_uci: played_uci.to_string(),
            played_san: played_san.clone(),
            refutation_uci: None,
            refutation_san: None,
            eval_white_cp: None,
            message: format!(
                "{} gives them a breather. Scan checks, captures, and double attacks—or tap Hint!",
                played_san
            ),
        })
    }

    /// Mines opening-relevant tactical/middlegame puzzles from a game's UCI move sequence using Stockfish MultiPV=2.
    pub async fn mine_puzzles_from_moves(
        &self,
        moves_uci: &[String],
        player_color: Option<Color>,
        opening_name: &str,
        max_puzzles: usize,
    ) -> Result<Vec<MinedPuzzle>, String> {
        let mut pos = shakmaty::Chess::default();
        let mut mined = Vec::new();
        let mut prev_uci = String::new();
        let mut prev_fen = position_to_fen(&pos);

        for (ply, uci_str) in moves_uci.iter().enumerate() {
            if mined.len() >= max_puzzles {
                break;
            }
            let current_fen = position_to_fen(&pos);
            let turn = pos.turn();

            // Focus on middlegame & tactical transition plies (move 6 to move 45)
            let in_window = (11..=90).contains(&ply);
            let matches_player = player_color.map(|c| c == turn).unwrap_or(true);

            if in_window && matches_player && !prev_uci.is_empty() && !pos.is_game_over() {
                if let Ok(analysis) = self.analyze(&current_fen, 13, 2).await {
                    if let Some(best) = analysis.lines.first() {
                        let second_cp = analysis.lines.get(1).map(|l| l.score_cp).unwrap_or(-9999);
                        let is_forced_win = best.score_cp >= 220
                            || best.mate_in.map(|m| m > 0 && m <= 5).unwrap_or(false);
                        let is_only_move = (best.score_cp - second_cp) >= 180
                            || (best.mate_in.map(|m| m > 0).unwrap_or(false)
                                && analysis
                                    .lines
                                    .get(1)
                                    .and_then(|l| l.mate_in)
                                    .map(|m| m <= 0)
                                    .unwrap_or(true));

                        // Also ensure the player actually missed it in the real game, OR it's a sharp winning shot!
                        let player_missed = uci_str != &best.best_move_uci;

                        if is_forced_win && is_only_move && player_missed && !best.pv_uci.is_empty()
                        {
                            // Extract odd-length PV (1, 3, or 5 plies) so puzzle finishes on player's winning move
                            let max_len = if let Some(m) = best.mate_in {
                                ((m.abs() as usize) * 2).saturating_sub(1).clamp(1, 9)
                            } else {
                                3
                            };
                            let mut sol: Vec<String> =
                                best.pv_uci.iter().take(max_len).cloned().collect();
                            if sol.len() % 2 == 0 && sol.len() > 1 {
                                sol.pop();
                            }

                            let themes = detect_basic_themes(&pos, &sol, best.mate_in);
                            let best_san = best
                                .best_move_san
                                .clone()
                                .unwrap_or_else(|| best.best_move_uci.clone());
                            let played_san = uci_to_san(&current_fen, uci_str)
                                .unwrap_or_else(|| uci_str.clone());
                            let est_rating = estimate_mined_rating(&themes, sol.len(), best.score_cp);

                            mined.push(MinedPuzzle {
                                fen: prev_fen.clone(),
                                setup_move_uci: prev_uci.clone(),
                                solution_uci: sol,
                                rating: est_rating,
                                eval_cp: best.score_cp,
                                themes: themes.clone(),
                                ply,
                                title: format!(
                                    "{} — Missed Shot on Move {}",
                                    opening_name,
                                    ply / 2 + 1
                                ),
                                concept_summary: format!(
                                    "From your {} game (move {}): you played {}, missing the forcing {}.",
                                    opening_name,
                                    ply / 2 + 1,
                                    played_san,
                                    best_san
                                ),
                                explanation: format!(
                                    "In your actual game you played {}, letting the big chance slip. Instead, {} is the knockout move ({:+.1} pawns)! Rule of thumb: whenever this {} pattern pops up in your {} games, check forcing shots first.",
                                    played_san,
                                    best_san,
                                    best.score_cp as f64 / 100.0,
                                    themes.first().cloned().unwrap_or_else(|| "tactical".into()),
                                    opening_name
                                ),
                            });
                        }
                    }
                }
            }

            prev_fen = current_fen;
            prev_uci = uci_str.clone();
            if let Ok((next_pos, _, _)) = apply_uci_move(&prev_fen, uci_str) {
                pos = next_pos;
            } else {
                break;
            }
        }

        Ok(mined)
    }
}

fn estimate_mined_rating(themes: &[String], sol_plies: usize, eval_cp: i32) -> i32 {
    if themes.iter().any(|t| t == "mateIn1") {
        return 1000;
    }
    if themes.iter().any(|t| t == "mateIn2") {
        return 1280;
    }
    if themes.iter().any(|t| t == "mateIn3") {
        return 1550;
    }
    if themes.iter().any(|t| t == "mateIn4" || t == "mateIn5") {
        return 1850;
    }
    let base = 1250 + (sol_plies as i32 * 110);
    let sac_bonus = if themes.iter().any(|t| t == "sacrifice") {
        180
    } else {
        0
    };
    let subtlety = if eval_cp < 350 { 150 } else { 0 };
    (base + sac_bonus + subtlety).clamp(1000, 2250)
}

fn find_stockfish_binary(explicit: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(env_p) = std::env::var("CHESS_STOCKFISH_PATH") {
        let p = PathBuf::from(env_p);
        if p.exists() {
            return Some(p);
        }
    }
    for candidate in [
        PathBuf::from("./engines/stockfish"),
        PathBuf::from("/usr/bin/stockfish"),
        PathBuf::from("/usr/local/bin/stockfish"),
        PathBuf::from("/opt/homebrew/bin/stockfish"),
    ] {
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

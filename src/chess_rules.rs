use serde::{Deserialize, Serialize};
use shakmaty::fen::Fen;
use shakmaty::san::{San, SanPlus};
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Move, Outcome, Position, Role, Square};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ChessError {
    #[error("Invalid FEN: {0}")]
    InvalidFen(String),
    #[error("Invalid UCI move '{0}': {1}")]
    InvalidUci(String, String),
    #[error("Illegal move '{0}' in current position")]
    IllegalMove(String),
    #[error("Invalid PGN: {0}")]
    InvalidPgn(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegalMoveInfo {
    pub uci: String,
    pub from: String,
    pub to: String,
    pub san: String,
    pub is_capture: bool,
    pub is_promotion: bool,
    pub promotion: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionState {
    pub fen: String,
    pub turn: String,
    pub in_check: bool,
    pub is_checkmate: bool,
    pub is_stalemate: bool,
    pub is_insufficient_material: bool,
    pub is_game_over: bool,
    pub outcome: Option<String>,
    pub check_square: Option<String>,
    pub legal_moves: Vec<LegalMoveInfo>,
    pub legal_destinations: BTreeMap<String, Vec<LegalMoveInfo>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedGame {
    pub headers: BTreeMap<String, String>,
    pub moves_uci: Vec<String>,
    pub moves_san: Vec<String>,
    pub result: String,
    pub raw_pgn: String,
}

pub fn parse_fen(fen_str: &str) -> Result<Chess, ChessError> {
    let fen: Fen = fen_str
        .parse()
        .map_err(|e| ChessError::InvalidFen(format!("{e}")))?;
    fen.into_position(CastlingMode::Standard)
        .map_err(|e| ChessError::InvalidFen(format!("{e}")))
}

pub fn position_to_fen(pos: &Chess) -> String {
    Fen::from_position(pos.clone(), EnPassantMode::Legal).to_string()
}

pub fn inspect_position(fen_str: &str) -> Result<PositionState, ChessError> {
    let pos = parse_fen(fen_str)?;
    Ok(state_from_pos(&pos))
}

pub fn state_from_pos(pos: &Chess) -> PositionState {
    let turn = match pos.turn() {
        Color::White => "white",
        Color::Black => "black",
    }
    .to_string();
    let in_check = pos.is_check();
    let is_checkmate = pos.is_checkmate();
    let is_stalemate = pos.is_stalemate();
    let is_insufficient_material = pos.is_insufficient_material();
    let is_game_over = pos.is_game_over();
    let outcome = pos.outcome().map(|o| match o {
        Outcome::Decisive {
            winner: Color::White,
        } => "1-0".to_string(),
        Outcome::Decisive {
            winner: Color::Black,
        } => "0-1".to_string(),
        Outcome::Draw => "1/2-1/2".to_string(),
    });
    let check_square = if in_check {
        pos.board().king_of(pos.turn()).map(|sq| sq.to_string())
    } else {
        None
    };

    let mut legal_moves = Vec::new();
    let mut legal_destinations: BTreeMap<String, Vec<LegalMoveInfo>> = BTreeMap::new();

    for mv in pos.legal_moves() {
        let uci = UciMove::from_standard(&mv).to_string();
        let san = SanPlus::from_move(pos.clone(), &mv).to_string();
        let from = mv
            .from()
            .map(|s| s.to_string())
            .unwrap_or_else(|| uci[0..2].to_string());
        let to = mv.to().to_string();
        let promotion = mv.promotion().map(role_to_char);
        let info = LegalMoveInfo {
            uci,
            from: from.clone(),
            to,
            san,
            is_capture: mv.is_capture(),
            is_promotion: mv.is_promotion(),
            promotion,
        };
        legal_destinations
            .entry(from)
            .or_default()
            .push(info.clone());
        legal_moves.push(info);
    }

    PositionState {
        fen: position_to_fen(pos),
        turn,
        in_check,
        is_checkmate,
        is_stalemate,
        is_insufficient_material,
        is_game_over,
        outcome,
        check_square,
        legal_moves,
        legal_destinations,
    }
}

fn role_to_char(role: Role) -> String {
    match role {
        Role::Queen => "q",
        Role::Rook => "r",
        Role::Bishop => "b",
        Role::Knight => "n",
        Role::King => "k",
        Role::Pawn => "p",
    }
    .to_string()
}

pub fn apply_uci_move(fen_str: &str, uci_str: &str) -> Result<(Chess, Move, String), ChessError> {
    let mut pos = parse_fen(fen_str)?;
    let uci: UciMove = uci_str
        .trim()
        .parse()
        .map_err(|e| ChessError::InvalidUci(uci_str.to_string(), format!("{e}")))?;
    let mv = uci
        .to_move(&pos)
        .map_err(|_| ChessError::IllegalMove(uci_str.to_string()))?;
    let san = SanPlus::from_move(pos.clone(), &mv).to_string();
    pos.play_unchecked(&mv);
    Ok((pos, mv, san))
}

pub fn uci_to_san(fen_str: &str, uci_str: &str) -> Option<String> {
    apply_uci_move(fen_str, uci_str).ok().map(|(_, _, san)| san)
}

pub fn build_pgn(
    white: &str,
    black: &str,
    result: &str,
    event: &str,
    moves_san: &[String],
) -> String {
    let date = chrono::Utc::now().format("%Y.%m.%d").to_string();
    let mut out = format!(
        "[Event \"{}\"]\n[Site \"Chess Mate P2P\"]\n[Date \"{}\"]\n[White \"{}\"]\n[Black \"{}\"]\n[Result \"{}\"]\n\n",
        event, date, white, black, result
    );
    for (idx, san) in moves_san.iter().enumerate() {
        if idx % 2 == 0 {
            out.push_str(&format!("{}. {} ", idx / 2 + 1, san));
        } else {
            out.push_str(&format!("{} ", san));
        }
    }
    out.push_str(result);
    out
}

pub fn parse_pgn_games(input: &str) -> Vec<ParsedGame> {
    let normalized = input.replace("\r\n", "\n");
    let mut games = Vec::new();
    let mut current_headers: BTreeMap<String, String> = BTreeMap::new();
    let mut current_movetext = String::new();
    let mut current_raw = String::new();
    let mut seen_moves = false;

    let flush = |headers: &mut BTreeMap<String, String>,
                 movetext: &mut String,
                 raw: &mut String,
                 games: &mut Vec<ParsedGame>| {
        if movetext.trim().is_empty() && headers.is_empty() {
            return;
        }
        if let Some(game) = parse_single_game(headers.clone(), movetext, raw) {
            games.push(game);
        }
        headers.clear();
        movetext.clear();
        raw.clear();
    };

    for line in normalized.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if seen_moves {
                flush(
                    &mut current_headers,
                    &mut current_movetext,
                    &mut current_raw,
                    &mut games,
                );
                seen_moves = false;
            }
            if let Some((k, v)) = parse_header_line(trimmed) {
                current_headers.insert(k, v);
            }
            current_raw.push_str(line);
            current_raw.push('\n');
        } else if !trimmed.is_empty() {
            seen_moves = true;
            current_movetext.push_str(trimmed);
            current_movetext.push(' ');
            current_raw.push_str(line);
            current_raw.push('\n');
        } else if !current_raw.is_empty() {
            current_raw.push('\n');
        }
    }
    flush(
        &mut current_headers,
        &mut current_movetext,
        &mut current_raw,
        &mut games,
    );
    games
}

fn parse_header_line(line: &str) -> Option<(String, String)> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?.trim();
    let space = inner.find(' ')?;
    let key = inner[..space].trim().to_string();
    let val = inner[space + 1..]
        .trim()
        .trim_matches('"')
        .replace("\\\"", "\"");
    Some((key, val))
}

fn strip_pgn_annotations(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut paren_depth: usize = 0;
    let mut in_brace = false;

    while let Some(c) = chars.next() {
        if in_brace {
            if c == '}' {
                in_brace = false;
                out.push(' ');
            }
            continue;
        }
        if c == '{' {
            in_brace = true;
            continue;
        }
        if c == '(' {
            paren_depth += 1;
            continue;
        }
        if c == ')' {
            paren_depth = paren_depth.saturating_sub(1);
            out.push(' ');
            continue;
        }
        if paren_depth > 0 {
            continue;
        }
        if c == ';' {
            while let Some(&nc) = chars.peek() {
                chars.next();
                if nc == '\n' {
                    break;
                }
            }
            out.push(' ');
            continue;
        }
        out.push(c);
    }
    out
}

fn parse_single_game(
    headers: BTreeMap<String, String>,
    movetext: &str,
    raw: &str,
) -> Option<ParsedGame> {
    let mut pos = if let Some(fen_str) = headers.get("FEN") {
        parse_fen(fen_str).ok()?
    } else {
        Chess::default()
    };

    let cleaned = strip_pgn_annotations(movetext);
    let mut moves_uci = Vec::new();
    let mut moves_san = Vec::new();
    let mut result = headers
        .get("Result")
        .cloned()
        .unwrap_or_else(|| "*".to_string());

    for raw_tok in cleaned.split_whitespace() {
        let tok = raw_tok.trim();
        if tok.is_empty() || tok.starts_with('$') {
            continue;
        }
        if matches!(tok, "1-0" | "0-1" | "1/2-1/2" | "*") {
            result = tok.to_string();
            break;
        }
        // Strip move number prefix like "1." or "12..." or "1.d4"
        let san_candidate = if let Some(dot_idx) = tok.rfind('.') {
            let prefix = &tok[..dot_idx].trim_end_matches('.');
            if prefix.chars().all(|c| c.is_ascii_digit()) {
                &tok[dot_idx + 1..]
            } else {
                tok
            }
        } else {
            tok
        };
        let san_candidate = san_candidate.trim_end_matches(|c| matches!(c, '!' | '?' | '+' | '#'));
        if san_candidate.is_empty() {
            continue;
        }
        if let Ok(san) = san_candidate.parse::<San>() {
            if let Ok(mv) = san.to_move(&pos) {
                let uci = UciMove::from_standard(&mv).to_string();
                let clean_san = SanPlus::from_move(pos.clone(), &mv).to_string();
                pos.play_unchecked(&mv);
                moves_uci.push(uci);
                moves_san.push(clean_san);
            } else {
                break;
            }
        }
    }

    if moves_uci.is_empty() {
        return None;
    }

    Some(ParsedGame {
        headers,
        moves_uci,
        moves_san,
        result,
        raw_pgn: raw.trim().to_string(),
    })
}

pub fn piece_value(role: Role) -> i32 {
    match role {
        Role::Pawn => 100,
        Role::Knight => 300,
        Role::Bishop => 320,
        Role::Rook => 500,
        Role::Queen => 900,
        Role::King => 0,
    }
}

pub fn detect_basic_themes(
    pos_before: &Chess,
    solution_uci: &[String],
    mate_in: Option<i32>,
) -> Vec<String> {
    let mut themes = Vec::new();
    if let Some(m) = mate_in {
        let abs_m = m.abs();
        if (1..=5).contains(&abs_m) {
            themes.push(format!("mateIn{}", abs_m));
        }
        themes.push("mate".to_string());
    }

    let mut pos = pos_before.clone();
    let total_pieces = pos.board().occupied().count();
    if total_pieces <= 12 {
        themes.push("endgame".to_string());
    } else {
        themes.push("middlegame".to_string());
    }

    if let Some(first_uci) = solution_uci.first() {
        if let Ok(uci) = first_uci.parse::<UciMove>() {
            if let Ok(mv) = uci.to_move(&pos) {
                let moving_val = piece_value(mv.role());
                let captured_val = mv.capture().map(piece_value).unwrap_or(0);
                let mover_color = pos.turn();
                pos.play_unchecked(&mv);

                // Check mate on final move
                if pos.is_checkmate() && !themes.iter().any(|t| t == "mateIn1") {
                    themes.push("mateIn1".to_string());
                }

                // Back-rank mate check
                if let Some(king_sq) = pos.board().king_of(pos.turn()) {
                    let rank = king_sq.rank();
                    if (rank == shakmaty::Rank::First || rank == shakmaty::Rank::Eighth)
                        && pos.is_check()
                        && matches!(mv.role(), Role::Rook | Role::Queen)
                    {
                        themes.push("backRankMate".to_string());
                    }
                }

                // Sacrifice detection: moved a higher-value piece onto a defended square for lower/no capture
                let dest = mv.to();
                let attacked_by_opp = pos
                    .board()
                    .attacks_to(dest, pos.turn(), pos.board().occupied())
                    .any();
                if attacked_by_opp && moving_val > captured_val + 150 {
                    themes.push("sacrifice".to_string());
                    if mv.role() == Role::Bishop
                        && (dest == Square::H7 || dest == Square::H2)
                        && captured_val == 100
                    {
                        themes.push("greekGift".to_string());
                    }
                }

                // Fork detection: moved piece attacks >= 2 valuable enemy pieces (or king + high-value piece)
                let attacks = pos.board().attacks_from(dest);
                let enemy_targets = (attacks & pos.board().by_color(!mover_color))
                    .into_iter()
                    .filter(|sq| {
                        pos.board()
                            .role_at(*sq)
                            .map(|r| matches!(r, Role::King | Role::Queen | Role::Rook | Role::Bishop | Role::Knight))
                            .unwrap_or(false)
                    })
                    .count();
                if enemy_targets >= 2 {
                    themes.push("fork".to_string());
                }

                // Kingside attack heuristic
                if let Some(enemy_king) = pos.board().king_of(!mover_color) {
                    if enemy_king.file() >= shakmaty::File::F && dest.file() >= shakmaty::File::E {
                        themes.push("kingsideAttack".to_string());
                    }
                }
            }
        }
    }

    if themes.is_empty() {
        themes.push("tactics".to_string());
    }
    themes.sort();
    themes.dedup();
    themes
}

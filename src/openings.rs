use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressedVariant {
    pub name: String,
    pub opponent_signal: String,
    pub compressed_plan: String,
    pub trap_or_tactic: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpeningGuide {
    pub slug: String,
    pub name: String,
    pub side: String, // "white" | "black"
    pub eco_range: String,
    pub tagline: String,
    pub core_thesis: String,
    pub golden_rules: Vec<String>,
    pub pawn_breaks: Vec<String>,
    pub ideal_setup: String,
    pub demo_fen: String,
    pub demo_arrows: Vec<(String, String, String)>, // (from, to, color)
    pub compressed_variants: Vec<CompressedVariant>,
    pub recurring_motifs: Vec<String>,
}

pub fn core_opening_guides() -> Vec<OpeningGuide> {
    vec![
        OpeningGuide {
            slug: "london_system".to_string(),
            name: "London System".to_string(),
            side: "white".to_string(),
            eco_range: "D00 / D02 / A46 / A48".to_string(),
            tagline: "One opening against anything — build the pyramid, then launch the kingside".to_string(),
            core_thesis: "Forget memorizing 25 moves of theory. Build the exact same rock-solid pyramid (c3-d4-e3 + Bf4 + Nf3 + Bd3 + Nbd2) against almost anything Black plays. Claim the e5 outpost, tuck Bf4 to g3 so ...Bxg3 hxg3 hands you a free open h-file, and the second Black gets lazy, strike h7 or the center.".to_string(),
            golden_rules: vec![
                "Bishop OUTSIDE the chain first: play Bf4 BEFORE e3 so you never trap your own dark-squared bishop.".to_string(),
                "When Black challenges with ...Bd6, always drop back to Bg3 (never take on d6): after ...Bxg3 hxg3, your h1 rook wakes up for free.".to_string(),
                "Plant a knight on e5 and back it up with f2-f4 and Nd2-f3—from e5 your pieces aim straight at Black's castled king.".to_string(),
                "If Black rushes ...Qb6 to grab b2, stay calm: defend with Qb3/Qc2 or trade a pawn for a huge lead in development and forks on c7.".to_string(),
                "Don't play on autopilot after move 6! Once Black castles kingside, line up Bd3 + Ne5 + Qh5/Qf3 and scan for Bxh7+ Greek Gift sacrifices.".to_string(),
            ],
            pawn_breaks: vec![
                "e3-e4: central punch whenever Black plays too passively or drifts to the queenside".to_string(),
                "h2-h4-h5: flank battering ram—deadly once hxg3 cracks open your h-file".to_string(),
                "c3-c4: undermines Black's d5 chain when their pieces are busy on the kingside".to_string(),
            ],
            ideal_setup: "Pyramid pawns on c3-d4-e3, bishops on g3 & d3, knights on e5 & d2/f3, rook ready on h1, queen aiming at h5/f3.".to_string(),
            demo_fen: "r1bq1rk1/ppp1bppp/2n1pn2/3p4/3P1B2/2PBPN2/PP1N1PPP/R2QK2R w KQ - 4 8".to_string(),
            demo_arrows: vec![
                ("f3".into(), "e5".into(), "green".into()),
                ("f4".into(), "g3".into(), "blue".into()),
                ("d3".into(), "h7".into(), "gold".into()),
            ],
            compressed_variants: vec![
                CompressedVariant {
                    name: "Classical (...d5, ...e6, ...Nf6)".to_string(),
                    opponent_signal: "Black mirrors the center with ...d5 and ...e6".to_string(),
                    compressed_plan: "Build c3-d4-e3, hop into Ne5, support with f4, and swing Qf3-h3 or Bd3+Qh5 directly at h7.".to_string(),
                    trap_or_tactic: "Classic Greek Gift Bxh7+! followed by Ng5+ and Qh5 the instant Black's f6 knight wanders off.".to_string(),
                },
                CompressedVariant {
                    name: "King's Indian / Fianchetto (...Nf6, ...g6, ...Bg7)".to_string(),
                    opponent_signal: "Black skips ...d5 and fianchettoes on g7".to_string(),
                    compressed_plan: "Switch into the 150/Jobava Attack: Nc3, Qd2, Bh6 to delete Black's favorite g7 bishop, then push h4-h5!".to_string(),
                    trap_or_tactic: "Once Bh6 trades off the g7 bishop, Black's dark squares crumble and h4-h5 opens the h-file for mate.".to_string(),
                },
                CompressedVariant {
                    name: "Early ...c5 & ...Qb6 Counterattack".to_string(),
                    opponent_signal: "Black hits d4 immediately with ...c5 and eyes b2 with ...Qb6".to_string(),
                    compressed_plan: "Keep your pyramid intact with c3 (never panic-capture dxc5 unless you win tempo). Develop smoothly and punish the early queen.".to_string(),
                    trap_or_tactic: "Watch for Nb5 or Bb5+ forks hitting c7 and the king when Black gets greedy with ...Qb6.".to_string(),
                },
                CompressedVariant {
                    name: "Bishop Trade (...Bd6)".to_string(),
                    opponent_signal: "Black tries to neutralize your signature London bishop".to_string(),
                    compressed_plan: "Play Bg3 and smile! If ...Bxg3 hxg3, your rook on h1 joins the attack without even moving.".to_string(),
                    trap_or_tactic: "Rxh7! sacrifices and Qh5 lifts straight down the brand-new open h-file.".to_string(),
                },
            ],
            recurring_motifs: vec![
                "greekGift".into(),
                "kingsideAttack".into(),
                "fork".into(),
                "discoveredAttack".into(),
                "sacrifice".into(),
                "mateIn2".into(),
                "mateIn3".into(),
            ],
        },
        OpeningGuide {
            slug: "ruy_lopez".to_string(),
            name: "Ruy Lopez (Spanish)".to_string(),
            side: "white".to_string(),
            eco_range: "C60 – C99".to_string(),
            tagline: "Magnus's favorite squeeze — build the center, reroute the knight, overwhelm the king".to_string(),
            core_thesis: "You don't play 3.Bb5 to trade off the knight—you play it to squeeze Black's e5 defender and take over the whole board. Tuck your Spanish bishop onto the killer a2-g8 diagonal (Bb5-a4-b3-c2), build a giant c3+d4 center backed by Re1, and run the Spanish Knight Tour (Nb1-d2-f1-g3->f5).".to_string(),
            golden_rules: vec![
                "Protect your Spanish Bishop! Play c3 early so after ...a6 Ba4 ...b5 Bb3, it always has the safe c2 retreat (never fall for Noah's Ark).".to_string(),
                "Castle early and slide Re1 to overprotect e4—now d2-d4 lands with full power.".to_string(),
                "Memorize ONE knight route: Nb1 -> d2 -> f1 -> g3 -> f5. That single maneuver powers almost every Ruy Lopez attack.".to_string(),
                "Throw in h3 before d4 so ...Bg4 can never pin your f3 knight—keep every attacker free.".to_string(),
                "Watch the e-file and f7 square like a hawk: the moment Black lags on castling, open the center and strike.".to_string(),
            ],
            pawn_breaks: vec![
                "d2-d4: the headline Spanish central strike once c3 and Re1 are in place".to_string(),
                "a2-a4: chips away at Black's ...a6/...b5 queenside pawns to claim the open a-file".to_string(),
                "f2-f4 or d4-d5: flips a slow positional clamp into a full kingside onslaught".to_string(),
            ],
            ideal_setup: "Pawns c3-d4-e4-h3, Spanish bishop on b3/c2 aiming at f7, rook on e1, knight touring Nd2-f1-g3->f5.".to_string(),
            demo_fen: "r1bq1rk1/2p1bppp/p1np1n2/1p2p3/4P3/1BP2N1P/PP1P1PP1/RNBQR1K1 w - - 0 9".to_string(),
            demo_arrows: vec![
                ("d2".into(), "d4".into(), "green".into()),
                ("b1".into(), "d2".into(), "blue".into()),
                ("b3".into(), "f7".into(), "gold".into()),
            ],
            compressed_variants: vec![
                CompressedVariant {
                    name: "Closed Morphy (3...a6 4.Ba4 Nf6 5.O-O Be7)".to_string(),
                    opponent_signal: "Black pushes your bishop back with ...a6 and ...b5, then develops solidly".to_string(),
                    compressed_plan: "Re1, c3, Bb3/c2, h3, d4, then Nbd2-f1-g3. Slowly suffocate Black's space until a tactic snaps.".to_string(),
                    trap_or_tactic: "Nf5! outposts, Bxh6/Nxh6+ sacrifices, and deadly pins straight down the e-file.".to_string(),
                },
                CompressedVariant {
                    name: "Berlin Defense (3...Nf6)".to_string(),
                    opponent_signal: "Black counterattacks e4 right away instead of playing ...a6".to_string(),
                    compressed_plan: "Skip the dry Berlin endgame—play 4.d3 (Anti-Berlin) or 4.O-O Nxe4 5.Re1! Both keep your exact Spanish plan alive.".to_string(),
                    trap_or_tactic: "Discovered checks and pins down the e-file against Black's uncastled king on e8!".to_string(),
                },
                CompressedVariant {
                    name: "Classical (3...Bc5) & Steinitz (3...d6)".to_string(),
                    opponent_signal: "Black jumps out with ...Bc5 or turtles passively with ...d6".to_string(),
                    compressed_plan: "Build c3 + d4 fast—you hit the c5 bishop with tempo or crush the cramped d6 shell.".to_string(),
                    trap_or_tactic: "Bxf7+ deflection shots and central d4-d5 forks against uncoordinated pieces.".to_string(),
                },
                CompressedVariant {
                    name: "Open Ruy Lopez (...Nxe4 after O-O)".to_string(),
                    opponent_signal: "Black gets greedy and snatches the e4 pawn on move 5".to_string(),
                    compressed_plan: "Strike immediately with 6.d4! Rip the center open while Black's king is still stranded in the middle.".to_string(),
                    trap_or_tactic: "Re1 pins down the e-file and turns every loose Black piece into an instant tactical target.".to_string(),
                },
            ],
            recurring_motifs: vec![
                "pin".into(),
                "fork".into(),
                "discoveredAttack".into(),
                "kingsideAttack".into(),
                "sacrifice".into(),
                "backRankMate".into(),
                "mateIn2".into(),
                "mateIn3".into(),
            ],
        },
        OpeningGuide {
            slug: "kings_indian_defense".to_string(),
            name: "King's Indian Defense".to_string(),
            side: "black".to_string(),
            eco_range: "E60 – E99 (plus Pirc B07)".to_string(),
            tagline: "Let White build a giant center — then blow it apart with a kingside storm".to_string(),
            core_thesis: "Play the same hypermodern 5-move shell (...Nf6, ...g6, ...Bg7, ...d6, ...O-O) against d4, c4, or Nf3 without burning a second on the clock. Then ask ONE question: Did White lock the center with d4-d5? If YES -> move the f6 knight and throw ...f5-f4 and ...g5-g4 at White's king. If NO -> strike ...e5/...c5 and unleash your g7 dragon bishop.".to_string(),
            golden_rules: vec![
                "Your first 5 moves are pure muscle memory: ...Nf6, ...g6, ...Bg7, ...d6, ...O-O. Safe king, coiled sniper bishop.".to_string(),
                "The instant White locks the center with d5, step your f6 knight aside (...Ne8, ...Nh5, or ...Nd7) so ...f7-f5 can fly!".to_string(),
                "Attack where your pawn chain points: d6-e5 points straight at White's castled king—push ...f5-f4 and ...g5-g4 relentlessly.".to_string(),
                "Guard your g7 dark-squared bishop like gold—it protects your king AND fires down the entire h8-a1 diagonal.".to_string(),
                "When White ignores your pawn storm, look for the signature ...Bxh3! sacrifice to blow open the g-file for checkmate.".to_string(),
            ],
            pawn_breaks: vec![
                "...e7-e5: your main stake in the center, setting up ...f7-f5 once White closes with d5".to_string(),
                "...f7-f5-f4: the signature kingside battering ram in closed centers".to_string(),
                "...c7-c6 / ...c7-c5: sharp counterpunch when White keeps the center open or plays g3/Bg2".to_string(),
            ],
            ideal_setup: "King tucked on g8, monster bishop on g7, pawns on d6-e5, ...f5-f4 crashing forward, knights leaping into f4 or c5.".to_string(),
            demo_fen: "r1bq1rk1/ppp1n1bp/3p2p1/3Pp3/2P1Pp2/2N2N2/PP2BPPP/R1BQ1RK1 b - - 1 10".to_string(),
            demo_arrows: vec![
                ("g6".into(), "g5".into(), "green".into()),
                ("f8".into(), "f6".into(), "blue".into()),
                ("c8".into(), "h3".into(), "red".into()),
            ],
            compressed_variants: vec![
                CompressedVariant {
                    name: "Mar del Plata / Classical (White locks d4-d5)".to_string(),
                    opponent_signal: "White shuts the center with d4-d5 and races on the queenside".to_string(),
                    compressed_plan: "Move the f6 knight, launch ...f5, ...f4, ...g5, ...Nf6-g4, and ...g4! Let White nibble on the queenside while you checkmate their king.".to_string(),
                    trap_or_tactic: "...Bxh3! sacrifices on h3 or ...g4-g3 tearing White's king shelter wide open.".to_string(),
                },
                CompressedVariant {
                    name: "Sämisch (White plays f3)".to_string(),
                    opponent_signal: "White locks down g4 with f3 and eyes Be3/Qd2/g4".to_string(),
                    compressed_plan: "Punish the slow f3 move immediately with ...c5 or ...e5 + ...a6/...b5! Open lines before White can even castle.".to_string(),
                    trap_or_tactic: "Long-diagonal shots with Bg7 and ...Qh4+ checks exploiting the weakened e1-h4 diagonal!".to_string(),
                },
                CompressedVariant {
                    name: "Fianchetto (White plays g3 + Bg2)".to_string(),
                    opponent_signal: "White refuses to close the center and copies your fianchetto".to_string(),
                    compressed_plan: "Pivot to fast central play: ...Nbd7, ...e5, ...exd4, ...Re8, and ...c6/...Nc5 hitting e4.".to_string(),
                    trap_or_tactic: "...Nxe4! discovered attacks down the g7-a1 diagonal sniping loose pieces on c3, b2, and a1.".to_string(),
                },
                CompressedVariant {
                    name: "Four Pawns Attack (c4-d4-e4-f4)".to_string(),
                    opponent_signal: "White greedily pushes four pawns across the fourth rank".to_string(),
                    compressed_plan: "Don't back down—punch the center right away with ...c5! and ...e6. Overextended pawns collapse under piece pressure.".to_string(),
                    trap_or_tactic: "...Qa5+ and ...Nxe4 skewers punishing White's exposed dark-square diagonals.".to_string(),
                },
            ],
            recurring_motifs: vec![
                "kingsideAttack".into(),
                "sacrifice".into(),
                "discoveredAttack".into(),
                "fork".into(),
                "skewer".into(),
                "mateIn2".into(),
                "mateIn3".into(),
                "mateIn4".into(),
            ],
        },
        OpeningGuide {
            slug: "caro_kann_defense".to_string(),
            name: "Caro-Kann Defense".to_string(),
            side: "black".to_string(),
            eco_range: "B10 – B19".to_string(),
            tagline: "The brick wall with a knockout punch — solid setup, zero bad bishop, brutal counterattacks".to_string(),
            core_thesis: "Think of the Caro-Kann as the London System for Black against 1.e4. Instead of trapping your light-squared bishop inside with 1...e6 (like the French), you play 1...c6 and 2...d5 so your c8 bishop steps OUTSIDE the pawn chain to f5 or g4 first—then lock in with ...e6, punch White's center with ...c5, and punish every overextension.".to_string(),
            golden_rules: vec![
                "Solve the bad bishop on move 3 or 4: get your light-squared bishop OUTSIDE the pawn chain (...Bf5 or ...Bg4) BEFORE playing ...e6.".to_string(),
                "Against 3.e5 (Advance), don't play passively—after 3...Bf5 4...e6, smash the base of White's chain with ...c5! and pile onto d4 with ...Nc6 and ...Qb6.".to_string(),
                "Against 3.Nc3/Nd2, always take 3...dxe4 4.Nxe4 and develop 4...Bf5! (or 4...Nd7 -> ...Ngf6) for effortless, rock-solid piece play.".to_string(),
                "Watch the classic move-5 trap: after 1.e4 c6 2.d4 d5 3.Nc3 dxe4 4.Nxe4 Bf5 5.Bd3??, immediately win a free pawn with 5...Qxd4!".to_string(),
                "Solid never means sleepy: your clean pawn structure wins endgames by default, so force trades when ahead and counterpunch the instant White overreaches.".to_string(),
            ],
            pawn_breaks: vec![
                "...c6-c5: the #1 weapon against the Advance (3.e5) to shatter White's d4 support".to_string(),
                "...f7-f6: undermines White's e5 wedge when they guard d4 too heavily".to_string(),
                "...b7-b5-b4: the classic Exchange/Carlsbad minority attack creating a permanent weakness on c3".to_string(),
            ],
            ideal_setup: "Brick-wall pawns on e6-d5, light-squared bishop active outside on f5/g6, ...c5 hitting d4, queen pressuring b6, knights on c6/d7 & e7/f6.".to_string(),
            demo_fen: "r2qkbnr/pp3ppp/2n1p3/2ppPb2/3P4/2P2N2/PP2BPPP/RNBQ1RK1 b kq - 0 7".to_string(),
            demo_arrows: vec![
                ("c5".into(), "d4".into(), "green".into()),
                ("d8".into(), "b6".into(), "gold".into()),
                ("g8".into(), "e7".into(), "blue".into()),
            ],
            compressed_variants: vec![
                CompressedVariant {
                    name: "Advance Variation (3.e5)".to_string(),
                    opponent_signal: "White grabs space immediately with 3.e5".to_string(),
                    compressed_plan: "Step 1: 3...Bf5 (get the bishop out!). Step 2: ...e6. Step 3: smash d4 with ...c5, ...Nc6, ...Qb6, and ...Nge7-f5.".to_string(),
                    trap_or_tactic: "Early ...Qb6 and ...cxd4 tactics overload White's d4 and b2 pawns at the exact same time!".to_string(),
                },
                CompressedVariant {
                    name: "Classical Main Line (3.Nc3 / 3.Nd2 dxe4 4.Nxe4 Bf5)".to_string(),
                    opponent_signal: "White defends e4 with a knight and invites the central trade".to_string(),
                    compressed_plan: "Play 3...dxe4 4.Nxe4 Bf5 5.Ng3 Bg6, then ...Nd7, ...e6, ...Ngf6, and ...Bd6/...Qc7 for rock-solid control.".to_string(),
                    trap_or_tactic: "Punish careless moves like 5.Bd3?? with 5...Qxd4!, and watch for ...h5-h4 trapping White's knight/bishop.".to_string(),
                },
                CompressedVariant {
                    name: "Exchange & Panov (3.exd5 cxd5)".to_string(),
                    opponent_signal: "White trades on d5 to open the c-file (sometimes followed by 4.c4)".to_string(),
                    compressed_plan: "Develop cleanly with ...Nc6, ...Nf6, ...Bg4 or ...Bf5, ...e6, and own the open c-file (or blockade White's isolated d4 pawn in the Panov).".to_string(),
                    trap_or_tactic: "Pins with ...Bg4 against f3 and forks/back-rank shots down the open c-file and e-file.".to_string(),
                },
                CompressedVariant {
                    name: "Two Knights (2.Nf3 d5 3.Nc3) & Fantasy (3.f3)".to_string(),
                    opponent_signal: "White tries to sidestep theory with quick knights or the aggressive 3.f3".to_string(),
                    compressed_plan: "Against Two Knights, pin with 3...Bg4! Against Fantasy (3.f3), take 3...dxe4 4.fxe4 and strike right back with 4...e5! exploiting the weak e1-h4 diagonal.".to_string(),
                    trap_or_tactic: "After 3.f3 dxe4 4.fxe4 e5! 5.Nf3 Bg4 or ...Qh4+, White's weakened king gets torn apart fast.".to_string(),
                },
            ],
            recurring_motifs: vec![
                "fork".into(),
                "pin".into(),
                "discoveredAttack".into(),
                "deflection".into(),
                "backRankMate".into(),
                "endgame".into(),
                "mateIn2".into(),
                "mateIn3".into(),
            ],
        },
    ]
}

/// Classifies a game's opening from its UCI/SAN moves and optional PGN headers.
/// Returns (opening_slug, opening_name, eco).
pub fn classify_opening(
    moves_san: &[String],
    header_opening: Option<&str>,
    header_eco: Option<&str>,
) -> (String, String, String) {
    let clean: Vec<String> = moves_san
        .iter()
        .take(16)
        .map(|s| s.trim_end_matches(|c| matches!(c, '+' | '#' | '!' | '?')).to_string())
        .collect();

    let hdr_low = header_opening.unwrap_or("").to_lowercase();
    let eco = header_eco.unwrap_or("").to_string();

    // 1. Detect London System vs King's Indian Defense on 1. d4
    if clean.first().map(|s| s.as_str()) == Some("d4") {
        let white_moves: Vec<&str> = clean.iter().step_by(2).take(5).map(|s| s.as_str()).collect();
        let black_moves: Vec<&str> = clean.iter().skip(1).step_by(2).take(5).map(|s| s.as_str()).collect();

        let black_has_kid = black_moves.contains(&"Nf6")
            && black_moves.contains(&"g6")
            && (black_moves.contains(&"Bg7") || black_moves.contains(&"d6"));
        if black_has_kid && white_moves.contains(&"c4") {
            return (
                "kings_indian_defense".to_string(),
                "King's Indian Defense".to_string(),
                if eco.is_empty() { "E60".to_string() } else { eco },
            );
        }
        if white_moves.contains(&"Bf4") && !white_moves.contains(&"c4") {
            return (
                "london_system".to_string(),
                "London System".to_string(),
                if eco.is_empty() { "D02".to_string() } else { eco },
            );
        }
        if black_has_kid {
            return (
                "kings_indian_defense".to_string(),
                "King's Indian Defense".to_string(),
                if eco.is_empty() { "E60".to_string() } else { eco },
            );
        }
    }

    // 2. Detect Caro-Kann Defense: 1. e4 c6
    if clean.len() >= 2 && clean[0] == "e4" && clean[1] == "c6" {
        return (
            "caro_kann_defense".to_string(),
            "Caro-Kann Defense".to_string(),
            if eco.is_empty() { "B10".to_string() } else { eco },
        );
    }

    // 3. Detect Ruy Lopez: 1. e4 e5 2. Nf3 Nc6 3. Bb5
    if clean.len() >= 5
        && clean[0] == "e4"
        && clean[1] == "e5"
        && clean[2] == "Nf3"
        && clean[3] == "Nc6"
        && clean[4] == "Bb5"
    {
        return (
            "ruy_lopez".to_string(),
            "Ruy Lopez".to_string(),
            if eco.is_empty() { "C60".to_string() } else { eco },
        );
    }

    // 4. Detect King's Indian / Pirc transpositions via c4/Nf3/e4
    let black_moves: Vec<&str> = clean.iter().skip(1).step_by(2).take(6).map(|s| s.as_str()).collect();
    if black_moves.contains(&"Nf6") && black_moves.contains(&"g6") && black_moves.contains(&"Bg7") {
        return (
            "kings_indian_defense".to_string(),
            "King's Indian Defense".to_string(),
            if eco.is_empty() { "E60".to_string() } else { eco },
        );
    }

    // 5. Header fallback matching our 4 core systems
    if hdr_low.contains("london") {
        return ("london_system".to_string(), "London System".to_string(), eco);
    }
    if hdr_low.contains("ruy lopez") || hdr_low.contains("spanish") {
        return ("ruy_lopez".to_string(), "Ruy Lopez".to_string(), eco);
    }
    if hdr_low.contains("king's indian") || hdr_low.contains("kings indian") {
        return (
            "kings_indian_defense".to_string(),
            "King's Indian Defense".to_string(),
            eco,
        );
    }
    if hdr_low.contains("caro-kann") || hdr_low.contains("caro kann") {
        return (
            "caro_kann_defense".to_string(),
            "Caro-Kann Defense".to_string(),
            if eco.is_empty() { "B10".to_string() } else { eco },
        );
    }

    // 6. Common other openings for "Openings you play often"
    if clean.len() >= 2 && clean[0] == "e4" {
        if clean[1] == "c5" {
            return ("sicilian_defense".into(), "Sicilian Defense".into(), if eco.is_empty() { "B20".into() } else { eco });
        }
        if clean[1] == "e6" {
            return ("french_defense".into(), "French Defense".into(), if eco.is_empty() { "C00".into() } else { eco });
        }
        if clean.len() >= 5 && clean[1] == "e5" && clean[2] == "Nf3" && clean[3] == "Nc6" && clean[4] == "Bc4" {
            return ("italian_game".into(), "Italian Game".into(), if eco.is_empty() { "C50".into() } else { eco });
        }
    }
    if clean.len() >= 3 && clean[0] == "d4" && clean[1] == "d5" && clean[2] == "c4" {
        return ("queens_gambit".into(), "Queen's Gambit".into(), if eco.is_empty() { "D06".into() } else { eco });
    }

    if let Some(h) = header_opening {
        if !h.trim().is_empty() {
            let slug = h
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect::<String>()
                .trim_matches('_')
                .to_string();
            return (slug, h.trim().to_string(), eco);
        }
    }

    ("other_opening".to_string(), "Unclassified Opening".to_string(), eco)
}

/// Maps Lichess CSV OpeningTags string to our opening slug if relevant.
pub fn opening_slug_from_lichess_tags(tags: &str) -> Option<(&'static str, &'static str)> {
    let low = tags.to_lowercase();
    if low.contains("london_system") {
        Some(("london_system", "London System"))
    } else if low.contains("ruy_lopez") {
        Some(("ruy_lopez", "Ruy Lopez"))
    } else if low.contains("kings_indian_defense") {
        Some(("kings_indian_defense", "King's Indian Defense"))
    } else if low.contains("caro-kann") || low.contains("caro_kann") {
        Some(("caro_kann_defense", "Caro-Kann Defense"))
    } else {
        None
    }
}

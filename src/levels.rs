use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy)]
pub struct LevelDef {
    pub level: u8,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub min_rating: i32,
    pub max_rating: i32,
}

pub const CAMPAIGN_LEVELS: [LevelDef; 6] = [
    LevelDef {
        level: 1,
        name: "Foundations",
        subtitle: "Spot immediate threats, hanging pieces, and Mate in 1",
        min_rating: 0,
        max_rating: 1050,
    },
    LevelDef {
        level: 2,
        name: "Club Tactician",
        subtitle: "Two-move combinations, clean forks, and Mate in 2",
        min_rating: 1051,
        max_rating: 1300,
    },
    LevelDef {
        level: 3,
        name: "Pattern Hunter",
        subtitle: "Recurring opening motifs, discoveries, and kingside raids",
        min_rating: 1301,
        max_rating: 1550,
    },
    LevelDef {
        level: 4,
        name: "Sharp Calculator",
        subtitle: "Multi-move calculation, deflections, skewers, and Mate in 3",
        min_rating: 1551,
        max_rating: 1800,
    },
    LevelDef {
        level: 5,
        name: "Repertoire Master",
        subtitle: "Deep sacrifices, trapped pieces, and sharp endgame edges",
        min_rating: 1801,
        max_rating: 2100,
    },
    LevelDef {
        level: 6,
        name: "Grandmaster Trial",
        subtitle: "Tournament-grade knockouts from your toughest opening lines",
        min_rating: 2101,
        max_rating: 9999,
    },
];

#[derive(Debug, Clone, Copy)]
pub struct SkillDef {
    pub slug: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
    pub tags: &'static [&'static str],
}

pub const SKILL_TRACKS: [SkillDef; 10] = [
    SkillDef {
        slug: "mate_in_1",
        name: "Mate in 1",
        icon: "♔",
        description: "Instant knockout vision",
        tags: &["mateIn1"],
    },
    SkillDef {
        slug: "mate_in_2",
        name: "Mate in 2",
        icon: "♕",
        description: "Two-move mating nets",
        tags: &["mateIn2"],
    },
    SkillDef {
        slug: "mate_in_3_plus",
        name: "Mate in 3+",
        icon: "⚔",
        description: "Deep forced checkmates",
        tags: &["mateIn3", "mateIn4", "mateIn5"],
    },
    SkillDef {
        slug: "forks",
        name: "Forks",
        icon: "🔀",
        description: "Double attacks & royal forks",
        tags: &["fork"],
    },
    SkillDef {
        slug: "pins",
        name: "Pins",
        icon: "📌",
        description: "Freeze & overload defenders",
        tags: &["pin"],
    },
    SkillDef {
        slug: "discovered",
        name: "Discovered Attacks",
        icon: "⚡",
        description: "Unleash hidden sliders",
        tags: &["discoveredAttack", "discoveredCheck", "doubleCheck"],
    },
    SkillDef {
        slug: "skewers",
        name: "Skewers & Deflection",
        icon: "🏹",
        description: "Force key defenders off duty",
        tags: &["skewer", "deflection", "attraction"],
    },
    SkillDef {
        slug: "sacrifices",
        name: "Sacrifices",
        icon: "🔥",
        description: "Break open the king's shield",
        tags: &["sacrifice", "greekGift", "clearance"],
    },
    SkillDef {
        slug: "kingside",
        name: "Kingside & Back-Rank",
        icon: "🏰",
        description: "Storm the castled king",
        tags: &["kingsideAttack", "backRankMate", "exposedKing"],
    },
    SkillDef {
        slug: "traps_endgame",
        name: "Traps & Endgames",
        icon: "🎯",
        description: "Cage pieces & convert edges",
        tags: &["trappedPiece", "endgame", "capturingDefender"],
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerProgression {
    pub level: i64,
    pub rank_title: String,
    pub xp: i64,
    pub xp_in_level: i64,
    pub xp_for_next: i64,
    pub overall_rating: i64,
    pub daily_goal: i64,
    pub daily_solved: i64,
    pub best_streak: i64,
    pub total_stars: i64,
    pub max_stars: i64,
    pub unlock_all_levels: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignLevelView {
    pub level: u8,
    pub name: String,
    pub subtitle: String,
    pub min_rating: i32,
    pub max_rating: i32,
    pub rating_label: String,
    pub total_puzzles: i64,
    pub target_solves: i64,
    pub solved_count: i64,
    pub clean_count: i64,
    pub attempt_count: i64,
    pub accuracy_pct: i64,
    pub stars: i64,
    pub unlocked: bool,
    pub cleared: bool,
    pub is_current: bool,
    pub unlock_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillTrackView {
    pub slug: String,
    pub name: String,
    pub icon: String,
    pub description: String,
    pub level: u8,
    pub rank_name: String,
    pub xp: i64,
    pub xp_in_level: i64,
    pub xp_for_next: i64,
    pub target_rating: i32,
    pub solved_count: i64,
    pub attempt_count: i64,
    pub accuracy_pct: i64,
    pub current_streak: i64,
    pub best_rating_solved: i64,
    pub available_puzzles: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressionOverview {
    pub opening: String,
    pub source: String,
    pub player: PlayerProgression,
    pub levels: Vec<CampaignLevelView>,
    pub skills: Vec<SkillTrackView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillXpDelta {
    pub slug: String,
    pub name: String,
    pub icon: String,
    pub xp_gained: i64,
    pub old_level: u8,
    pub new_level: u8,
    pub rank_name: String,
    pub leveled_up: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelUpdateSummary {
    pub opening_slug: String,
    pub level_num: u8,
    pub level_name: String,
    pub solved_count: i64,
    pub target_solves: i64,
    pub stars: i64,
    pub cleared_now: bool,
    pub next_level_unlocked: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressionDelta {
    pub xp_gained: i64,
    pub player_xp: i64,
    pub player_level: i64,
    pub player_leveled_up: bool,
    pub daily_solved: i64,
    pub daily_goal: i64,
    pub level_update: Option<LevelUpdateSummary>,
    pub all_level_update: Option<LevelUpdateSummary>,
    pub skill_updates: Vec<SkillXpDelta>,
}

pub fn level_def(level: u8) -> Option<LevelDef> {
    CAMPAIGN_LEVELS.iter().copied().find(|l| l.level == level)
}

pub fn level_for_rating(rating: i32) -> u8 {
    for l in CAMPAIGN_LEVELS {
        if rating >= l.min_rating && rating <= l.max_rating {
            return l.level;
        }
    }
    6
}

pub fn skill_def(slug: &str) -> Option<SkillDef> {
    SKILL_TRACKS.iter().copied().find(|s| s.slug == slug)
}

pub fn matching_skills_for_themes(themes: &[String]) -> Vec<SkillDef> {
    SKILL_TRACKS
        .iter()
        .copied()
        .filter(|s| s.tags.iter().any(|tag| themes.iter().any(|t| t == tag)))
        .collect()
}

/// Computes (level 1..=5, rank_name, xp_into_level, xp_needed_for_next, target_rating)
pub fn skill_level_from_xp(xp: i64) -> (u8, &'static str, i64, i64, i32) {
    let thresholds: [(i64, u8, &'static str, i32); 5] = [
        (0, 1, "Novice", 950),
        (60, 2, "Bronze", 1220),
        (150, 3, "Silver", 1500),
        (280, 4, "Gold", 1780),
        (450, 5, "Master", 2060),
    ];
    for i in (0..thresholds.len()).rev() {
        let (min_xp, lv, rank, target) = thresholds[i];
        if xp >= min_xp {
            let next_span = if i + 1 < thresholds.len() {
                thresholds[i + 1].0 - min_xp
            } else {
                200
            };
            let into = (xp - min_xp).min(next_span);
            return (lv, rank, into, next_span, target);
        }
    }
    (1, "Novice", 0, 60, 950)
}

/// Smooth global player level curve: Lv 1=0, Lv 2=60, Lv 3=150, Lv 4=270, ...
pub fn player_level_from_xp(xp: i64) -> (i64, &'static str, i64, i64) {
    let mut lv: i64 = 1;
    let mut base: i64 = 0;
    loop {
        let span = 60 + (lv - 1) * 35;
        if xp < base + span || lv >= 50 {
            let title = match lv {
                1..=2 => "Pawn Learner",
                3..=5 => "Club Student",
                6..=9 => "Tactical Knight",
                10..=14 => "Opening Tactician",
                15..=21 => "Candidate Master",
                _ => "Grandmaster Scholar",
            };
            return (lv, title, (xp - base).max(0), span);
        }
        base += span;
        lv += 1;
    }
}

fn matches_source_filter(puzzle_source: &str, filter: &str) -> bool {
    match filter {
        "opening" => puzzle_source == "opening_curated" || puzzle_source == "lichess",
        "my_games" => puzzle_source == "my_games",
        _ => true,
    }
}

pub async fn get_progression_overview(
    pool: &SqlitePool,
    opening_filter: &str,
    source_filter: &str,
) -> Result<ProgressionOverview, String> {
    let opening = if opening_filter.is_empty() {
        "all"
    } else {
        opening_filter
    };
    let source = if source_filter.is_empty() {
        "all"
    } else {
        source_filter
    };

    // Load player profile + normalize daily counter if calendar date rolled over
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let prof = sqlx::query(
        "SELECT overall_rating, xp, daily_goal, daily_solved, daily_date, unlock_all_levels FROM user_profile WHERE id = 1",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;

    let overall_rating: i64 = prof.get("overall_rating");
    let xp: i64 = prof.get("xp");
    let daily_goal: i64 = prof.get("daily_goal");
    let daily_date: String = prof.get("daily_date");
    let daily_solved: i64 = if daily_date == today {
        prof.get("daily_solved")
    } else {
        0
    };
    let unlock_all: bool = prof.get::<i64, _>("unlock_all_levels") != 0;

    let best_streak: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(best_streak), 0) FROM opening_progress")
            .fetch_one(pool)
            .await
            .unwrap_or(0);

    // Count available puzzles per level & per skill track for the chosen opening + source
    let puzzle_rows = sqlx::query("SELECT opening_slug, source, rating, themes_json FROM puzzles")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;

    let mut level_counts: HashMap<u8, i64> = HashMap::new();
    let mut skill_counts: HashMap<&'static str, i64> = HashMap::new();

    for r in puzzle_rows {
        let op: String = r.get("opening_slug");
        let src: String = r.get("source");
        if opening != "all" && op != opening {
            continue;
        }
        if !matches_source_filter(&src, source) {
            continue;
        }
        let rating: i32 = r.get("rating");
        let lv = level_for_rating(rating);
        *level_counts.entry(lv).or_default() += 1;

        let tj: String = r.get("themes_json");
        if let Ok(themes) = serde_json::from_str::<Vec<String>>(&tj) {
            for s in matching_skills_for_themes(&themes) {
                *skill_counts.entry(s.slug).or_default() += 1;
            }
        }
    }

    // Load saved campaign level_progress for this opening
    let lp_rows = sqlx::query(
        "SELECT level_num, solved_count, clean_count, attempt_count, stars FROM level_progress WHERE opening_slug = ?",
    )
    .bind(opening)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut lp_map: HashMap<u8, (i64, i64, i64, i64)> = HashMap::new();
    for r in lp_rows {
        let lv = r.get::<i64, _>("level_num") as u8;
        lp_map.insert(
            lv,
            (
                r.get("solved_count"),
                r.get("clean_count"),
                r.get("attempt_count"),
                r.get("stars"),
            ),
        );
    }

    let mut levels = Vec::with_capacity(CAMPAIGN_LEVELS.len());
    let mut prev_cleared_or_empty = true;
    let mut prev_remaining = 0i64;
    let mut found_current = false;
    let mut total_stars = 0i64;

    for def in CAMPAIGN_LEVELS {
        let total_puzzles = *level_counts.get(&def.level).unwrap_or(&0);
        // Vacuously-true boundary: target is min(5, available); if 0 puzzles, target is 0
        let target_solves = if total_puzzles == 0 {
            0
        } else {
            total_puzzles.min(5)
        };
        let (solved, clean, attempts, stars) = lp_map.get(&def.level).copied().unwrap_or((0, 0, 0, 0));
        let acc = if attempts > 0 {
            (clean * 100) / attempts
        } else {
            0
        };
        let cleared = target_solves > 0 && (stars >= 1 || solved >= target_solves);
        let unlocked = def.level == 1 || unlock_all || prev_cleared_or_empty;
        let is_current = unlocked && !cleared && !found_current && total_puzzles > 0;
        if is_current {
            found_current = true;
        }
        total_stars += stars;

        let unlock_hint = if !unlocked {
            Some(format!(
                "Clear {} more puzzle{} in Lv {} to unlock",
                prev_remaining.max(1),
                if prev_remaining == 1 { "" } else { "s" },
                def.level - 1
            ))
        } else {
            None
        };

        let rating_label = if def.level == 1 {
            format!("≤ {} Elo", def.max_rating)
        } else if def.level == 6 {
            format!("{}+ Elo", def.min_rating)
        } else {
            format!("{}–{} Elo", def.min_rating, def.max_rating)
        };

        levels.push(CampaignLevelView {
            level: def.level,
            name: def.name.to_string(),
            subtitle: def.subtitle.to_string(),
            min_rating: def.min_rating,
            max_rating: def.max_rating,
            rating_label,
            total_puzzles,
            target_solves,
            solved_count: solved,
            clean_count: clean,
            attempt_count: attempts,
            accuracy_pct: acc,
            stars,
            unlocked,
            cleared,
            is_current,
            unlock_hint,
        });

        prev_cleared_or_empty = cleared || total_puzzles == 0;
        prev_remaining = (target_solves - solved).max(0);
    }

    // Load all 10 skill_progress rows
    let sp_rows = sqlx::query(
        "SELECT skill_slug, xp, solved_count, clean_count, attempt_count, current_streak, best_rating_solved FROM skill_progress",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut sp_map: HashMap<String, (i64, i64, i64, i64, i64, i64)> = HashMap::new();
    for r in sp_rows {
        sp_map.insert(
            r.get("skill_slug"),
            (
                r.get("xp"),
                r.get("solved_count"),
                r.get("clean_count"),
                r.get("attempt_count"),
                r.get("current_streak"),
                r.get("best_rating_solved"),
            ),
        );
    }

    let mut skills = Vec::with_capacity(SKILL_TRACKS.len());
    for def in SKILL_TRACKS {
        let (s_xp, solved, clean, attempts, streak, best_r) =
            sp_map.get(def.slug).copied().unwrap_or((0, 0, 0, 0, 0, 0));
        let (lv, rank, into, next_span, target_rating) = skill_level_from_xp(s_xp);
        let acc = if attempts > 0 {
            (clean * 100) / attempts
        } else {
            0
        };
        let available = *skill_counts.get(def.slug).unwrap_or(&0);

        skills.push(SkillTrackView {
            slug: def.slug.to_string(),
            name: def.name.to_string(),
            icon: def.icon.to_string(),
            description: def.description.to_string(),
            level: lv,
            rank_name: rank.to_string(),
            xp: s_xp,
            xp_in_level: into,
            xp_for_next: next_span,
            target_rating,
            solved_count: solved,
            attempt_count: attempts,
            accuracy_pct: acc,
            current_streak: streak,
            best_rating_solved: best_r,
            available_puzzles: available,
        });
    }

    let (p_lv, p_title, p_into, p_next) = player_level_from_xp(xp);

    Ok(ProgressionOverview {
        opening: opening.to_string(),
        source: source.to_string(),
        player: PlayerProgression {
            level: p_lv,
            rank_title: p_title.to_string(),
            xp,
            xp_in_level: p_into,
            xp_for_next: p_next,
            overall_rating,
            daily_goal,
            daily_solved,
            best_streak,
            total_stars,
            max_stars: (CAMPAIGN_LEVELS.len() as i64) * 3,
            unlock_all_levels: unlock_all,
        },
        levels,
        skills,
    })
}

/// Records Campaign Level progress (opening + "all"), Tactical Skill XP, Player XP, and Daily Goal.
pub async fn record_level_and_skill_progress(
    pool: &SqlitePool,
    opening_slug: &str,
    puzzle_rating: i32,
    themes: &[String],
    solved: bool,
    clean_solve: bool,
) -> Result<ProgressionDelta, String> {
    let lv_num = level_for_rating(puzzle_rating);
    let lv_def = level_def(lv_num).unwrap_or(CAMPAIGN_LEVELS[0]);

    let base_xp: i64 = if !solved {
        5 // Small learning effort XP so students never feel stuck
    } else if clean_solve {
        30
    } else {
        15
    };

    // 1. Update Campaign Level progress for BOTH the specific opening AND "all" repertoire
    let mut primary_level_update: Option<LevelUpdateSummary> = None;
    let mut all_level_update: Option<LevelUpdateSummary> = None;
    let mut any_cleared_now = false;

    let scopes: Vec<&str> = if opening_slug == "all" {
        vec!["all"]
    } else {
        vec![opening_slug, "all"]
    };

    for scope in scopes {
        let total_in_band: i64 = if scope == "all" {
            sqlx::query_scalar("SELECT COUNT(*) FROM puzzles WHERE rating >= ? AND rating <= ?")
                .bind(lv_def.min_rating)
                .bind(lv_def.max_rating)
                .fetch_one(pool)
                .await
                .unwrap_or(5)
        } else {
            sqlx::query_scalar(
                "SELECT COUNT(*) FROM puzzles WHERE opening_slug = ? AND rating >= ? AND rating <= ?",
            )
            .bind(scope)
            .bind(lv_def.min_rating)
            .bind(lv_def.max_rating)
            .fetch_one(pool)
            .await
            .unwrap_or(5)
        };
        let target_solves = total_in_band.clamp(1, 5);

        let existing = sqlx::query(
            "SELECT solved_count, clean_count, attempt_count, stars FROM level_progress WHERE opening_slug = ? AND level_num = ?",
        )
        .bind(scope)
        .bind(lv_num as i64)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;

        let (prev_solved, prev_clean, prev_att, prev_stars) = existing
            .map(|r| {
                (
                    r.get::<i64, _>("solved_count"),
                    r.get::<i64, _>("clean_count"),
                    r.get::<i64, _>("attempt_count"),
                    r.get::<i64, _>("stars"),
                )
            })
            .unwrap_or((0, 0, 0, 0));

        let new_solved = prev_solved + if solved { 1 } else { 0 };
        let new_clean = prev_clean + if clean_solve { 1 } else { 0 };
        let new_att = prev_att + 1;
        let acc = (new_clean as f64) / (new_att.max(1) as f64);

        let computed_stars = if new_solved < target_solves {
            0
        } else if acc >= 0.88 {
            3
        } else if acc >= 0.70 {
            2
        } else {
            1
        };
        let new_stars = prev_stars.max(computed_stars);
        let cleared_now = prev_stars == 0 && new_stars >= 1;

        sqlx::query(
            r#"INSERT INTO level_progress (opening_slug, level_num, solved_count, clean_count, attempt_count, stars, cleared_at, updated_at)
               VALUES (?, ?, ?, ?, ?, ?, CASE WHEN ? >= 1 THEN datetime('now') ELSE NULL END, datetime('now'))
               ON CONFLICT(opening_slug, level_num) DO UPDATE SET
                   solved_count = excluded.solved_count,
                   clean_count = excluded.clean_count,
                   attempt_count = excluded.attempt_count,
                   stars = excluded.stars,
                   cleared_at = COALESCE(level_progress.cleared_at, excluded.cleared_at),
                   updated_at = datetime('now')"#,
        )
        .bind(scope)
        .bind(lv_num as i64)
        .bind(new_solved)
        .bind(new_clean)
        .bind(new_att)
        .bind(new_stars)
        .bind(new_stars)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

        let summary = LevelUpdateSummary {
            opening_slug: scope.to_string(),
            level_num: lv_num,
            level_name: lv_def.name.to_string(),
            solved_count: new_solved,
            target_solves,
            stars: new_stars,
            cleared_now,
            next_level_unlocked: if cleared_now && lv_num < 6 {
                Some(lv_num + 1)
            } else {
                None
            },
        };
        if cleared_now {
            any_cleared_now = true;
        }
        if scope == "all" {
            all_level_update = Some(summary.clone());
        }
        if scope == opening_slug {
            primary_level_update = Some(summary);
        }
    }
    let bonus_xp: i64 = if any_cleared_now { 100 } else { 0 };

    // 2. Update every matching Tactical Skill Track!
    let mut skill_updates = Vec::new();
    let matched = matching_skills_for_themes(themes);
    for sk in matched {
        let existing = sqlx::query(
            "SELECT xp, solved_count, clean_count, attempt_count, current_streak, best_rating_solved FROM skill_progress WHERE skill_slug = ?",
        )
        .bind(sk.slug)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;

        let (prev_xp, prev_sol, prev_clean, prev_att, prev_st, prev_best) = existing
            .map(|r| {
                (
                    r.get::<i64, _>("xp"),
                    r.get::<i64, _>("solved_count"),
                    r.get::<i64, _>("clean_count"),
                    r.get::<i64, _>("attempt_count"),
                    r.get::<i64, _>("current_streak"),
                    r.get::<i64, _>("best_rating_solved"),
                )
            })
            .unwrap_or((0, 0, 0, 0, 0, 0));

        let (old_lv, _, _, _, _) = skill_level_from_xp(prev_xp);
        let gain = if !solved {
            4
        } else if clean_solve {
            30
        } else {
            15
        };
        let new_xp = prev_xp + gain;
        let (new_lv, new_rank, _, _, _) = skill_level_from_xp(new_xp);
        let new_sol = prev_sol + if solved { 1 } else { 0 };
        let new_clean = prev_clean + if clean_solve { 1 } else { 0 };
        let new_att = prev_att + 1;
        let new_st = if clean_solve {
            prev_st + 1
        } else if solved {
            prev_st
        } else {
            0
        };
        let new_best = if solved {
            prev_best.max(puzzle_rating as i64)
        } else {
            prev_best
        };

        sqlx::query(
            r#"INSERT INTO skill_progress (skill_slug, xp, solved_count, clean_count, attempt_count, current_streak, best_rating_solved, updated_at)
               VALUES (?, ?, ?, ?, ?, ?, ?, datetime('now'))
               ON CONFLICT(skill_slug) DO UPDATE SET
                   xp = excluded.xp,
                   solved_count = excluded.solved_count,
                   clean_count = excluded.clean_count,
                   attempt_count = excluded.attempt_count,
                   current_streak = excluded.current_streak,
                   best_rating_solved = excluded.best_rating_solved,
                   updated_at = datetime('now')"#,
        )
        .bind(sk.slug)
        .bind(new_xp)
        .bind(new_sol)
        .bind(new_clean)
        .bind(new_att)
        .bind(new_st)
        .bind(new_best)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

        skill_updates.push(SkillXpDelta {
            slug: sk.slug.to_string(),
            name: sk.name.to_string(),
            icon: sk.icon.to_string(),
            xp_gained: gain,
            old_level: old_lv,
            new_level: new_lv,
            rank_name: new_rank.to_string(),
            leveled_up: new_lv > old_lv,
        });
    }

    // 3. Update global Player XP & Daily Goal
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let prof = sqlx::query("SELECT xp, daily_goal, daily_solved, daily_date FROM user_profile WHERE id = 1")
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    let prev_pxp: i64 = prof.get("xp");
    let daily_goal: i64 = prof.get("daily_goal");
    let prev_daily_date: String = prof.get("daily_date");
    let prev_daily_solved: i64 = if prev_daily_date == today {
        prof.get("daily_solved")
    } else {
        0
    };

    let total_xp_gained = base_xp + bonus_xp;
    let new_pxp = prev_pxp + total_xp_gained;
    let new_daily = prev_daily_solved + if solved { 1 } else { 0 };
    let (old_plv, _, _, _) = player_level_from_xp(prev_pxp);
    let (new_plv, _, _, _) = player_level_from_xp(new_pxp);

    sqlx::query(
        "UPDATE user_profile SET xp = ?, daily_solved = ?, daily_date = ? WHERE id = 1",
    )
    .bind(new_pxp)
    .bind(new_daily)
    .bind(&today)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(ProgressionDelta {
        xp_gained: total_xp_gained,
        player_xp: new_pxp,
        player_level: new_plv,
        player_leveled_up: new_plv > old_plv,
        daily_solved: new_daily,
        daily_goal,
        level_update: primary_level_update,
        all_level_update,
        skill_updates,
    })
}

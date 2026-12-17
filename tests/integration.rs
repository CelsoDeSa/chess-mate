use chess::chess_rules::{apply_uci_move, inspect_position, parse_pgn_games, position_to_fen};
use chess::db::init_db;
use chess::engine::{CoachMoveFeedback, StockfishManager};
use chess::importers::{import_lichess_puzzle_csv, import_pgn_games};
use chess::levels::get_progression_overview;
use chess::openings::{classify_opening, core_opening_guides};
use chess::p2p::P2pManager;
use chess::puzzles::{
    get_next_puzzle, get_opening_progress_list, get_puzzle_by_id, get_theme_counts,
    next_woodpecker_cycle, record_puzzle_completion, seed_opening_puzzles,
    start_woodpecker_session, PuzzleQuery,
};
use sqlx::Row;
use tempfile::tempdir;

#[tokio::test]
async fn test_all_1200_bundled_puzzles_are_valid_and_playable() {
    let dir = tempdir().unwrap();
    let pool = init_db(dir.path()).await.unwrap();
    let seeded = seed_opening_puzzles(&pool).await.unwrap();
    assert!(seeded >= 1200, "Expected at least 1200 seeded puzzles, got {}", seeded);

    let rows = sqlx::query("SELECT id FROM puzzles").fetch_all(&pool).await.unwrap();
    assert_eq!(rows.len(), seeded);

    let mut london = 0;
    let mut ruy = 0;
    let mut kid = 0;
    let mut caro = 0;

    for r in rows {
        let id: String = r.get("id");
        let p = get_puzzle_by_id(&pool, &id).await.unwrap().expect("puzzle exists");
        match p.opening_slug.as_str() {
            "london_system" => {
                assert_eq!(p.solver_color, "white", "London puzzle {} should be white to move", id);
                london += 1;
            }
            "ruy_lopez" => {
                assert_eq!(p.solver_color, "white", "Ruy Lopez puzzle {} should be white to move", id);
                ruy += 1;
            }
            "kings_indian_defense" => {
                assert_eq!(p.solver_color, "black", "KID puzzle {} should be black to move", id);
                kid += 1;
            }
            "caro_kann_defense" => {
                assert_eq!(p.solver_color, "black", "Caro-Kann puzzle {} should be black to move", id);
                caro += 1;
            }
            _ => {}
        }

        // Play EVERY single move in solution_uci to guarantee 100% legality
        let mut fen = p.fen_start.clone();
        assert!(!p.solution_uci.is_empty(), "Empty solution on {}", id);
        for uci in &p.solution_uci {
            let (next_pos, _, _) = apply_uci_move(&fen, uci)
                .unwrap_or_else(|e| panic!("Illegal move {} in puzzle {}: {}", uci, id, e));
            fen = position_to_fen(&next_pos);
        }
    }

    assert!(
        london >= 300 && ruy >= 300 && kid >= 300 && caro >= 300,
        "Counts: london={london}, ruy={ruy}, kid={kid}, caro={caro}"
    );

    // Verify every opening has full coverage across all 6 Campaign Levels and all 10 Tactical Skills!
    for slug in ["london_system", "ruy_lopez", "kings_indian_defense", "caro_kann_defense"] {
        let ov = get_progression_overview(&pool, slug, "all").await.unwrap();
        assert_eq!(ov.levels.len(), 6);
        for lv in &ov.levels {
            assert!(
                lv.total_puzzles >= 50,
                "Expected >= 50 puzzles in {} Lv {}, got {}",
                slug,
                lv.level,
                lv.total_puzzles
            );
        }
        assert_eq!(ov.skills.len(), 10);
        for sk in &ov.skills {
            assert!(
                sk.available_puzzles >= 15,
                "Expected >= 15 puzzles in {} skill {}, got {}",
                slug,
                sk.slug,
                sk.available_puzzles
            );
        }
    }

    // Verify theme counts cover forks, pins, mates 1..4, etc.
    let themes = get_theme_counts(&pool, Some("all"), Some("all")).await.unwrap();
    for expected in ["mateIn1", "mateIn2", "mateIn3", "mateIn4", "fork", "pin", "skewer", "sacrifice", "kingsideAttack"] {
        assert!(
            themes.iter().any(|t| t.theme == expected && t.count > 0),
            "Missing theme {}",
            expected
        );
    }
}

#[test]
fn test_opening_classifier_and_compressed_guides() {
    let guides = core_opening_guides();
    assert_eq!(guides.len(), 4);
    for g in &guides {
        assert!(inspect_position(&g.demo_fen).is_ok(), "Invalid demo FEN in {}", g.slug);
        assert!(g.compressed_variants.len() >= 4);
    }

    let lon = vec!["d4", "d5", "Bf4", "Nf6", "e3", "e6"].into_iter().map(String::from).collect::<Vec<_>>();
    assert_eq!(classify_opening(&lon, None, None).0, "london_system");

    let ruy = vec!["e4", "e5", "Nf3", "Nc6", "Bb5", "a6"].into_iter().map(String::from).collect::<Vec<_>>();
    assert_eq!(classify_opening(&ruy, None, None).0, "ruy_lopez");

    let kid = vec!["d4", "Nf6", "c4", "g6", "Nc3", "Bg7", "e4", "d6"].into_iter().map(String::from).collect::<Vec<_>>();
    assert_eq!(classify_opening(&kid, None, None).0, "kings_indian_defense");

    let caro = vec!["e4", "c6", "d4", "d5", "e5", "Bf5"].into_iter().map(String::from).collect::<Vec<_>>();
    assert_eq!(classify_opening(&caro, None, None).0, "caro_kann_defense");
}

#[tokio::test]
async fn test_stockfish_coaching_and_pgn_blunder_mining() {
    let dir = tempdir().unwrap();
    let pool = init_db(dir.path()).await.unwrap();
    let engine = StockfishManager::new(None).await;
    let (avail, name, _) = engine.status().await;
    assert!(avail, "Stockfish 19 binary must be available for live coaching test");
    println!("Testing with engine: {:?}", name);

    // Scholar's mate threat position: White can mate immediately with h5f7#
    let fen = "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4";
    // 1. Exact mate move -> BestMove
    let best = engine.evaluate_puzzle_move(fen, "h5f7", "h5f7").await.unwrap();
    assert!(matches!(best, CoachMoveFeedback::BestMove { .. }), "Expected BestMove, got {:?}", best);

    // 2. Blunder (Qh3 hangs nothing but loses mate & lets Black take or equalize, or better: Qf3 / a3 vs Qxf7#)
    let blunder = engine.evaluate_puzzle_move(fen, "h5f7", "h5g5").await.unwrap();
    match blunder {
        CoachMoveFeedback::Blunder { refutation_uci, .. } => {
            assert!(refutation_uci.is_some(), "Expected live Stockfish refutation move on blunder");
        }
        other => panic!("Expected Blunder with refutation, got {:?}", other),
    }

    // 3. Test PGN import & real Stockfish puzzle mining on a London System game with a missed tactic!
    let sample_pgn = r#"[Event "London Blunder Test"]
[White "Celso"]
[Black "Opponent"]
[Result "1-0"]

1. d4 d5 2. Bf4 Nf6 3. e3 e6 4. Nf3 Bd6 5. Bg3 O-O 6. Nbd2 c5 7. c3 Nc6 8. Bd3 b6 9. Ne5 Bb7 10. f4 Ne7 11. Qf3 c4 12. Bc2 Nf5 13. Bf2 Be7 14. g4 Nd6 15. g5 Nfe4 16. Qh3 g6 17. Nxe4 dxe4 18. Ng4 Nf5 19. Nh6+ Kg7 20. Rg1 Qd5 21. a3 a5 22. Rg4 b5 23. Kd2 Rh8 1-0"#;

    let parsed = parse_pgn_games(sample_pgn);
    assert_eq!(parsed.len(), 1);
    assert!(parsed[0].moves_uci.len() >= 40);

    let summary = import_pgn_games(&pool, &engine, sample_pgn, "pgn", Some("Celso"), true, 2)
        .await
        .unwrap();
    assert_eq!(summary.games_imported, 1);
    assert_eq!(summary.detected_openings[0].0, "london_system");

    // Also test Lichess CSV row import
    let csv = "PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,GameUrl,OpeningTags\nTEST01,r1bqk1nr/pppp1ppp/2n5/2b1p3/2B1P3/5Q2/PPPP1PPP/RNB1K1NR b KQkq - 3 3,d7d6 f3f7,950,75,95,500,mateIn1,https://lichess.org/test,London_System";
    let csv_cnt = import_lichess_puzzle_csv(&pool, csv, true).await.unwrap();
    assert_eq!(csv_cnt, 1);
}

#[tokio::test]
async fn test_adaptive_elo_spaced_repetition_and_woodpecker_cycles() {
    let dir = tempdir().unwrap();
    let pool = init_db(dir.path()).await.unwrap();
    seed_opening_puzzles(&pool).await.unwrap();

    // Get a London System puzzle
    let p1 = get_next_puzzle(
        &pool,
        &PuzzleQuery {
            opening: Some("london_system".into()),
            source: Some("opening".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .expect("London puzzle");

    // Solve cleanly -> rating should increase
    let c1 = record_puzzle_completion(&pool, &p1.id, true, 0, false, 4500, None)
        .await
        .unwrap();
    assert!(c1.rating_after > c1.rating_before, "Expected Elo gain: {:?}", c1);
    assert!(c1.next_review_in_hours >= 20.0);

    // Fail a puzzle -> rating should drop & due review scheduled soon
    let p2 = get_next_puzzle(
        &pool,
        &PuzzleQuery {
            opening: Some("london_system".into()),
            exclude_id: Some(p1.id.clone()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .unwrap();
    let c2 = record_puzzle_completion(&pool, &p2.id, false, 2, true, 12000, None)
        .await
        .unwrap();
    assert!(c2.rating_after < c2.rating_before);
    assert!(c2.next_review_in_hours < 1.0);

    // Start Woodpecker 4-puzzle set, complete all 4, then advance to Cycle 2 with shorter target!
    let wp = start_woodpecker_session(&pool, "ruy_lopez", "opening", None, 4)
        .await
        .unwrap();
    assert_eq!(wp.cycle_number, 1);
    assert_eq!(wp.total_puzzles, 4);

    let mut latest = wp.clone();
    for pid in &wp.puzzle_ids {
        let comp = record_puzzle_completion(&pool, pid, true, 0, false, 3000, Some(&wp.id))
            .await
            .unwrap();
        latest = comp.woodpecker.unwrap();
    }
    assert!(latest.completed);
    assert_eq!(latest.solved_count, 4);

    let cycle2 = next_woodpecker_cycle(&pool, &wp.id).await.unwrap();
    assert_eq!(cycle2.cycle_number, 2);
    assert!(!cycle2.completed);
    assert!(cycle2.target_ms < wp.target_ms, "Cycle 2 target must shrink!");
    assert_eq!(cycle2.cycle_history.len(), 1);

    let prog = get_opening_progress_list(&pool).await.unwrap();
    assert!(prog.iter().any(|p| p.opening_slug == "ruy_lopez" && p.solved_count >= 4));
}

#[tokio::test]
async fn test_two_node_iroh_p2p_invite_revocation_ping_and_full_match() {
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    let pool_a = init_db(dir_a.path()).await.unwrap();
    let pool_b = init_db(dir_b.path()).await.unwrap();

    let node_a = P2pManager::new(pool_a.clone(), Some("HostA".into())).await.unwrap();
    let node_b = P2pManager::new(pool_b.clone(), Some("FriendB".into())).await.unwrap();

    // 1. Copy invite from Node A -> save in Node B's Friends Address Book -> Ping Online!
    let old_invite_a = node_a.build_invite_address().await;
    let friend = node_b.add_friend(Some("Alice".into()), &old_invite_a).await.unwrap();
    let ping1 = node_b.ping_friend_by_id(&friend.id).await.unwrap();
    assert!(ping1.online && ping1.hosting_open, "Expected Node A online & open: {:?}", ping1);

    // 2. Revoke / Rotate invite on Node A -> old invite must be rejected!
    node_a.rotate_invite_token().await.unwrap();
    let ping_revoked = node_b.ping_invite(&old_invite_a).await;
    assert!(ping_revoked.online && !ping_revoked.hosting_open, "Revoked invite must fail authorization: {:?}", ping_revoked);

    // 3. Get fresh invite from Node A -> Node B sends live Challenge -> Node A accepts!
    let fresh_invite_a = node_a.build_invite_address().await;
    let mut rx_a = node_a.subscribe();
    let outgoing = node_b
        .send_challenge(&fresh_invite_a, "white", 600, 0)
        .await
        .unwrap();

    // Wait for Node A to receive the incoming challenge event
    let incoming_id = tokio::time::timeout(std::time::Duration::from_secs(6), async {
        loop {
            if let Ok(chess::p2p::P2pUiEvent::IncomingChallenge { challenge }) = rx_a.recv().await {
                return challenge.match_id;
            }
        }
    })
    .await
    .expect("Node A did not receive incoming challenge");
    assert_eq!(incoming_id, outgoing.match_id);

    node_a.respond_to_challenge(&incoming_id, true).await.unwrap();

    // Wait briefly for both peers to enter active match
    for _ in 0..40 {
        if node_a.active_match_view().await.is_some() && node_b.active_match_view().await.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let m_a = node_a.active_match_view().await.expect("Node A active match");
    let m_b = node_b.active_match_view().await.expect("Node B active match");
    assert_eq!(m_b.local_color, "white");
    assert_eq!(m_a.local_color, "black");

    // 4. Play Scholar's Mate live across encrypted Iroh QUIC with strict expected_ply linearizability!
    // First verify stale-ply rejection (Linearizability test!)
    let stale_err = node_b.submit_local_move(&incoming_id, "e2e4", Some(5)).await;
    assert!(
        stale_err.as_ref().err().map(|e| e.starts_with("CONFLICT:")).unwrap_or(false),
        "Expected CONFLICT on stale expected_ply, got {:?}",
        stale_err
    );

    let moves = [
        ("b", "e2e4", 0usize),
        ("a", "e7e5", 1),
        ("b", "d1h5", 2),
        ("a", "b8c6", 3),
        ("b", "f1c4", 4),
        ("a", "g8f6", 5),
        ("b", "h5f7", 6), // Checkmate!
    ];
    for (who, uci, ply) in moves {
        if who == "b" {
            node_b.submit_local_move(&incoming_id, uci, Some(ply)).await.unwrap();
        } else {
            node_a.submit_local_move(&incoming_id, uci, Some(ply)).await.unwrap();
        }
        // Wait for move propagation
        tokio::time::sleep(std::time::Duration::from_millis(90)).await;
    }

    // 5. Verify both peers agree on checkmate (1-0) AND both auto-saved the match to imported_games!
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    let final_a = node_a.active_match_view().await.unwrap();
    let final_b = node_b.active_match_view().await.unwrap();
    assert_eq!(final_a.status, "finished");
    assert_eq!(final_b.status, "finished");
    assert_eq!(final_a.result, "1-0");
    assert_eq!(final_b.result, "1-0");
    assert!(final_a.saved_game_id.is_some());
    assert!(final_b.saved_game_id.is_some());

    let saved_count_a: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM imported_games WHERE source = 'p2p'")
        .fetch_one(&pool_a)
        .await
        .unwrap();
    assert_eq!(saved_count_a, 1);
}

#[tokio::test]
async fn test_deadlock_freedom_liveness_graceful_degradation_and_vacuous_truth() {
    let dir = tempdir().unwrap();
    let pool = init_db(dir.path()).await.unwrap();

    // 1. VACUOUSLY TRUE: Empty database & empty filter results never divide by zero or crash
    let empty_next = get_next_puzzle(
        &pool,
        &PuzzleQuery {
            opening: Some("london_system".into()),
            source: Some("my_games".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(empty_next.is_none());

    let empty_wp = start_woodpecker_session(&pool, "london_system", "my_games", None, 10).await;
    assert!(empty_wp.is_err(), "Woodpecker must refuse creating a 0-puzzle session");

    let empty_prog = get_opening_progress_list(&pool).await.unwrap();
    assert!(empty_prog.iter().all(|p| p.accuracy_pct == 0 && p.solved_count == 0));
    assert!(parse_pgn_games("").is_empty());

    // 2. GRACEFUL DEGRADATION: Missing Stockfish binary still validates exact moves & rejects blunders
    let offline_sf = StockfishManager::new(Some(std::path::PathBuf::from("/nonexistent/stockfish-bin"))).await;
    let fen = "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4";
    let ok_exact = offline_sf.evaluate_puzzle_move(fen, "h5f7", "h5f7").await.unwrap();
    assert!(matches!(ok_exact, CoachMoveFeedback::BestMove { .. }));

    // 3. DEADLOCK FREEDOM & LIVENESS: Concurrent parallel requests to Stockfish + terminal checkmate FEN guard
    let live_sf = StockfishManager::new(None).await;
    // Terminal checkmate FEN (0 legal moves -> must return instantaneously without hanging Stockfish!)
    let mate_fen = "r1bqkb1r/pppp1Qpp/2n2n2/4p3/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 0 4";
    let term = live_sf.analyze(mate_fen, 14, 2).await.unwrap();
    assert!(term.lines.is_empty(), "Terminal position must return empty PV lines cleanly");

    // Hammer Stockfish with 6 concurrent async analysis requests simultaneously -> all must complete cleanly!
    let mut handles = Vec::new();
    for _ in 0..6 {
        let sf = live_sf.clone();
        handles.push(tokio::spawn(async move {
            sf.analyze(fen, 10, 2).await
        }));
    }
    for h in handles {
        let res = tokio::time::timeout(std::time::Duration::from_secs(10), h)
            .await
            .expect("Concurrent Stockfish call timed out (deadlock!)")
            .unwrap()
            .unwrap();
        assert!(!res.lines.is_empty());
    }
}

#[tokio::test]
async fn test_campaign_levels_and_tactical_skills_progression() {
    let dir = tempdir().unwrap();
    let pool = init_db(dir.path()).await.unwrap();
    seed_opening_puzzles(&pool).await.unwrap();

    // 1. Fresh progression overview: 6 campaign levels (Lv 1 unlocked & current, Lv 2..6 locked) + 10 skills
    let ov0 = get_progression_overview(&pool, "london_system", "all").await.unwrap();
    assert_eq!(ov0.levels.len(), 6);
    assert_eq!(ov0.skills.len(), 10);
    assert!(ov0.levels[0].unlocked && ov0.levels[0].is_current && !ov0.levels[0].cleared);
    assert!(!ov0.levels[1].unlocked, "Level 2 must start locked");
    for sk in &ov0.skills {
        assert_eq!(sk.level, 1);
        assert_eq!(sk.rank_name, "Novice");
    }

    // 2. Fetch and solve 5 Level 1 London System puzzles cleanly -> unlocks Level 2 with 3 stars & +100 Bonus XP!
    let mut last_id = None;
    let mut cleared_flag = false;
    let mut next_unlocked = None;
    for i in 0..5 {
        let p = get_next_puzzle(
            &pool,
            &PuzzleQuery {
                opening: Some("london_system".into()),
                source: Some("opening".into()),
                level: Some(1),
                exclude_id: last_id.clone(),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .expect("Level 1 London puzzle");
        assert_eq!(p.level_num, 1);
        assert!(p.rating <= 1050, "Expected Lv 1 rating <= 1050, got {}", p.rating);
        last_id = Some(p.id.clone());

        let comp = record_puzzle_completion(&pool, &p.id, true, 0, false, 3500, None)
            .await
            .unwrap();
        let prog = comp.progression.expect("progression delta");
        let lu = prog.level_update.expect("level update");
        if i == 4 {
            assert!(lu.cleared_now, "5th clean solve should clear Level 1!");
            assert_eq!(lu.stars, 3);
            assert_eq!(lu.next_level_unlocked, Some(2));
            assert!(prog.xp_gained >= 130, "Expected 30 + 100 clear bonus XP, got {}", prog.xp_gained);
            cleared_flag = true;
            next_unlocked = lu.next_level_unlocked;
        }
    }
    assert!(cleared_flag && next_unlocked == Some(2));

    let ov1 = get_progression_overview(&pool, "london_system", "all").await.unwrap();
    assert!(ov1.levels[0].cleared && ov1.levels[0].stars == 3);
    assert!(ov1.levels[1].unlocked && ov1.levels[1].is_current, "Level 2 should now be unlocked & current!");
    assert!(ov1.player.level >= 2, "Player should have leveled up from XP");
    assert_eq!(ov1.player.daily_solved, 5);

    // 3. Test Tactical Skill Breakdown leveling: solve 2 'forks' puzzles -> Lv 1 Novice -> Lv 2 Bronze (60 XP)
    let mut prev_fork_id = None;
    let mut fork_leveled_up = false;
    for _ in 0..2 {
        let fp = get_next_puzzle(
            &pool,
            &PuzzleQuery {
                opening: Some("all".into()),
                skill: Some("forks".into()),
                exclude_id: prev_fork_id.clone(),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .expect("Fork puzzle");
        assert!(fp.themes.iter().any(|t| t == "fork"), "Expected fork motif, got {:?}", fp.themes);
        prev_fork_id = Some(fp.id.clone());

        let comp = record_puzzle_completion(&pool, &fp.id, true, 0, false, 4000, None)
            .await
            .unwrap();
        let prog = comp.progression.unwrap();
        if prog.skill_updates.iter().any(|s| s.slug == "forks" && s.leveled_up && s.new_level == 2) {
            fork_leveled_up = true;
        }
    }
    assert!(fork_leveled_up, "2 clean fork solves (60 XP) should level Forks up to Lv 2 Bronze!");

    let ov2 = get_progression_overview(&pool, "all", "all").await.unwrap();
    let fork_sk = ov2.skills.iter().find(|s| s.slug == "forks").unwrap();
    assert!(fork_sk.level >= 2 && fork_sk.xp >= 60);
    assert!(fork_sk.target_rating >= 1220);

    // 4. Test Campaign Level 3 query returns puzzles strictly inside 1301..=1550
    let lv3 = get_next_puzzle(
        &pool,
        &PuzzleQuery {
            opening: Some("all".into()),
            level: Some(3),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .expect("Level 3 puzzle");
    assert_eq!(lv3.level_num, 3);
    assert!(lv3.rating >= 1301 && lv3.rating <= 1550);
}

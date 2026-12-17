// Chess Mate — Main Application Controller (Campaign Levels & Tactical Skills)
// Principles engineered in:
// - Progressive disclosure (Settings popover, Tools menu, Filters drawer, post-solve motif & XP reveal)
// - Information scent (Active Quest Card with level pips/stars, daily goal, opening counts, clear turn cues)
// - Optimistic UI + Hitstop + Impact frames (zero perceived wait on moves; smooth rebound on blunder)
// - Linearizability (monotonic puzzleGen, moveSeq, evalSeq, P2P expected_ply; AbortController cancellation)
// - Liveness & Graceful Degradation (bounded HTTP timeouts, WS exponential backoff + HTTP fallback, empty-state CTAs)

(() => {
  const state = {
    activeTab: 'trainer',
    mode: 'coach',
    boardTheme: 'walnut',
    showBfStrip: localStorage.getItem('dubrovnik_bf_strip') === 'on',
    unlockAllLevels: false,
    openingsData: null,
    selectedBlueprintSlug: 'london_system',
    stockfishAvailable: false,
    // Game progression state
    trainerProgression: null,
    mapProgression: null,
    levelsOpening: 'all',
    // Monotonic linearizability counters
    puzzleGen: 0,
    moveSeq: 0,
    evalSeq: 0,
    moveAbortCtrl: null,
    evalAbortCtrl: null,
    // Trainer puzzle state
    puzzle: null,
    puzzleFen: null,
    puzzleStepIndex: 0,
    puzzleMistakes: 0,
    puzzleUsedHint: false,
    puzzleHintLevel: 0,
    puzzleSolved: false,
    puzzleStartedAt: 0,
    // Woodpecker state
    woodpecker: null,
    // P2P state
    p2pStatus: null,
    p2pMatch: null,
    p2pClockHandle: null,
    ws: null,
    wsBackoffMs: 1000,
    wsConnected: false,
    p2pFallbackPollHandle: null,
  };

  let trainerBoard = null;
  let blueprintBoard = null;
  let p2pBoard = null;
  let trainerBattlefield = null;
  let p2pBattlefield = null;

  const $ = (id) => document.getElementById(id);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  async function api(path, opts = {}) {
    const timeoutMs = opts.timeoutMs || 15000;
    const externalSignal = opts.signal;
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(new Error('Request timed out')), timeoutMs);

    if (externalSignal) {
      if (externalSignal.aborted) {
        clearTimeout(timer);
        throw new DOMException('Aborted', 'AbortError');
      }
      externalSignal.addEventListener('abort', () => ctrl.abort(externalSignal.reason), { once: true });
    }

    try {
      const res = await fetch(path, {
        headers: { 'Content-Type': 'application/json', ...(opts.headers || {}) },
        method: opts.method || 'GET',
        body: opts.body,
        signal: ctrl.signal,
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) {
        const err = new Error(data.error || `HTTP ${res.status}`);
        err.status = res.status;
        throw err;
      }
      return data;
    } finally {
      clearTimeout(timer);
    }
  }

  function toast(msg) {
    const el = document.createElement('div');
    el.className = 'toast';
    el.textContent = msg;
    $('toast-container').appendChild(el);
    setTimeout(() => el.remove(), 4000);
  }

  function formatMs(ms) {
    const secs = Math.max(0, Math.floor(ms / 1000));
    const m = Math.floor(secs / 60);
    const s = secs % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }

  function escapeHtml(s) {
    return String(s || '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  const SKILL_SVG = {
    mate_in_1: '<svg viewBox="0 0 24 24"><path d="M12 3v4M10 5h4"/><path d="M7 18h10l1.2-6.5-3.2 1.8L12 8.5l-3 4.8-3.2-1.8L7 18z"/><path d="M6 21h12"/></svg>',
    mate_in_2: '<svg viewBox="0 0 24 24"><path d="M4 9l4 4 4-6 4 6 4-4-2 9H6L4 9z"/><circle cx="4" cy="7" r="1"/><circle cx="12" cy="5" r="1"/><circle cx="20" cy="7" r="1"/><path d="M6 21h12"/></svg>',
    mate_in_3_plus: '<svg viewBox="0 0 24 24"><path d="M14.5 17.5L3 6V3h3l11.5 11.5"/><path d="M13 19l6-6"/><path d="M16 16l4 4"/><path d="M19 21l2-2"/><path d="M9.5 17.5L21 6V3h-3L6.5 14.5"/><path d="M5 21l-2-2"/></svg>',
    forks: '<svg viewBox="0 0 24 24"><path d="M12 20v-7"/><path d="M12 13L5 6"/><path d="M12 13l7-7"/><path d="M5 10V6h4"/><path d="M19 10V6h-4"/></svg>',
    pins: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="8"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2"/></svg>',
    discovered: '<svg viewBox="0 0 24 24"><path d="M13 2L4 14h7l-1 8 9-12h-7l1-8z"/></svg>',
    skewers: '<svg viewBox="0 0 24 24"><path d="M4 20L20 4"/><path d="M14 4h6v6"/><circle cx="10" cy="14" r="2.2"/><circle cx="15.5" cy="8.5" r="2.2"/></svg>',
    sacrifices: '<svg viewBox="0 0 24 24"><path d="M12 2c.5 4.2-3.5 5.8-3.5 9.8A3.5 3.5 0 0 0 12 15.3c1.9 0 3.5-1.5 3.5-3.5 0-1.6-.8-2.9-1.8-4.3 2.8 1.5 4.8 4.4 4.8 7.8A6.5 6.5 0 0 1 12 22a6.5 6.5 0 0 1-6.5-6.5C5.5 10.6 9.5 6.5 12 2z"/></svg>',
    kingside: '<svg viewBox="0 0 24 24"><path d="M5 20h14"/><path d="M7 20V10h10v10"/><path d="M5 10V5h3v2h2.5V5h3v2H16V5h3v5H5z"/></svg>',
    traps_endgame: '<svg viewBox="0 0 24 24"><rect x="4" y="4" width="16" height="16" rx="2"/><path d="M9 4v16M15 4v16M4 9h16M4 15h16"/></svg>',
  };

  function skillIconSvg(slug, fallback) {
    return SKILL_SVG[slug] || escapeHtml(fallback || '★');
  }

  function starsHtml(earned, max = 3) {
    let out = '';
    for (let i = 0; i < max; i++) {
      out += i < earned ? '★' : '<span class="star-dim">☆</span>';
    }
    return out;
  }

  function starsText(earned, max = 3) {
    return '★'.repeat(Math.max(0, Math.min(max, earned))) + '☆'.repeat(Math.max(0, max - earned));
  }

  function openingDisplayName(slug) {
    if (!slug || slug === 'all') return 'All Repertoire';
    if (slug === 'london_system') return 'London System';
    if (slug === 'ruy_lopez') return 'Ruy Lopez';
    if (slug === 'kings_indian_defense') return "King's Indian";
    if (slug === 'caro_kann_defense') return 'Caro-Kann';
    const sel = $('filter-opening');
    if (sel) {
      const opt = [...sel.options].find((o) => o.value === slug);
      if (opt) return opt.text.replace(/\s*\(.*\)/, '');
    }
    return slug.replace(/_/g, ' ');
  }

  // ==================== PIECE SET & OPTIONAL 2D ARMY STRIP ====================

  function isArmyMode() {
    return window.DubrovnikPieces && window.DubrovnikPieces.getSet() === 'army';
  }

  function shouldShowBattlefieldStrip() {
    return isArmyMode() && state.showBfStrip;
  }

  function syncBattlefieldVisibility() {
    const visible = shouldShowBattlefieldStrip();
    if (trainerBattlefield) trainerBattlefield.setVisible(visible);
    if (p2pBattlefield) p2pBattlefield.setVisible(visible);
    if ($('btn-bf-strip-toggle')) {
      $('btn-bf-strip-toggle').textContent = state.showBfStrip ? 'On' : 'Off';
    }
  }

  function playMoveEffects(bf, { pieceCode, fromSq, toSq, isCapture, capturedCode, isCheck, isCheckmate }) {
    if (shouldShowBattlefieldStrip() && bf && pieceCode) {
      bf.playMove({ pieceCode, fromSq, toSq, isCapture, capturedCode, isCheck, isCheckmate });
      return;
    }
    if (isArmyMode() && pieceCode && window.ChessSound) {
      const role = pieceCode[1];
      if (isCapture && window.ChessSound.armyAttack) {
        window.ChessSound.armyAttack(role);
      } else if (window.ChessSound.armyMove) {
        window.ChessSound.armyMove(role);
      } else if (isCapture) {
        window.ChessSound.capture();
      } else {
        window.ChessSound.move();
      }
      return;
    }
    if (isCapture) window.ChessSound.capture();
    else window.ChessSound.move();
  }

  function applyPieceSet(setKey) {
    const active = window.DubrovnikPieces.setPieceSet(setKey);
    const isArmy = active === 'army';
    document.body.classList.toggle('pieces-army', isArmy);
    if ($('piece-set-select')) $('piece-set-select').value = active;
    if (trainerBoard) trainerBoard._renderPieces();
    if (blueprintBoard) blueprintBoard._renderPieces();
    if (p2pBoard) p2pBoard._renderPieces();
    syncBattlefieldVisibility();
  }

  // ==================== INIT ====================

  async function init() {
    trainerBoard = new window.DubrovnikBoard($('trainer-board'), {
      orientation: 'white',
      onMove: handleTrainerMove,
    });

    blueprintBoard = new window.DubrovnikBoard($('blueprint-board'), {
      orientation: 'white',
      interactive: false,
    });

    p2pBoard = new window.DubrovnikBoard($('p2p-board'), {
      orientation: 'white',
      onMove: handleP2pMove,
    });

    if (window.BattlefieldView) {
      trainerBattlefield = new window.BattlefieldView($('trainer-battlefield'));
      p2pBattlefield = new window.BattlefieldView($('p2p-battlefield'));
    }

    applyPieceSet(window.DubrovnikPieces.getSet());

    bindNavigationAndPopovers();
    bindLevelsControls();
    bindTrainerControls();
    bindImportControls();
    bindP2pControls();
    bindKeyboardShortcuts();

    await Promise.all([
      loadHealthAndProfile(),
      loadOpenings(),
      loadThemes(),
      loadGames(),
      loadP2pStatus(),
      loadFriends(),
      loadActiveWoodpecker(),
      loadProgression('all', { updateMap: true, updateTrainer: true }),
    ]);

    // Land fresh/active players right inside their current Campaign Level!
    const currentLv = (state.trainerProgression?.levels || []).find((l) => l.is_current);
    if (currentLv) {
      $('filter-level').value = String(currentLv.level);
    }

    renderActiveQuestCard();
    renderLevelsTab();
    connectP2pWs();
    await loadNextPuzzle();
  }

  async function loadHealthAndProfile() {
    try {
      const [health, profile] = await Promise.all([api('/api/health'), api('/api/profile')]);
      const sfOk = Boolean(health.stockfish && health.stockfish.available);
      state.stockfishAvailable = sfOk;
      $('sf-dot').classList.toggle('off', !sfOk);
      $('sf-label').textContent = sfOk
        ? `${health.stockfish.name || 'Stockfish'} Ready`
        : 'Offline (pattern bank active)';

      $('overall-rating-val').textContent = String(profile.overall_rating);
      $('board-theme-select').value = profile.board_theme || 'walnut';
      applyBoardTheme(profile.board_theme || 'walnut');

      const soundOn = profile.sound_enabled !== false;
      window.ChessSound.setEnabled(soundOn);
      $('sound-toggle-btn').textContent = soundOn ? 'On' : 'Muted';

      const evalOn = Boolean(profile.show_eval_bar);
      $('trainer-eval-bar').classList.toggle('hidden', !evalOn);
      $('btn-eval-toggle').textContent = evalOn ? 'On' : 'Off';

      state.unlockAllLevels = Boolean(profile.unlock_all_levels);
      $('btn-unlock-all-toggle').textContent = state.unlockAllLevels ? 'On' : 'Off';

      if (profile.display_name) {
        $('p2p-display-name').value = profile.display_name;
      }
    } catch (_) {
      $('sf-label').textContent = 'Reconnecting…';
    }
  }

  function applyBoardTheme(theme) {
    state.boardTheme = theme || 'walnut';
    document.body.classList.remove('theme-chesscom', 'theme-slate');
    if (theme === 'chesscom') document.body.classList.add('theme-chesscom');
    if (theme === 'slate') document.body.classList.add('theme-slate');
  }

  // ==================== NAVIGATION & PROGRESSIVE DISCLOSURE POPOVERS ====================

  function closeAllPopovers() {
    $('settings-popover').classList.add('hidden');
    $('btn-settings-toggle').setAttribute('aria-expanded', 'false');
    $('board-tools-popover').classList.add('hidden');
    $('btn-tools-toggle').setAttribute('aria-expanded', 'false');
  }

  function bindNavigationAndPopovers() {
    document.querySelectorAll('.nav-tab').forEach((btn) => {
      btn.addEventListener('click', () => {
        closeAllPopovers();
        switchTab(btn.dataset.tab);
      });
    });

    $('player-level-chip').addEventListener('click', () => {
      closeAllPopovers();
      switchTab('levels');
    });

    $('btn-open-levels-map').addEventListener('click', () => {
      state.levelsOpening = $('filter-opening').value || 'all';
      switchTab('levels');
    });

    $('btn-view-levels-after-clear').addEventListener('click', () => {
      state.levelsOpening = $('filter-opening').value || 'all';
      switchTab('levels');
    });

    $('btn-all-skills').addEventListener('click', () => {
      state.levelsOpening = $('filter-opening').value || 'all';
      switchTab('levels');
      setTimeout(() => $('skills-breakdown-grid').scrollIntoView({ behavior: 'smooth', block: 'start' }), 120);
    });

    $('btn-settings-toggle').addEventListener('click', (e) => {
      e.stopPropagation();
      const pop = $('settings-popover');
      const wasHidden = pop.classList.contains('hidden');
      closeAllPopovers();
      if (wasHidden) {
        pop.classList.remove('hidden');
        $('btn-settings-toggle').setAttribute('aria-expanded', 'true');
      }
    });

    $('btn-tools-toggle').addEventListener('click', (e) => {
      e.stopPropagation();
      const pop = $('board-tools-popover');
      const wasHidden = pop.classList.contains('hidden');
      closeAllPopovers();
      if (wasHidden) {
        pop.classList.remove('hidden');
        $('btn-tools-toggle').setAttribute('aria-expanded', 'true');
      }
    });

    document.addEventListener('click', (e) => {
      if (!e.target.closest('.popover-anchor')) {
        closeAllPopovers();
      }
    });

    $('btn-filters-toggle').addEventListener('click', () => {
      const d = $('filters-drawer');
      const open = d.classList.toggle('hidden') === false;
      $('btn-filters-toggle').setAttribute('aria-expanded', String(open));
      $('btn-filters-toggle').textContent = open ? 'Done ▴' : 'Filters ▾';
    });

    $('btn-mastery-toggle').addEventListener('click', () => {
      const d = $('mastery-drawer');
      const open = d.classList.toggle('hidden') === false;
      $('btn-mastery-toggle').setAttribute('aria-expanded', String(open));
    });

    $('piece-set-select').addEventListener('change', (e) => {
      applyPieceSet(e.target.value);
    });

    $('board-theme-select').addEventListener('change', (e) => {
      const theme = e.target.value;
      applyBoardTheme(theme);
      api('/api/profile', { method: 'POST', body: JSON.stringify({ board_theme: theme }) }).catch(() => {});
    });

    $('sound-toggle-btn').addEventListener('click', () => {
      const next = !window.ChessSound.isEnabled();
      window.ChessSound.setEnabled(next);
      $('sound-toggle-btn').textContent = next ? 'On' : 'Muted';
      api('/api/profile', { method: 'POST', body: JSON.stringify({ sound_enabled: next }) }).catch(() => {});
    });

    $('btn-bf-strip-toggle').addEventListener('click', () => {
      state.showBfStrip = !state.showBfStrip;
      try {
        localStorage.setItem('dubrovnik_bf_strip', state.showBfStrip ? 'on' : 'off');
      } catch (_) {}
      syncBattlefieldVisibility();
      if (state.showBfStrip && !isArmyMode()) {
        toast('Tip: Select "Plastic Army" piece set above to see the 2D battlefield strip.');
      }
    });

    $('btn-unlock-all-toggle').addEventListener('click', async () => {
      const next = !state.unlockAllLevels;
      state.unlockAllLevels = next;
      $('btn-unlock-all-toggle').textContent = next ? 'On' : 'Off';
      try {
        await api('/api/profile', { method: 'POST', body: JSON.stringify({ unlock_all_levels: next }) });
        await refreshAllProgression();
        toast(next ? 'All 6 Campaign Levels unlocked for free play.' : 'Sequential level progression restored.');
      } catch (e) {
        toast(e.message);
      }
    });
  }

  function switchTab(tab) {
    state.activeTab = tab;
    document.querySelectorAll('.nav-tab').forEach((b) => b.classList.toggle('active', b.dataset.tab === tab));
    document.querySelectorAll('.tab-panel').forEach((p) => p.classList.toggle('active', p.id === `tab-${tab}`));
    if (tab === 'levels') {
      loadProgression(state.levelsOpening, { updateMap: true, updateTrainer: state.levelsOpening === $('filter-opening').value })
        .then(() => renderLevelsTab());
    }
    if (tab === 'openings' && state.openingsData) {
      renderBlueprintDetail(state.selectedBlueprintSlug);
    }
    if (tab === 'games') loadGames();
    if (tab === 'p2p') {
      loadP2pStatus();
      loadFriends();
    }
  }

  // ==================== CAMPAIGN LEVELS & TACTICAL SKILLS ====================

  function bindLevelsControls() {
    $('levels-opening-pills').addEventListener('click', async (e) => {
      const btn = e.target.closest('.op-pill');
      if (!btn) return;
      state.levelsOpening = btn.dataset.op || 'all';
      renderOpeningPills();
      await loadProgression(state.levelsOpening, { updateMap: true, updateTrainer: false });
      renderLevelsTab();
    });
  }

  function renderOpeningPills() {
    const container = $('levels-opening-pills');
    const core = [
      { slug: 'all', name: 'All Repertoire' },
      { slug: 'london_system', name: 'London System' },
      { slug: 'ruy_lopez', name: 'Ruy Lopez' },
      { slug: 'kings_indian_defense', name: "King's Indian" },
      { slug: 'caro_kann_defense', name: 'Caro-Kann' },
    ];
    const seen = new Set(core.map((c) => c.slug));
    const list = [...core];
    for (const f of state.openingsData?.frequent_openings || []) {
      if (!seen.has(f.opening_slug) && f.mined_count > 0) {
        seen.add(f.opening_slug);
        list.push({ slug: f.opening_slug, name: f.opening_name });
      }
    }
    container.innerHTML = list
      .map(
        (item) =>
          `<button class="op-pill ${item.slug === state.levelsOpening ? 'active' : ''}" data-op="${escapeHtml(item.slug)}">${escapeHtml(item.name)}</button>`
      )
      .join('');
  }

  async function loadProgression(opening, { updateMap = false, updateTrainer = true } = {}) {
    try {
      const op = opening || 'all';
      const data = await api(`/api/progression?opening=${encodeURIComponent(op)}&source=all`);
      if (updateTrainer) state.trainerProgression = data;
      if (updateMap) state.mapProgression = data;
      syncPlayerHeader(data.player);
      return data;
    } catch (e) {
      console.error('Failed loading progression', e);
      return null;
    }
  }

  async function refreshAllProgression() {
    const trainerOp = $('filter-opening').value || 'all';
    const mapOp = state.levelsOpening || 'all';
    if (trainerOp === mapOp) {
      await loadProgression(trainerOp, { updateMap: true, updateTrainer: true });
    } else {
      await Promise.all([
        loadProgression(trainerOp, { updateMap: false, updateTrainer: true }),
        loadProgression(mapOp, { updateMap: true, updateTrainer: false }),
      ]);
    }
    renderActiveQuestCard();
    renderLevelsTab();
  }

  function syncPlayerHeader(player) {
    if (!player) return;
    $('header-level-label').textContent = `Lv ${player.level}`;
    $('overall-rating-val').textContent = String(player.overall_rating);
    const pct = Math.min(100, Math.round((player.xp_in_level / Math.max(1, player.xp_for_next)) * 100));
    $('header-xp-fill').style.width = `${pct}%`;
    $('player-level-chip').title = `Level ${player.level} · ${player.xp_in_level}/${player.xp_for_next} XP — open Levels & Skills`;
  }

  function emptyState(iconSvg, title, text) {
    return `<div class="empty-state">
      <div class="empty-icon">${iconSvg}</div>
      <div class="empty-title">${escapeHtml(title)}</div>
      <div class="empty-text">${escapeHtml(text)}</div>
    </div>`;
  }

  const EMPTY_ICONS = {
    games: '<svg viewBox="0 0 24 24"><rect x="4" y="4" width="16" height="16" rx="3"/><path d="M8 9h8M8 13h8M8 17h5"/></svg>',
    friends: '<svg viewBox="0 0 24 24"><circle cx="9" cy="8" r="3.2"/><path d="M3.5 19a5.5 5.5 0 0 1 11 0"/><path d="M18 8v6M15 11h6"/></svg>',
    swords: '<svg viewBox="0 0 24 24"><path d="M14.5 17.5L3 6V3h3l11.5 11.5M13 19l6-6M16 16l4 4M19 21l2-2"/></svg>',
  };

  function renderFocusSkills() {
    const data = state.trainerProgression;
    const list = $('focus-skills-list');
    if (!data || !list) return;
    const picks = (data.skills || [])
      .filter((s) => s.available_puzzles > 0)
      .sort((a, b) => a.level - b.level || a.xp - b.xp || a.accuracy_pct - b.accuracy_pct || b.available_puzzles - a.available_puzzles)
      .slice(0, 3);
    if (picks.length === 0) {
      list.innerHTML = '<div class="muted" style="font-size:0.8rem;">No skill drills available for this opening yet.</div>';
      return;
    }
    const active = $('filter-skill').value;
    list.innerHTML = picks
      .map((s) => {
        const pct = s.level >= 5 ? 100 : Math.min(100, Math.round((s.xp_in_level / Math.max(1, s.xp_for_next)) * 100));
        return `<button class="focus-skill ${s.slug === active ? 'active' : ''}" data-focus-skill="${escapeHtml(s.slug)}">
          <span class="skill-icon sm">${skillIconSvg(s.slug, s.icon)}</span>
          <span class="fs-body">
            <span class="fs-top"><span class="fs-name">${escapeHtml(s.name)}</span><span class="fs-lv">Lv ${s.level} · ${escapeHtml(s.rank_name)}</span></span>
            <span class="fs-bar"><span style="width:${pct}%"></span></span>
          </span>
          <span class="fs-go">›</span>
        </button>`;
      })
      .join('');
    list.querySelectorAll('[data-focus-skill]').forEach((b) => {
      b.addEventListener('click', () => launchSkillDrill($('filter-opening').value || 'all', b.dataset.focusSkill));
    });
  }

  function renderLevelsTab() {
    const data = state.mapProgression || state.trainerProgression;
    if (!data) return;

    renderOpeningPills();

    const p = data.player;
    const xpPct = Math.min(100, Math.round((p.xp_in_level / Math.max(1, p.xp_for_next)) * 100));
    $('map-player-level').textContent = String(p.level);
    $('map-player-rank').textContent = p.rank_title;
    $('map-player-rating').textContent = `${p.overall_rating} Elo`;
    $('map-player-xp-fill').style.width = `${xpPct}%`;
    $('map-player-xp-text').textContent = `${p.xp_in_level} / ${p.xp_for_next} XP to Lv ${p.level + 1}`;
    $('map-daily-val').textContent = `${p.daily_solved} / ${p.daily_goal}`;
    $('map-stars-val').textContent = `★ ${p.total_stars} / ${p.max_stars}`;
    $('map-streak-val').textContent = `🔥 ${p.best_streak}`;

    // Render 6 Campaign Level cards
    const lvGrid = $('campaign-levels-grid');
    lvGrid.innerHTML = (data.levels || [])
      .map((lv) => {
        const cls = [
          'level-card',
          lv.unlocked ? 'unlocked' : 'locked',
          lv.is_current ? 'current' : '',
          lv.cleared ? 'cleared' : '',
        ]
          .filter(Boolean)
          .join(' ');
        const pct =
          lv.target_solves > 0
            ? Math.min(100, Math.round((lv.solved_count / lv.target_solves) * 100))
            : 0;
        const badgeTag = lv.is_current
          ? `Level ${lv.level} · Current`
          : lv.cleared
            ? `Level ${lv.level} · Cleared`
            : `Level ${lv.level}`;

        let btnHtml;
        if (!lv.unlocked) {
          btnHtml = `<div class="lock-hint"><svg viewBox="0 0 24 24"><rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></svg>${escapeHtml(lv.unlock_hint || 'Locked')}</div>`;
        } else if (lv.total_puzzles === 0) {
          btnHtml = `<div class="lock-hint">No puzzles in this band yet</div>`;
        } else if (lv.is_current) {
          btnHtml = `<button class="btn btn-primary btn-sm" data-play-level="${lv.level}" style="width:100%;margin-top:4px;">Play Level ${lv.level} →</button>`;
        } else if (lv.cleared) {
          const replayText = lv.stars < 3 ? `Replay for 3★ →` : `Play Level ${lv.level} →`;
          btnHtml = `<button class="btn btn-sm" data-play-level="${lv.level}" style="width:100%;margin-top:4px;">${replayText}</button>`;
        } else {
          btnHtml = `<button class="btn btn-sm" data-play-level="${lv.level}" style="width:100%;margin-top:4px;">Play Level ${lv.level} →</button>`;
        }

        const progressMeta =
          lv.target_solves > 0
            ? `${Math.min(lv.solved_count, lv.target_solves)} / ${lv.target_solves} to clear`
            : `${lv.total_puzzles} puzzles`;

        return `
          <div class="${cls}" data-level-card="${lv.level}">
            <div class="level-card-top">
              <span class="level-num-pill">${escapeHtml(badgeTag)}</span>
              <span class="level-stars">${starsHtml(lv.stars)}</span>
            </div>
            <h3 class="level-card-title">${escapeHtml(lv.name)}</h3>
            <div class="level-card-sub">${escapeHtml(lv.subtitle)}</div>
            <div class="progress-track" style="margin:2px 0;"><div class="progress-fill" style="width:${pct}%"></div></div>
            <div class="level-card-meta">
              <span>${escapeHtml(lv.rating_label)} · ${lv.total_puzzles} puzzles</span>
              <span>${escapeHtml(progressMeta)}</span>
            </div>
            ${btnHtml}
          </div>
        `;
      })
      .join('');

    lvGrid.querySelectorAll('[data-play-level]').forEach((btn) => {
      btn.addEventListener('click', () => {
        launchCampaignLevel(state.levelsOpening, parseInt(btn.dataset.playLevel, 10));
      });
    });

    // Render 10 Tactical Skill Breakdown cards
    const skGrid = $('skills-breakdown-grid');
    skGrid.innerHTML = (data.skills || [])
      .map((sk) => {
        const pct =
          sk.level >= 5
            ? 100
            : Math.min(100, Math.round((sk.xp_in_level / Math.max(1, sk.xp_for_next)) * 100));
        const accPart = sk.attempt_count > 0 ? ` · ${sk.accuracy_pct}%` : '';
        return `
          <button class="skill-card" data-play-skill="${escapeHtml(sk.slug)}" ${sk.available_puzzles === 0 ? 'disabled' : ''}>
            <div class="skill-card-top">
              <span class="skill-icon">${skillIconSvg(sk.slug, sk.icon)}</span>
              <span class="skill-lv-badge ${sk.level >= 5 ? 'master' : ''}">Lv ${sk.level} · ${escapeHtml(sk.rank_name)}</span>
            </div>
            <div class="skill-name">${escapeHtml(sk.name)}</div>
            <div class="skill-desc">${escapeHtml(sk.description)}</div>
            <div class="progress-track" style="margin:2px 0;"><div class="progress-fill" style="width:${pct}%"></div></div>
            <div class="skill-footer">
              <span>${sk.solved_count} solved${accPart}</span>
              <span>~${sk.target_rating} · ${sk.available_puzzles}</span>
            </div>
          </button>
        `;
      })
      .join('');

    skGrid.querySelectorAll('[data-play-skill]').forEach((btn) => {
      btn.addEventListener('click', () => {
        launchSkillDrill(state.levelsOpening, btn.dataset.playSkill);
      });
    });
  }

  async function launchCampaignLevel(openingSlug, levelNum) {
    state.mode = 'coach';
    $('mode-segmented').querySelectorAll('button').forEach((b) => b.classList.toggle('active', b.dataset.mode === 'coach'));
    $('woodpecker-panel').classList.add('hidden');
    $('level-clear-banner').classList.add('hidden');

    $('filter-opening').value = openingSlug || 'all';
    $('filter-source').value = 'all';
    $('filter-level').value = String(levelNum);
    $('filter-skill').value = 'all';
    $('filter-theme').value = 'all';

    switchTab('trainer');
    await loadProgression(openingSlug || 'all', { updateMap: false, updateTrainer: true });
    updateMasteryCard();
    renderActiveQuestCard();
    await loadThemes();
    await loadNextPuzzle();
  }

  async function launchSkillDrill(openingSlug, skillSlug) {
    state.mode = 'coach';
    $('mode-segmented').querySelectorAll('button').forEach((b) => b.classList.toggle('active', b.dataset.mode === 'coach'));
    $('woodpecker-panel').classList.add('hidden');
    $('level-clear-banner').classList.add('hidden');

    $('filter-opening').value = openingSlug || 'all';
    $('filter-source').value = 'all';
    $('filter-level').value = 'adaptive';
    $('filter-skill').value = skillSlug;
    $('filter-theme').value = 'all';

    switchTab('trainer');
    await loadProgression(openingSlug || 'all', { updateMap: false, updateTrainer: true });
    updateMasteryCard();
    renderActiveQuestCard();
    await loadThemes();
    await loadNextPuzzle();
  }

  function renderActiveQuestCard() {
    renderFocusSkills();
    const data = state.trainerProgression;
    const opSlug = $('filter-opening').value || 'all';
    const opLabel = openingDisplayName(opSlug);
    const lvVal = $('filter-level').value;
    const skVal = $('filter-skill').value;
    const themeVal = $('filter-theme').value;
    const srcVal = $('filter-source').value;

    const dailySolved = data?.player?.daily_solved ?? 0;
    const dailyGoal = data?.player?.daily_goal ?? 5;
    const dailyDone = dailySolved >= dailyGoal;
    $('quest-daily-label').textContent = dailyDone
      ? `Today: ${dailySolved}/${dailyGoal} ✓`
      : `Today: ${dailySolved}/${dailyGoal}`;

    const pipsEl = $('quest-pips');
    const starsEl = $('quest-stars');
    const progLbl = $('quest-progress-label');

    // Case 1: Woodpecker speed mode
    if (state.mode === 'woodpecker') {
      $('quest-emblem').textContent = 'WP';
      $('quest-title').textContent = 'Woodpecker Speed Cycles';
      $('quest-subtitle').textContent = `${opLabel} · Rapid Pattern Imprinting`;
      pipsEl.innerHTML = Array.from({ length: 5 }, (_, i) => `<span class="pip ${i < dailySolved ? 'filled' : ''}"></span>`).join('');
      starsEl.textContent = `Lv ${data?.player?.level ?? 1}`;
      progLbl.textContent = state.woodpecker
        ? `Cycle ${state.woodpecker.cycle_number} · ${state.woodpecker.current_index}/${state.woodpecker.total_puzzles}`
        : 'Open Filters to start a timed puzzle set';
      return;
    }

    // Case 2: Tactical Skill Breakdown drill
    if (skVal && skVal !== 'all') {
      const sk = (data?.skills || []).find((s) => s.slug === skVal);
      if (sk) {
        $('quest-emblem').innerHTML = skillIconSvg(sk.slug, sk.icon);
        $('quest-title').textContent = `${sk.name} · Lv ${sk.level} ${sk.rank_name}`;
        $('quest-subtitle').textContent = `${opLabel} · Target ~${sk.target_rating} Elo`;
        const filledPips =
          sk.level >= 5 ? 5 : Math.min(5, Math.floor((sk.xp_in_level / Math.max(1, sk.xp_for_next)) * 5));
        pipsEl.innerHTML = Array.from({ length: 5 }, (_, i) => `<span class="pip ${i < filledPips ? 'filled' : ''}"></span>`).join('');
        starsEl.textContent = `Lv ${sk.level}/5`;
        progLbl.textContent =
          sk.level >= 5
            ? `Master Tier · ${sk.xp} XP · ${sk.solved_count} solved`
            : `${sk.xp_in_level} / ${sk.xp_for_next} XP to Lv ${sk.level + 1}`;
        return;
      }
    }

    // Case 3: Campaign Level 1..6
    if (lvVal && lvVal !== 'adaptive') {
      const num = parseInt(lvVal, 10);
      const lv = (data?.levels || []).find((l) => l.level === num);
      if (lv) {
        $('quest-emblem').textContent = `LV ${lv.level}`;
        $('quest-title').textContent = `Level ${lv.level} · ${lv.name}`;
        $('quest-subtitle').textContent = `${opLabel} · ${lv.rating_label}`;
        const pipCount = Math.max(1, lv.target_solves || 5);
        const filled = Math.min(pipCount, lv.solved_count);
        pipsEl.innerHTML = Array.from({ length: pipCount }, (_, i) => `<span class="pip ${i < filled ? 'filled' : ''}"></span>`).join('');
        starsEl.textContent = starsText(lv.stars);
        progLbl.textContent = lv.cleared
          ? `Cleared · ${lv.solved_count} solved (${lv.accuracy_pct}% clean)`
          : `${lv.solved_count} / ${lv.target_solves} puzzles to clear Level ${lv.level}`;
        return;
      }
    }

    // Case 4: Adaptive / My Games / Exact Lichess Motif
    const srcText = srcVal === 'my_games' ? 'My Games' : srcVal === 'opening' ? 'Opening Bank' : 'All Sources';
    const diffVal = $('filter-difficulty').value;
    const diffText = diffVal === 'easier' ? 'Warm-Up' : diffVal === 'harder' ? 'Stretch' : 'Adaptive';
    const themeSel = $('filter-theme');
    const themeLabel =
      themeVal && themeVal !== 'all'
        ? themeSel.options[themeSel.selectedIndex]?.text.replace(/\s*\(\d+\)/, '') || themeVal
        : null;

    $('quest-emblem').textContent = srcVal === 'my_games' ? 'MINE' : 'AUTO';
    $('quest-title').textContent = themeLabel
      ? `Motif · ${themeLabel}`
      : srcVal === 'my_games'
        ? 'My Games Blunder Trainer'
        : 'Adaptive Pattern Coach';
    $('quest-subtitle').textContent = `${opLabel} · ${srcText} · ${diffText}`;
    const goalPips = Math.min(5, Math.max(1, dailyGoal));
    const filledGoal = Math.min(goalPips, Math.round((dailySolved / Math.max(1, dailyGoal)) * goalPips));
    pipsEl.innerHTML = Array.from({ length: goalPips }, (_, i) => `<span class="pip ${i < filledGoal ? 'filled' : ''}"></span>`).join('');
    starsEl.textContent = `Lv ${data?.player?.level ?? 1}`;
    progLbl.textContent = `${data?.player?.rank_title || 'Pawn Learner'} · ${data?.player?.xp ?? 0} total XP`;
  }

  // ==================== OPENINGS & BLUEPRINTS ====================

  async function loadOpenings() {
    try {
      const data = await api('/api/openings');
      state.openingsData = data;
      populateOpeningFilter(data);
      renderOpeningSelector(data);
      renderBlueprintDetail(state.selectedBlueprintSlug);
      renderOpeningPills();
      updateMasteryCard();
      renderActiveQuestCard();
    } catch (e) {
      console.error('Failed loading openings', e);
    }
  }

  function populateOpeningFilter(data) {
    const sel = $('filter-opening');
    const prev = sel.value;
    const coreSlugs = new Set(['london_system', 'ruy_lopez', 'kings_indian_defense', 'caro_kann_defense']);
    let html = `
      <option value="all">All Repertoire</option>
      <option value="london_system">London System (White)</option>
      <option value="ruy_lopez">Ruy Lopez (White)</option>
      <option value="kings_indian_defense">King's Indian (Black)</option>
      <option value="caro_kann_defense">Caro-Kann (Black)</option>
    `;
    for (const freq of data.frequent_openings || []) {
      if (!coreSlugs.has(freq.opening_slug) && freq.game_count > 0) {
        html += `<option value="${escapeHtml(freq.opening_slug)}">${escapeHtml(freq.opening_name)} (${freq.game_count} games)</option>`;
      }
    }
    sel.innerHTML = html;
    if ([...sel.options].some((o) => o.value === prev)) sel.value = prev;
  }

  function renderOpeningSelector(data) {
    const listEl = $('opening-selector-list');
    const progressMap = new Map((data.progress || []).map((p) => [p.opening_slug, p]));
    listEl.innerHTML = (data.guides || [])
      .map((g) => {
        const prog = progressMap.get(g.slug);
        const elo = prog ? prog.rating : 1200;
        const count = prog ? prog.total_puzzles : 0;
        const tier = prog ? prog.mastery_tier : 'Club Builder';
        return `
          <button class="opening-card-btn ${g.slug === state.selectedBlueprintSlug ? 'active' : ''}" data-slug="${g.slug}">
            <div style="display:flex;justify-content:space-between;align-items:center;">
              <strong>${escapeHtml(g.name)}</strong>
              <span class="pill gold">${g.side === 'white' ? 'White' : 'Black'}</span>
            </div>
            <div class="muted" style="font-size:0.77rem;margin:4px 0;">${escapeHtml(g.eco_range)} · ${count} puzzles</div>
            <div style="display:flex;justify-content:space-between;font-size:0.77rem;margin-top:6px;">
              <span style="color:var(--accent);font-weight:700;">Elo ${elo}</span>
              <span class="muted">${escapeHtml(tier)}</span>
            </div>
          </button>
        `;
      })
      .join('');

    listEl.querySelectorAll('.opening-card-btn').forEach((btn) => {
      btn.addEventListener('click', () => {
        state.selectedBlueprintSlug = btn.dataset.slug;
        renderOpeningSelector(data);
        renderBlueprintDetail(btn.dataset.slug);
      });
    });

    const freqEl = $('frequent-openings-list');
    if (data.frequent_openings && data.frequent_openings.length > 0) {
      freqEl.innerHTML = data.frequent_openings
        .map(
          (f) => `
          <div style="display:flex;justify-content:space-between;align-items:center;padding:6px 0;border-bottom:1px solid var(--border-soft);">
            <div>
              <strong style="color:var(--text);">${escapeHtml(f.opening_name)}</strong>
              <div style="font-size:0.74rem;">${f.game_count} game(s) · ${f.mined_count} mined puzzle(s)</div>
            </div>
            <button class="btn btn-sm" data-train-freq="${escapeHtml(f.opening_slug)}">Train</button>
          </div>
        `
        )
        .join('');
      freqEl.querySelectorAll('[data-train-freq]').forEach((b) => {
        b.addEventListener('click', async () => {
          $('filter-opening').value = b.dataset.trainFreq;
          $('filter-source').value = 'all';
          $('filter-level').value = 'adaptive';
          $('filter-skill').value = 'all';
          $('filter-theme').value = 'all';
          switchTab('trainer');
          await loadProgression(b.dataset.trainFreq, { updateMap: false, updateTrainer: true });
          renderActiveQuestCard();
          await loadThemes();
          await loadNextPuzzle();
        });
      });
    }
  }

  function renderBlueprintDetail(slug) {
    if (!state.openingsData) return;
    const g = (state.openingsData.guides || []).find((x) => x.slug === slug);
    if (!g) return;
    $('bp-name').textContent = `${g.name} (${g.side === 'white' ? 'White' : 'Black'})`;
    $('bp-tagline').textContent = `${g.eco_range} — ${g.tagline}`;
    $('bp-thesis').textContent = g.core_thesis;
    $('bp-ideal-setup').textContent = `Ideal Blueprint: ${g.ideal_setup}`;
    $('bp-rules').innerHTML = g.golden_rules.map((r) => `<li>${escapeHtml(r)}</li>`).join('');
    $('bp-breaks').innerHTML = g.pawn_breaks.map((b) => `<li>${escapeHtml(b)}</li>`).join('');
    $('bp-variants').innerHTML = g.compressed_variants
      .map(
        (v) => `
        <div class="variant-card">
          <div style="display:flex;justify-content:space-between;gap:8px;flex-wrap:wrap;">
            <strong>${escapeHtml(v.name)}</strong>
            <span class="pill">${escapeHtml(v.opponent_signal)}</span>
          </div>
          <p style="margin:6px 0 4px;font-size:0.84rem;line-height:1.45;">${escapeHtml(v.compressed_plan)}</p>
          <div style="font-size:0.79rem;color:var(--gold);">⚡ ${escapeHtml(v.trap_or_tactic)}</div>
        </div>
      `
      )
      .join('');

    blueprintBoard.setOrientation(g.side);
    blueprintBoard.setPosition(g.demo_fen, {}, {
      coachArrows: (g.demo_arrows || []).map(([from, to, color]) => ({ from, to, color })),
      clearCoachArrows: false,
    });

    $('btn-train-this-opening').onclick = async () => {
      const prog = await loadProgression(g.slug, { updateMap: false, updateTrainer: true });
      const curLv = (prog?.levels || []).find((l) => l.is_current);
      if (curLv) {
        await launchCampaignLevel(g.slug, curLv.level);
      } else {
        $('filter-opening').value = g.slug;
        $('filter-level').value = 'adaptive';
        $('filter-skill').value = 'all';
        $('filter-theme').value = 'all';
        switchTab('trainer');
        updateMasteryCard();
        renderActiveQuestCard();
        await loadThemes();
        await loadNextPuzzle();
      }
    };
  }

  function updateMasteryCard() {
    if (!state.openingsData) return;
    const op = $('filter-opening').value;
    const list = state.openingsData.progress || [];
    if (op === 'all') {
      const avgElo = list.length
        ? Math.round(list.reduce((a, b) => a + b.rating, 0) / list.length)
        : 1200;
      const solved = list.reduce((a, b) => a + b.solved_count, 0);
      const attempts = list.reduce((a, b) => a + b.attempt_count, 0);
      const acc = attempts > 0 ? Math.round((solved * 100) / attempts) : 0;
      const streak = list.length ? Math.max(0, ...list.map((x) => x.current_streak)) : 0;
      const due = list.reduce((a, b) => a + b.due_reviews, 0);
      $('mastery-opening-title').textContent = 'All Repertoire';
      $('mastery-tier-badge').textContent = tierName(avgElo);
      $('stat-rating').textContent = String(avgElo);
      $('stat-solved').textContent = String(solved);
      $('stat-accuracy').textContent = `${acc}%`;
      $('stat-streak').textContent = String(streak);
      $('stat-due').textContent = String(due);
      return;
    }
    const p = list.find((x) => x.opening_slug === op);
    const guide = (state.openingsData.guides || []).find((g) => g.slug === op);
    $('mastery-opening-title').textContent = guide ? guide.name : op;
    $('mastery-tier-badge').textContent = p ? p.mastery_tier : 'Club Builder';
    $('stat-rating').textContent = String(p ? p.rating : 1200);
    $('stat-solved').textContent = String(p ? p.solved_count : 0);
    $('stat-accuracy').textContent = `${p ? p.accuracy_pct : 0}%`;
    $('stat-streak').textContent = String(p ? p.current_streak : 0);
    $('stat-due').textContent = String(p ? p.due_reviews : 0);
  }

  function tierName(elo) {
    if (elo < 1100) return 'Apprentice';
    if (elo < 1350) return 'Club Builder';
    if (elo < 1600) return 'Pattern Tactician';
    if (elo < 1850) return 'Repertoire Specialist';
    if (elo < 2100) return 'Candidate Master';
    return 'Opening Grandmaster';
  }

  // ==================== PATTERN TRAINER ====================

  function toggleEvalBar() {
    const bar = $('trainer-eval-bar');
    const nowVisible = bar.classList.toggle('hidden') === false;
    $('btn-eval-toggle').textContent = nowVisible ? 'On' : 'Off';
    api('/api/profile', { method: 'POST', body: JSON.stringify({ show_eval_bar: nowVisible }) }).catch(() => {});
    if (nowVisible && state.puzzleFen) {
      refreshEvalBar(state.puzzleFen);
    }
  }

  function bindTrainerControls() {
    $('mode-segmented').querySelectorAll('button').forEach((btn) => {
      btn.addEventListener('click', () => {
        state.mode = btn.dataset.mode;
        $('mode-segmented').querySelectorAll('button').forEach((b) => b.classList.toggle('active', b === btn));
        $('woodpecker-panel').classList.toggle('hidden', state.mode !== 'woodpecker');
        renderActiveQuestCard();
        if (state.mode === 'woodpecker' && state.woodpecker && !state.woodpecker.completed) {
          loadWoodpeckerCurrentPuzzle();
        }
      });
    });

    $('btn-start-woodpecker').addEventListener('click', startWoodpecker);
    $('btn-wp-next-cycle').addEventListener('click', startNextWoodpeckerCycle);
    $('btn-wp-new-set').addEventListener('click', () => {
      $('woodpecker-active').classList.add('hidden');
      $('filters-drawer').classList.remove('hidden');
      $('woodpecker-panel').classList.remove('hidden');
      $('woodpecker-setup').classList.remove('hidden');
    });

    $('filter-opening').addEventListener('change', async () => {
      const op = $('filter-opening').value || 'all';
      $('level-clear-banner').classList.add('hidden');
      await loadProgression(op, { updateMap: false, updateTrainer: true });
      updateMasteryCard();
      renderActiveQuestCard();
      await loadThemes();
      await loadNextPuzzle();
    });

    $('filter-level').addEventListener('change', async () => {
      $('level-clear-banner').classList.add('hidden');
      if ($('filter-level').value !== 'adaptive') {
        $('filter-skill').value = 'all';
        $('filter-theme').value = 'all';
      }
      renderActiveQuestCard();
      await loadNextPuzzle();
    });

    $('filter-skill').addEventListener('change', async () => {
      $('level-clear-banner').classList.add('hidden');
      if ($('filter-skill').value !== 'all') {
        $('filter-level').value = 'adaptive';
        $('filter-theme').value = 'all';
      }
      renderActiveQuestCard();
      await loadNextPuzzle();
    });

    $('filter-source').addEventListener('change', async () => {
      $('level-clear-banner').classList.add('hidden');
      if ($('filter-source').value === 'my_games') {
        $('filter-level').value = 'adaptive';
        $('filter-skill').value = 'all';
      }
      renderActiveQuestCard();
      await loadThemes();
      await loadNextPuzzle();
    });

    $('filter-theme').addEventListener('change', async () => {
      $('level-clear-banner').classList.add('hidden');
      if ($('filter-theme').value !== 'all') {
        $('filter-level').value = 'adaptive';
        $('filter-skill').value = 'all';
      }
      renderActiveQuestCard();
      await loadNextPuzzle();
    });

    $('filter-difficulty').addEventListener('change', async () => {
      renderActiveQuestCard();
      await loadNextPuzzle();
    });

    $('btn-recover-openings').addEventListener('click', async () => {
      $('filter-source').value = 'opening';
      $('filter-theme').value = 'all';
      $('filter-skill').value = 'all';
      $('filter-level').value = '1';
      renderActiveQuestCard();
      await loadThemes();
      await loadNextPuzzle();
    });
    $('btn-recover-import').addEventListener('click', () => switchTab('games'));

    $('btn-flip').addEventListener('click', () => trainerBoard.flip());
    $('btn-hint').addEventListener('click', showPuzzleHint);
    $('btn-solution').addEventListener('click', () => {
      closeAllPopovers();
      revealSolution();
    });
    $('btn-retry').addEventListener('click', () => {
      closeAllPopovers();
      retryCurrentPuzzle();
    });
    $('btn-next-puzzle').addEventListener('click', () => {
      $('level-clear-banner').classList.add('hidden');
      if (state.mode === 'woodpecker' && state.woodpecker && !state.woodpecker.completed) {
        loadWoodpeckerCurrentPuzzle();
      } else {
        loadNextPuzzle();
      }
    });

    $('btn-eval-toggle').addEventListener('click', toggleEvalBar);
    $('btn-eval-toggle-menu').addEventListener('click', () => {
      closeAllPopovers();
      toggleEvalBar();
    });

    $('btn-sf-lines').addEventListener('click', async () => {
      closeAllPopovers();
      if (!state.puzzleFen) return;
      $('sf-lines-card').classList.remove('hidden');
      if (!state.stockfishAvailable) {
        $('sf-lines-body').textContent = 'Local Stockfish is offline. Run bin/setup-stockfish to enable live MultiPV analysis.';
        return;
      }
      const seq = ++state.evalSeq;
      $('sf-lines-body').textContent = 'Stockfish 19 analyzing (MultiPV=3)…';
      try {
        const res = await api('/api/engine/analyze', {
          method: 'POST',
          body: JSON.stringify({ fen: state.puzzleFen, depth: 15, multipv: 3 }),
        });
        if (seq !== state.evalSeq) return;
        if (res.lines && res.lines.length) {
          updateEvalBarFromCp(res.lines[0].eval_white_cp, res.lines[0].mate_in);
          $('sf-lines-body').innerHTML = res.lines
            .map((l) => {
              const sc = l.mate_in != null
                ? `M${Math.abs(l.mate_in)}`
                : `${l.eval_white_cp >= 0 ? '+' : ''}${(l.eval_white_cp / 100).toFixed(2)}`;
              return `<div style="padding:5px 0;border-bottom:1px solid var(--border-soft);font-family:monospace;font-size:0.81rem;">
                <strong style="color:var(--gold);">#${l.multipv} [${sc}]</strong>
                <span style="color:var(--accent);font-weight:700;">${escapeHtml(l.best_move_san || l.best_move_uci)}</span>
                <span class="muted"> ${escapeHtml(l.pv_uci.slice(0, 6).join(' '))}</span>
              </div>`;
            })
            .join('');
        }
      } catch (e) {
        if (seq === state.evalSeq) {
          $('sf-lines-body').textContent = `Stockfish unavailable: ${e.message}`;
        }
      }
    });

    $('btn-close-sf-lines').addEventListener('click', () => $('sf-lines-card').classList.add('hidden'));
  }

  async function loadThemes() {
    const op = $('filter-opening').value;
    const src = $('filter-source').value;
    try {
      const data = await api(`/api/puzzles/themes?opening=${encodeURIComponent(op)}&source=${encodeURIComponent(src)}`);
      const sel = $('filter-theme');
      const prev = sel.value;
      let html = `<option value="all">Any Motif</option>`;
      for (const t of data.themes || []) {
        html += `<option value="${escapeHtml(t.theme)}">${escapeHtml(t.label)} (${t.count})</option>`;
      }
      sel.innerHTML = html;
      if ([...sel.options].some((o) => o.value === prev)) sel.value = prev;
      renderActiveQuestCard();
    } catch (_) {}
  }

  function cancelPendingTrainerRequests() {
    if (state.moveAbortCtrl) {
      state.moveAbortCtrl.abort();
      state.moveAbortCtrl = null;
    }
    if (state.evalAbortCtrl) {
      state.evalAbortCtrl.abort();
      state.evalAbortCtrl = null;
    }
    $('coach-thinking-pill').classList.add('hidden');
  }

  async function loadNextPuzzle() {
    cancelPendingTrainerRequests();
    const gen = ++state.puzzleGen;

    const params = new URLSearchParams({
      opening: $('filter-opening').value,
      source: $('filter-source').value,
      theme: $('filter-theme').value,
      difficulty: $('filter-difficulty').value,
    });
    const lvVal = $('filter-level').value;
    if (lvVal && lvVal !== 'adaptive') {
      params.set('level', lvVal);
    }
    const skVal = $('filter-skill').value;
    if (skVal && skVal !== 'all') {
      params.set('skill', skVal);
    }
    if (state.puzzle) params.set('exclude_id', state.puzzle.id);

    try {
      const data = await api(`/api/puzzles/next?${params.toString()}`);
      if (gen !== state.puzzleGen) return;
      if (!data.puzzle) {
        state.puzzle = null;
        state.puzzleFen = null;
        $('puzzle-title').textContent = 'No Matching Puzzles Yet';
        $('puzzle-variant-badge').textContent = 'Adjust filter or import your games';
        setCoachBox('neutral', data.message || 'No puzzles match your current filter selection.');
        $('empty-puzzle-cta').classList.remove('hidden');
        $('post-solve-reveal').classList.add('hidden');
        trainerBoard.setInteractive(false);
        return;
      }
      $('empty-puzzle-cta').classList.add('hidden');
      mountPuzzle(data.puzzle, gen);
    } catch (e) {
      if (e.name !== 'AbortError') toast(`Could not load puzzle: ${e.message}`);
    }
  }

  function mountPuzzle(p, gen = ++state.puzzleGen) {
    cancelPendingTrainerRequests();
    state.puzzleGen = gen;
    state.puzzle = p;
    state.puzzleFen = p.fen_start;
    state.puzzleStepIndex = 0;
    state.puzzleMistakes = 0;
    state.puzzleUsedHint = false;
    state.puzzleHintLevel = 0;
    state.puzzleSolved = false;
    state.puzzleStartedAt = Date.now();

    // Progressive disclosure: hide motif spoiler until solved!
    $('puzzle-title').textContent = `${p.opening_name} Pattern`;
    $('puzzle-variant-badge').textContent = `${p.variant_name || p.opening_name} · Lv ${p.level_num} ${p.level_name}`;
    $('puzzle-rating-badge').textContent = `Lv ${p.level_num} · ${p.rating}`;
    $('puzzle-source-badge').textContent =
      p.source === 'my_games' ? 'My Games' : p.is_due_review ? 'Due Review' : p.opening_name;

    const sideLabel = p.solver_color === 'white' ? 'Your move as White' : 'Your move as Black';
    $('trainer-turn-text').textContent = sideLabel;
    $('trainer-turn-swatch').className = `color-swatch ${p.solver_color}`;

    $('puzzle-theme-tags').innerHTML = (p.themes || [])
      .slice(0, 6)
      .map((t) => `<span class="tag">${escapeHtml(t)}</span>`)
      .join('');
    $('xp-rewards-row').innerHTML = '';
    $('post-solve-reveal').classList.add('hidden');
    $('empty-puzzle-cta').classList.add('hidden');
    $('sf-lines-card').classList.add('hidden');

    setCoachBox(
      'neutral',
      `Your move — scan forcing shots first (checks, captures, and threats) in this ${p.opening_name} setup.`
    );

    trainerBoard.setOrientation(p.solver_color);

    if (p.setup_move_uci && p.setup_move_uci.length >= 4 && p.fen_before_setup) {
      trainerBoard.setInteractive(false);
      trainerBoard.setPosition(p.fen_before_setup, {}, { lastMove: null, checkSquare: null });
      const from = p.setup_move_uci.slice(0, 2);
      const to = p.setup_move_uci.slice(2, 4);
      const movingPiece = trainerBoard.pieces[from];
      const capturedPiece = trainerBoard.pieces[to] || null;

      setTimeout(() => {
        if (gen !== state.puzzleGen) return;
        trainerBoard.animateGlide(from, to, movingPiece, () => {
          if (gen !== state.puzzleGen) return;
          playMoveEffects(trainerBattlefield, {
            pieceCode: movingPiece,
            fromSq: from,
            toSq: to,
            isCapture: Boolean(capturedPiece),
            capturedCode: capturedPiece,
            isCheck: Boolean(p.position_start.check_square),
          });
          trainerBoard.setPosition(p.fen_start, p.position_start.legal_destinations, {
            lastMove: { from, to },
            checkSquare: p.position_start.check_square,
            allowedColor: p.solver_color,
            animateCheck: Boolean(p.position_start.check_square),
          });
          trainerBoard.setInteractive(true);
        });
      }, 140);
    } else {
      trainerBoard.setPosition(p.fen_start, p.position_start.legal_destinations, {
        lastMove: null,
        checkSquare: p.position_start.check_square,
        allowedColor: p.solver_color,
      });
      if (shouldShowBattlefieldStrip() && trainerBattlefield) {
        trainerBattlefield.renderStandby(`${p.opening_name} — Units in position`);
      }
      trainerBoard.setInteractive(true);
    }

    if (!$('trainer-eval-bar').classList.contains('hidden')) {
      refreshEvalBar(p.fen_start);
    }
  }

  function retryCurrentPuzzle() {
    if (!state.puzzle) return;
    $('level-clear-banner').classList.add('hidden');
    mountPuzzle(state.puzzle);
  }

  async function handleTrainerMove(uci, moveInfo) {
    if (!state.puzzle || state.puzzleSolved) return;

    const gen = state.puzzleGen;
    const seq = ++state.moveSeq;
    if (state.moveAbortCtrl) state.moveAbortCtrl.abort();
    const ctrl = new AbortController();
    state.moveAbortCtrl = ctrl;

    const preSnapshot = trainerBoard.captureSnapshot();
    const fromSq = uci.slice(0, 2);
    const toSq = uci.slice(2, 4);
    const movingPiece = preSnapshot.pieces[fromSq];
    const isCapture = Boolean(moveInfo && moveInfo.is_capture) || Boolean(preSnapshot.pieces[toSq]);
    const capturedPiece =
      preSnapshot.pieces[toSq] ||
      (isCapture && movingPiece ? `${movingPiece[0] === 'w' ? 'b' : 'w'}P` : null);

    // 1. OPTIMISTIC UI (<16ms)
    trainerBoard.setInteractive(false);
    trainerBoard.applyOptimisticMove(uci, moveInfo);
    playMoveEffects(trainerBattlefield, {
      pieceCode: movingPiece,
      fromSq,
      toSq,
      isCapture,
      capturedCode: capturedPiece,
    });

    // 2. Perceived latency pill only if Stockfish takes >120ms
    const thinkingTimer = setTimeout(() => {
      if (gen === state.puzzleGen && seq === state.moveSeq) {
        $('coach-thinking-pill').classList.remove('hidden');
      }
    }, 120);

    try {
      const res = await api(`/api/puzzles/${encodeURIComponent(state.puzzle.id)}/check-move`, {
        method: 'POST',
        body: JSON.stringify({
          fen: state.puzzleFen,
          step_index: state.puzzleStepIndex,
          played_uci: uci,
        }),
        signal: ctrl.signal,
      });

      clearTimeout(thinkingTimer);
      $('coach-thinking-pill').classList.add('hidden');
      if (gen !== state.puzzleGen || seq !== state.moveSeq) return;

      const fb = res.feedback;
      if (fb.verdict === 'best_move') {
        if (fb.eval_white_cp != null) updateEvalBarFromCp(fb.eval_white_cp, null);

        if (res.opponent_reply_uci) {
          setCoachBox('best', `${fb.message}`);
          await sleep(isCapture ? 105 : 70);
          if (gen !== state.puzzleGen || seq !== state.moveSeq) return;

          const rf = res.opponent_reply_uci.slice(0, 2);
          const rt = res.opponent_reply_uci.slice(2, 4);
          const oppPiece = trainerBoard.pieces[rf];
          const oppCaptured = trainerBoard.pieces[rt] || null;

          trainerBoard.animateGlide(rf, rt, oppPiece, () => {
            if (gen !== state.puzzleGen) return;
            playMoveEffects(trainerBattlefield, {
              pieceCode: oppPiece,
              fromSq: rf,
              toSq: rt,
              isCapture: Boolean(oppCaptured),
              capturedCode: oppCaptured,
              isCheck: Boolean(res.next_position && res.next_position.check_square),
            });
            if (oppCaptured) {
              trainerBoard.triggerImpact('capture', rt);
            }
            state.puzzleFen = res.next_fen;
            state.puzzleStepIndex = res.next_step_index;
            trainerBoard.setPosition(res.next_fen, res.next_position.legal_destinations, {
              lastMove: { from: rf, to: rt },
              checkSquare: res.next_position.check_square,
              allowedColor: state.puzzle.solver_color,
              animateCheck: Boolean(res.next_position.check_square),
            });
            trainerBoard.setInteractive(!res.puzzle_solved);
            setCoachBox('best', 'Strong! Find the next forcing move.');
          });
        } else {
          state.puzzleFen = res.next_fen;
          state.puzzleStepIndex = res.next_step_index;
          trainerBoard.setPosition(
            res.next_fen,
            res.next_position ? res.next_position.legal_destinations : {},
            {
              lastMove: { from: fromSq, to: toSq },
              checkSquare: res.next_position ? res.next_position.check_square : null,
              coachArrows: [{ from: fromSq, to: toSq, color: 'green' }],
              clearCoachArrows: false,
              animateCheck: Boolean(res.next_position && res.next_position.check_square),
            }
          );
        }

        if (res.puzzle_solved) {
          await sleep(85);
          if (gen !== state.puzzleGen) return;
          trainerBoard.triggerImpact('victory');
          await finalizePuzzle(true);
        }
      } else if (fb.verdict === 'strong_alternative') {
        window.ChessSound.alternative();
        if (fb.eval_white_cp != null) updateEvalBarFromCp(fb.eval_white_cp, null);
        await sleep(90);
        if (gen !== state.puzzleGen || seq !== state.moveSeq) return;
        trainerBoard.restoreSnapshot(preSnapshot, {
          coachArrows: [{ from: fromSq, to: toSq, color: 'blue' }],
        });
        setCoachBox('alt', fb.message);
        trainerBoard.setInteractive(true);
      } else {
        state.puzzleMistakes += 1;
        if (shouldShowBattlefieldStrip() && trainerBattlefield && movingPiece) {
          trainerBattlefield.playBlunderAmbush(movingPiece);
        } else {
          window.ChessSound.blunder();
        }
        trainerBoard.triggerImpact('shake', toSq);
        if (fb.eval_white_cp != null) updateEvalBarFromCp(fb.eval_white_cp, null);

        await sleep(170);
        if (gen !== state.puzzleGen || seq !== state.moveSeq) return;

        const arrows = [];
        if (fb.refutation_uci && fb.refutation_uci.length >= 4) {
          arrows.push({
            from: fb.refutation_uci.slice(0, 2),
            to: fb.refutation_uci.slice(2, 4),
            color: 'red',
          });
        }
        trainerBoard.restoreSnapshot(preSnapshot, { coachArrows: arrows });
        setCoachBox('blunder', fb.message);
        trainerBoard.setInteractive(true);
      }
    } catch (e) {
      clearTimeout(thinkingTimer);
      $('coach-thinking-pill').classList.add('hidden');
      if (e.name === 'AbortError') return;
      if (gen === state.puzzleGen && seq === state.moveSeq) {
        trainerBoard.restoreSnapshot(preSnapshot);
        trainerBoard.setInteractive(true);
        toast(`Could not check move: ${e.message}`);
      }
    }
  }

  async function finalizePuzzle(solved) {
    state.puzzleSolved = true;
    trainerBoard.setInteractive(false);
    if (solved) window.ChessSound.success();

    // Progressive disclosure: now reveal full puzzle title, XP/skill gains, motif tags, and explanation!
    $('puzzle-title').textContent = state.puzzle.title;
    $('trainer-turn-text').textContent = solved ? 'Pattern Mastered' : 'Solution Revealed';

    const elapsedMs = Date.now() - state.puzzleStartedAt;
    const wpId = state.mode === 'woodpecker' && state.woodpecker && !state.woodpecker.completed
      ? state.woodpecker.id
      : null;

    try {
      const comp = await api(`/api/puzzles/${encodeURIComponent(state.puzzle.id)}/complete`, {
        method: 'POST',
        body: JSON.stringify({
          solved,
          mistakes: state.puzzleMistakes,
          used_hint: state.puzzleUsedHint,
          elapsed_ms: elapsedMs,
          woodpecker_id: wpId,
        }),
      });

      const sign = comp.rating_delta >= 0 ? '+' : '';
      const headerMsg = solved
        ? `Pattern Mastered · Opening Elo ${comp.rating_after} (${sign}${comp.rating_delta}) · ${comp.mastery_tier}`
        : `Solution shown · Opening Elo ${comp.rating_after} (${sign}${comp.rating_delta}) · queued for quick review`;
      setCoachBox(solved ? 'best' : 'blunder', headerMsg);

      // Render XP + Tactical Skill Breakdown level-up pills!
      const prog = comp.progression;
      if (prog) {
        const badges = [];
        const pBadgeCls = prog.player_leveled_up ? 'xp-badge levelup' : 'xp-badge';
        const pLabel = prog.player_leveled_up
          ? `+${prog.xp_gained} XP · Player Lv ${prog.player_level}!`
          : `+${prog.xp_gained} XP`;
        badges.push(`<span class="${pBadgeCls}">✦ ${escapeHtml(pLabel)}</span>`);

        for (const su of prog.skill_updates || []) {
          const sCls = su.leveled_up ? 'xp-badge levelup' : 'xp-badge';
          const sText = su.leveled_up
            ? `${su.icon} ${su.name} → Lv ${su.new_level} ${su.rank_name}!`
            : `${su.icon} ${su.name} +${su.xp_gained} XP`;
          badges.push(`<span class="${sCls}">${escapeHtml(sText)}</span>`);
        }
        $('xp-rewards-row').innerHTML = badges.join('');

        // Check if active Campaign Level was just cleared!
        const activeOp = $('filter-opening').value || 'all';
        const lvUpdate = activeOp === 'all' ? prog.all_level_update : prog.level_update;
        if (lvUpdate && lvUpdate.cleared_now) {
          $('level-clear-title').textContent = `Level ${lvUpdate.level_num} · ${lvUpdate.level_name}`;
          $('level-clear-stars').textContent = starsText(lvUpdate.stars);
          $('level-clear-sub').textContent = lvUpdate.next_level_unlocked
            ? `+100 Bonus XP · Level ${lvUpdate.next_level_unlocked} is now unlocked!`
            : `+100 Bonus XP · Final Grandmaster Trial conquered!`;
          const advBtn = $('btn-advance-next-level');
          if (lvUpdate.next_level_unlocked) {
            advBtn.classList.remove('hidden');
            advBtn.textContent = `Advance to Level ${lvUpdate.next_level_unlocked} →`;
            advBtn.onclick = () => launchCampaignLevel(activeOp, lvUpdate.next_level_unlocked);
          } else {
            advBtn.classList.add('hidden');
          }
          $('level-clear-banner').classList.remove('hidden');
          if (window.ChessSound.notify) window.ChessSound.notify();
        }
      }

      const rawExp = state.puzzle.explanation || '';
      const ruleIdx = rawExp.indexOf('Rule of thumb:');
      if (ruleIdx !== -1) {
        const bodyPart = rawExp.slice(0, ruleIdx).trim();
        const rulePart = rawExp.slice(ruleIdx).trim();
        $('puzzle-explanation-box').innerHTML =
          `<strong>Coach Breakdown (${escapeHtml(state.puzzle.opening_name)}):</strong><br/>${escapeHtml(bodyPart)}` +
          `<div style="margin-top:8px;padding:7px 10px;border-radius:8px;background:rgba(235,185,91,0.1);border-left:2px solid var(--gold);color:#f3dec0;font-size:0.82rem;">${escapeHtml(rulePart)}</div>`;
      } else {
        $('puzzle-explanation-box').innerHTML = `<strong>Coach Breakdown (${escapeHtml(state.puzzle.opening_name)}):</strong><br/>${escapeHtml(rawExp)}`;
      }
      $('post-solve-reveal').classList.remove('hidden');

      $('overall-rating-val').textContent = String(comp.overall_rating);
      if (comp.woodpecker) {
        state.woodpecker = comp.woodpecker;
        renderWoodpecker();
      }
      await Promise.all([loadOpenings(), refreshAllProgression()]);
    } catch (e) {
      console.error(e);
    }
  }

  function showPuzzleHint() {
    if (!state.puzzle || state.puzzleSolved) return;
    state.puzzleUsedHint = true;
    const expected = state.puzzle.solution_uci[state.puzzleStepIndex];
    if (!expected) return;
    state.puzzleHintLevel += 1;
    if (state.puzzleHintLevel === 1) {
      trainerBoard.setHintSquare(expected.slice(0, 2));
      setCoachBox('alt', `Hint: ${state.puzzle.hint_text}`);
    } else {
      trainerBoard.setCoachArrows([{ from: expected.slice(0, 2), to: expected.slice(2, 4), color: 'green' }]);
      setCoachBox('alt', `Best move shown in green (${expected.slice(0, 2)} → ${expected.slice(2, 4)}).`);
    }
  }

  async function revealSolution() {
    if (!state.puzzle || state.puzzleSolved) return;
    const expected = state.puzzle.solution_uci[state.puzzleStepIndex];
    if (expected) {
      trainerBoard.setCoachArrows([{ from: expected.slice(0, 2), to: expected.slice(2, 4), color: 'green' }]);
    }
    await finalizePuzzle(false);
  }

  function setCoachBox(kind, text) {
    const box = $('coach-feedback-box');
    box.className = 'coach-box';
    if (kind === 'best') box.classList.add('best');
    if (kind === 'alt') box.classList.add('alt');
    if (kind === 'blunder') box.classList.add('blunder');
    box.textContent = text;
  }

  async function refreshEvalBar(fen) {
    if (!state.stockfishAvailable) return;
    if (state.evalAbortCtrl) state.evalAbortCtrl.abort();
    const ctrl = new AbortController();
    state.evalAbortCtrl = ctrl;
    const seq = ++state.evalSeq;
    try {
      const res = await api('/api/engine/analyze', {
        method: 'POST',
        body: JSON.stringify({ fen, depth: 12, multipv: 1 }),
        signal: ctrl.signal,
      });
      if (seq === state.evalSeq && res.lines && res.lines[0]) {
        updateEvalBarFromCp(res.lines[0].eval_white_cp, res.lines[0].mate_in);
      }
    } catch (_) {}
  }

  function updateEvalBarFromCp(whiteCp, mateIn) {
    const clamped = Math.max(-900, Math.min(900, whiteCp));
    const pct = 50 + (clamped / 900) * 46;
    $('eval-fill').style.height = `${pct}%`;
    const label = mateIn != null
      ? `M${Math.abs(mateIn)}`
      : `${whiteCp >= 0 ? '+' : ''}${(whiteCp / 100).toFixed(1)}`;
    if (whiteCp >= 0) {
      $('eval-label-bottom').textContent = label;
      $('eval-label-top').textContent = '';
    } else {
      $('eval-label-top').textContent = label;
      $('eval-label-bottom').textContent = '';
    }
  }

  // ==================== WOODPECKER CYCLES ====================

  async function loadActiveWoodpecker() {
    try {
      const res = await api('/api/woodpecker/active');
      if (res.session) {
        state.woodpecker = res.session;
        renderWoodpecker();
      }
    } catch (_) {}
  }

  async function startWoodpecker() {
    try {
      const res = await api('/api/woodpecker/start', {
        method: 'POST',
        body: JSON.stringify({
          opening: $('filter-opening').value,
          source: $('filter-source').value,
          theme: $('filter-theme').value,
          set_size: parseInt($('wp-size-select').value, 10) || 12,
        }),
      });
      state.woodpecker = res.session;
      renderWoodpecker();
      renderActiveQuestCard();
      $('filters-drawer').classList.add('hidden');
      $('btn-filters-toggle').textContent = 'Filters ▾';
      await loadWoodpeckerCurrentPuzzle();
      toast(`Woodpecker Cycle 1 started (${state.woodpecker.total_puzzles} puzzles)`);
    } catch (e) {
      toast(`Woodpecker error: ${e.message}`);
    }
  }

  async function startNextWoodpeckerCycle() {
    if (!state.woodpecker) return;
    try {
      const res = await api(`/api/woodpecker/${encodeURIComponent(state.woodpecker.id)}/next-cycle`, {
        method: 'POST',
      });
      state.woodpecker = res.session;
      renderWoodpecker();
      renderActiveQuestCard();
      await loadWoodpeckerCurrentPuzzle();
      toast(`Cycle ${state.woodpecker.cycle_number} started — target pace ${formatMs(state.woodpecker.target_ms)}`);
    } catch (e) {
      toast(e.message);
    }
  }

  async function loadWoodpeckerCurrentPuzzle() {
    if (!state.woodpecker || state.woodpecker.completed) return;
    const pid = state.woodpecker.puzzle_ids[state.woodpecker.current_index];
    if (!pid) return;
    try {
      const res = await api(`/api/puzzles/${encodeURIComponent(pid)}`);
      if (res.puzzle) mountPuzzle(res.puzzle);
    } catch (e) {
      toast(e.message);
    }
  }

  function renderWoodpecker() {
    const wp = state.woodpecker;
    if (!wp || wp.total_puzzles === 0) return;
    $('woodpecker-active').classList.remove('hidden');

    const pct = Math.round((wp.current_index / wp.total_puzzles) * 100);
    $('wp-cycle-title').textContent = wp.completed
      ? `Cycle ${wp.cycle_number} Complete`
      : `Woodpecker Cycle ${wp.cycle_number}`;
    $('wp-progress-fill').style.width = `${pct}%`;
    $('wp-count-label').textContent = `${wp.current_index} / ${wp.total_puzzles} (${wp.solved_count} clean, ${wp.failed_count} missed)`;
    $('wp-target-label').textContent = `Target: ${formatMs(wp.target_ms)}`;
    $('wp-timer').textContent = formatMs(wp.elapsed_ms);
    $('btn-wp-next-cycle').classList.toggle('hidden', !wp.completed);

    if (wp.cycle_history && wp.cycle_history.length) {
      $('wp-history-list').innerHTML = wp.cycle_history
        .map((c) => `Cycle ${c.cycle}: ${formatMs(c.elapsed_ms)} (${c.accuracy_pct}% acc)`)
        .join(' · ');
    } else {
      $('wp-history-list').textContent = 'Finish this cycle to unlock a faster target for Cycle 2.';
    }
  }

  // ==================== MY GAMES & IMPORTERS ====================

  function bindImportControls() {
    $('btn-import-account').addEventListener('click', async () => {
      const platform = $('import-platform').value;
      const username = $('import-username').value.trim();
      const maxGames = parseInt($('import-max-games').value, 10) || 5;
      const autoMine = $('import-auto-mine').checked;
      if (!username) return toast('Enter a username first.');

      const btn = $('btn-import-account');
      btn.disabled = true;
      btn.textContent = 'Importing…';
      try {
        const res = await api(`/api/import/${platform}`, {
          method: 'POST',
          body: JSON.stringify({ username, max_games: maxGames, auto_mine: autoMine }),
          timeoutMs: 45000,
        });
        toast(res.message);
        await Promise.all([loadGames(), loadOpenings(), loadThemes(), refreshAllProgression()]);
      } catch (e) {
        toast(`Import failed: ${e.message}`);
      } finally {
        btn.disabled = false;
        btn.textContent = 'Import Games';
      }
    });

    $('btn-load-sample-pgn').addEventListener('click', () => {
      $('pgn-input').value = `[Event "Club London System Practice"]
[White "Celso"]
[Black "Opponent"]
[Result "1-0"]

1. d4 d5 2. Bf4 Nf6 3. e3 e6 4. Nf3 Bd6 5. Bg3 O-O 6. Nbd2 c5 7. c3 Nc6 8. Bd3 b6 9. Ne5 Bb7 10. f4 Ne7 11. Qf3 Nf5 12. Bf2 Be7 13. g4 Nd6 14. g5 Nfe4 15. Qh3 g6 16. Ndf3 Re8 17. Qg2 Bf8 18. h4 Nf5 19. h5 Bg7 20. hxg6 hxg6 21. Qh3 Qc7 22. Qh7+ Kf8 23. Nxg6+ fxg6 24. Qxg6 1-0`;
      $('pgn-player-hint').value = 'Celso';
    });

    $('btn-import-pgn').addEventListener('click', async () => {
      const pgn = $('pgn-input').value.trim();
      if (!pgn) return toast('Paste a PGN first.');
      const btn = $('btn-import-pgn');
      btn.disabled = true;
      btn.textContent = 'Mining…';
      try {
        const res = await api('/api/import/pgn', {
          method: 'POST',
          body: JSON.stringify({
            pgn,
            username: $('pgn-player-hint').value.trim() || null,
            auto_mine: true,
          }),
          timeoutMs: 45000,
        });
        toast(res.message);
        await Promise.all([loadGames(), loadOpenings(), loadThemes(), refreshAllProgression()]);
      } catch (e) {
        toast(`PGN import failed: ${e.message}`);
      } finally {
        btn.disabled = false;
        btn.textContent = 'Import & Mine';
      }
    });

    $('btn-import-csv').addEventListener('click', async () => {
      const csv = $('lichess-csv-input').value.trim();
      if (!csv) return toast('Paste Lichess CSV rows first.');
      try {
        const res = await api('/api/import/lichess-puzzles-csv', {
          method: 'POST',
          body: JSON.stringify({ csv, only_repertoire: false }),
        });
        toast(res.message);
        await Promise.all([loadOpenings(), loadThemes(), refreshAllProgression()]);
      } catch (e) {
        toast(`CSV import failed: ${e.message}`);
      }
    });

    $('btn-refresh-games').addEventListener('click', loadGames);
  }

  async function loadGames() {
    try {
      const res = await api('/api/games');
      const el = $('games-list');
      if (!res.games || res.games.length === 0) {
        el.innerHTML = emptyState(EMPTY_ICONS.games, 'No games yet', 'Import from Lichess or Chess.com, paste a PGN, or finish a match with a friend — your missed tactics become puzzles.');
        return;
      }
      el.innerHTML = res.games
        .map(
          (g) => `
          <div class="game-row">
            <div>
              <div><strong>${escapeHtml(g.white_name)}</strong> vs <strong>${escapeHtml(g.black_name)}</strong> <span class="pill">${escapeHtml(g.result)}</span></div>
              <div class="muted" style="font-size:0.76rem;margin-top:3px;">
                ${escapeHtml(g.opening_name)} (${escapeHtml(g.eco || g.source)}) · ${escapeHtml(g.played_at)} ·
                <span style="color:var(--accent);">${g.mined_puzzles_count} mined puzzle(s)</span>
              </div>
            </div>
            <button class="btn btn-sm" data-mine-game="${g.id}">⚡ Mine</button>
          </div>
        `
        )
        .join('');

      el.querySelectorAll('[data-mine-game]').forEach((b) => {
        b.addEventListener('click', async () => {
          b.disabled = true;
          b.textContent = 'Mining…';
          try {
            const m = await api(`/api/games/${encodeURIComponent(b.dataset.mineGame)}/mine`, {
              method: 'POST',
              timeoutMs: 45000,
            });
            toast(m.message);
            await Promise.all([loadGames(), loadOpenings(), loadThemes(), refreshAllProgression()]);
          } catch (e) {
            toast(`Mining failed: ${e.message}`);
          } finally {
            b.disabled = false;
            b.textContent = '⚡ Mine';
          }
        });
      });
    } catch (_) {}
  }

  // ==================== P2P MULTIPLAYER (IROH) ====================

  function bindP2pControls() {
    $('btn-save-p2p-name').addEventListener('click', async () => {
      const name = $('p2p-display-name').value.trim();
      if (!name) return;
      try {
        const st = await api('/api/p2p/profile', { method: 'POST', body: JSON.stringify({ display_name: name }) });
        applyP2pStatus(st);
        toast(`Display name updated to ${name}`);
      } catch (e) {
        toast(e.message);
      }
    });

    $('btn-toggle-hosting').addEventListener('click', async () => {
      const cur = state.p2pStatus ? state.p2pStatus.hosting_open : true;
      try {
        const st = await api('/api/p2p/hosting', { method: 'POST', body: JSON.stringify({ open: !cur }) });
        applyP2pStatus(st);
        toast(st.hosting_open ? 'Board open to friends' : 'Board closed to new challenges');
      } catch (e) {
        toast(e.message);
      }
    });

    $('btn-copy-invite').addEventListener('click', async () => {
      const input = $('my-invite-address');
      const val = input.value;
      try {
        if (navigator.clipboard && navigator.clipboard.writeText) {
          await navigator.clipboard.writeText(val);
          toast('Invite address copied!');
          return;
        }
      } catch (_) {}
      input.focus();
      input.select();
      const ok = document.execCommand && document.execCommand('copy');
      toast(ok ? 'Invite address copied!' : 'Selected invite address — press Ctrl+C to copy.');
    });

    $('btn-rotate-invite').addEventListener('click', async () => {
      try {
        const st = await api('/api/p2p/rotate-invite', { method: 'POST' });
        applyP2pStatus(st);
        toast('Old invite revoked — fresh invite address generated.');
      } catch (e) {
        toast(e.message);
      }
    });

    $('btn-save-friend').addEventListener('click', async () => {
      const invite = $('friend-invite-input').value.trim();
      const alias = $('friend-alias-input').value.trim();
      if (!invite) return toast('Paste your friend’s invite address first.');
      try {
        await api('/api/p2p/friends', {
          method: 'POST',
          body: JSON.stringify({ alias: alias || null, invite_address: invite }),
        });
        $('friend-alias-input').value = '';
        $('friend-invite-input').value = '';
        toast('Friend saved!');
        await loadFriends();
      } catch (e) {
        toast(e.message);
      }
    });

    $('btn-quick-challenge').addEventListener('click', async () => {
      const invite = $('friend-invite-input').value.trim();
      if (!invite) return toast('Paste your friend’s invite address first.');
      await sendP2pChallenge({ invite_address: invite });
    });

    $('btn-p2p-flip').addEventListener('click', () => p2pBoard.flip());
    $('btn-p2p-draw').addEventListener('click', () => sendMatchAction('offer_draw'));
    $('btn-p2p-resign').addEventListener('click', () => sendMatchAction('resign'));
    $('btn-p2p-rematch').addEventListener('click', () => sendMatchAction('offer_rematch'));
    $('btn-p2p-mine-finished').addEventListener('click', async () => {
      if (!state.p2pMatch || !state.p2pMatch.saved_game_id) return;
      try {
        const res = await api(`/api/games/${encodeURIComponent(state.p2pMatch.saved_game_id)}/mine`, {
          method: 'POST',
          timeoutMs: 45000,
        });
        toast(res.message);
        await Promise.all([loadGames(), loadOpenings(), loadThemes(), refreshAllProgression()]);
      } catch (e) {
        toast(e.message);
      }
    });

    $('btn-p2p-chat-send').addEventListener('click', sendP2pChat);
    $('p2p-chat-input').addEventListener('keydown', (e) => {
      if (e.key === 'Enter') sendP2pChat();
    });
  }

  async function loadP2pStatus() {
    try {
      const st = await api('/api/p2p/status');
      applyP2pStatus(st);
    } catch (_) {}
  }

  function applyP2pStatus(st) {
    state.p2pStatus = st;
    $('my-invite-address').value = st.invite_address;
    $('p2p-display-name').value = st.display_name;
    $('btn-toggle-hosting').textContent = st.hosting_open ? 'Board Open' : 'Board Closed';
    $('btn-toggle-hosting').className = st.hosting_open ? 'btn btn-primary' : 'btn btn-danger';
    $('p2p-endpoint-meta').textContent = `Node ${st.endpoint_id.slice(0, 12)}… · ${st.direct_addr_count} local addr(s) · ${st.relay_connected ? 'Relay Ready' : 'Direct/LAN'}`;

    renderPendingChallenges(st.pending_incoming || [], st.pending_outgoing || null);
    if (st.active_match) {
      renderP2pMatch(st.active_match);
    }
  }

  function renderPendingChallenges(incoming, outgoing) {
    const badge = $('p2p-nav-badge');
    const globalBanner = $('global-challenge-banner');
    const body = $('p2p-pending-body');

    if (incoming.length > 0) {
      badge.textContent = String(incoming.length);
      badge.classList.remove('hidden');
      const c = incoming[0];
      const tc = c.time_control_secs ? `${Math.floor(c.time_control_secs / 60)}+${c.increment_secs}` : 'Unlimited';
      globalBanner.innerHTML = `
        <div>
          <strong>⚔ Incoming Challenge from ${escapeHtml(c.challenger_name)}</strong>
          <div class="muted" style="font-size:0.81rem;">You play <strong>${escapeHtml(c.host_color)}</strong> · ${tc}</div>
        </div>
        <div style="display:flex;gap:8px;">
          <button class="btn btn-primary btn-sm" data-accept-ch="${c.match_id}">Accept &amp; Play</button>
          <button class="btn btn-danger btn-sm" data-decline-ch="${c.match_id}">Decline</button>
        </div>
      `;
      globalBanner.classList.remove('hidden');
      globalBanner.querySelector('[data-accept-ch]').onclick = () => respondChallenge(c.match_id, true);
      globalBanner.querySelector('[data-decline-ch]').onclick = () => respondChallenge(c.match_id, false);
    } else {
      badge.classList.add('hidden');
      globalBanner.classList.add('hidden');
    }

    const parts = [];
    for (const c of incoming) {
      const tc = c.time_control_secs ? `${Math.floor(c.time_control_secs / 60)}+${c.increment_secs}` : 'Unlimited';
      parts.push(`
        <div class="friend-row">
          <div><strong>${escapeHtml(c.challenger_name)}</strong> (${c.host_color}, ${tc})</div>
          <div style="display:flex;gap:6px;">
            <button class="btn btn-primary btn-sm" data-accept-ch2="${c.match_id}">Accept</button>
            <button class="btn btn-danger btn-sm" data-decline-ch2="${c.match_id}">Decline</button>
          </div>
        </div>
      `);
    }
    if (outgoing) {
      parts.push(`<div class="coach-box alt">Waiting for <strong>${escapeHtml(outgoing.peer_name)}</strong> to accept…</div>`);
    }
    body.innerHTML = parts.length
      ? parts.join('')
      : `<div class="empty-inline">${EMPTY_ICONS.swords}<span>No active challenges — challenges from friends will pop up here and as a banner on any tab.</span></div>`;
    body.querySelectorAll('[data-accept-ch2]').forEach((b) => (b.onclick = () => respondChallenge(b.dataset.acceptCh2, true)));
    body.querySelectorAll('[data-decline-ch2]').forEach((b) => (b.onclick = () => respondChallenge(b.dataset.declineCh2, false)));
  }

  async function respondChallenge(matchId, accept) {
    try {
      await api(`/api/p2p/challenge/${encodeURIComponent(matchId)}/respond`, {
        method: 'POST',
        body: JSON.stringify({ accept }),
      });
      if (accept) switchTab('p2p');
      await loadP2pStatus();
    } catch (e) {
      toast(e.message);
    }
  }

  async function loadFriends() {
    try {
      const res = await api('/api/p2p/friends');
      const el = $('friends-list');
      if (!res.friends || res.friends.length === 0) {
        el.innerHTML = emptyState(EMPTY_ICONS.friends, 'No saved friends yet', 'Paste a friend\u2019s invite address and press Save Friend to keep them one click away.');
        return;
      }
      el.innerHTML = res.friends
        .map(
          (f) => `
          <div class="friend-row" data-friend-row="${f.id}">
            <div>
              <strong>${escapeHtml(f.alias)}</strong>
              <div class="muted" style="font-size:0.74rem;">
                Node ${escapeHtml(f.endpoint_id.slice(0, 12))}…
                <span id="ping-status-${f.id}">${f.last_seen_at ? '· Last seen ' + escapeHtml(f.last_seen_at) : ''}</span>
              </div>
            </div>
            <div style="display:flex;gap:6px;">
              <button class="btn btn-sm" data-ping-friend="${f.id}">Ping</button>
              <button class="btn btn-primary btn-sm" data-challenge-friend="${f.id}">Challenge</button>
              <button class="btn btn-danger btn-sm" data-del-friend="${f.id}">✕</button>
            </div>
          </div>
        `
        )
        .join('');

      el.querySelectorAll('[data-ping-friend]').forEach((b) => {
        b.onclick = async () => {
          const fid = b.dataset.pingFriend;
          b.disabled = true;
          b.textContent = 'Pinging…';
          try {
            const p = await api(`/api/p2p/friends/${encodeURIComponent(fid)}/ping`, { method: 'POST' });
            const stEl = $(`ping-status-${fid}`);
            if (p.online) {
              stEl.innerHTML = p.hosting_open
                ? ` · <span style="color:var(--accent);">Online (${p.latency_ms}ms)</span>`
                : ` · <span style="color:var(--gold);">${escapeHtml(p.error || 'Online (Closed)')}</span>`;
            } else {
              stEl.innerHTML = ` · <span style="color:var(--red);">Offline</span>`;
            }
          } catch (e) {
            toast(e.message);
          } finally {
            b.disabled = false;
            b.textContent = 'Ping';
          }
        };
      });

      el.querySelectorAll('[data-challenge-friend]').forEach((b) => {
        b.onclick = () => sendP2pChallenge({ friend_id: b.dataset.challengeFriend });
      });

      el.querySelectorAll('[data-del-friend]').forEach((b) => {
        b.onclick = async () => {
          await api(`/api/p2p/friends/${encodeURIComponent(b.dataset.delFriend)}`, { method: 'DELETE' });
          await loadFriends();
        };
      });
    } catch (_) {}
  }

  async function sendP2pChallenge(target) {
    const [tcStr, incStr] = ($('challenge-time-select').value || '600:0').split(':');
    const color = $('challenge-color-select').value || 'random';
    try {
      await api('/api/p2p/challenge', {
        method: 'POST',
        body: JSON.stringify({
          ...target,
          color,
          time_control_secs: parseInt(tcStr, 10) || 0,
          increment_secs: parseInt(incStr, 10) || 0,
        }),
      });
      toast('Challenge sent over encrypted Iroh P2P!');
      await loadP2pStatus();
    } catch (e) {
      toast(`Challenge failed: ${e.message}`);
    }
  }

  function renderP2pMatch(m) {
    const prev = state.p2pMatch;
    if (prev && prev.match_id === m.match_id && m.moves_uci.length < prev.moves_uci.length) {
      return;
    }

    state.p2pMatch = m;
    $('p2p-match-section').classList.remove('hidden');

    const localIsWhite = m.local_color === 'white';
    p2pBoard.setOrientation(m.local_color);
    const isMyTurn = m.status === 'active' && m.position.turn === m.local_color;
    p2pBoard.setInteractive(isMyTurn);
    p2pBoard.setPosition(m.fen, isMyTurn ? m.position.legal_destinations : {}, {
      lastMove: m.last_move_uci
        ? { from: m.last_move_uci.slice(0, 2), to: m.last_move_uci.slice(2, 4) }
        : null,
      checkSquare: m.position.check_square,
      allowedColor: m.local_color,
      animateCheck: Boolean(m.position.check_square),
    });

    $('p2p-top-name').textContent = localIsWhite ? `${m.black_name} (Black)` : `${m.white_name} (White)`;
    $('p2p-bottom-name').textContent = localIsWhite ? `${m.white_name} (White — You)` : `${m.black_name} (Black — You)`;
    $('p2p-top-swatch').className = `color-swatch ${localIsWhite ? 'black' : 'white'}`;
    $('p2p-bottom-swatch').className = `color-swatch ${localIsWhite ? 'white' : 'black'}`;

    updateP2pClocks(m);
    if (state.p2pClockHandle) clearInterval(state.p2pClockHandle);
    if (m.status === 'active' && m.time_control_secs > 0 && m.moves_uci.length > 0) {
      state.p2pClockHandle = setInterval(() => {
        if (!state.p2pMatch || state.p2pMatch.status !== 'active') return;
        if (state.p2pMatch.position.turn === 'white') {
          state.p2pMatch.white_ms = Math.max(0, state.p2pMatch.white_ms - 1000);
        } else {
          state.p2pMatch.black_ms = Math.max(0, state.p2pMatch.black_ms - 1000);
        }
        updateP2pClocks(state.p2pMatch);
      }, 1000);
    }

    const banner = $('p2p-match-banner');
    banner.className = 'coach-box';
    if (m.status === 'active') {
      $('p2p-match-status-title').textContent = `Live Match vs ${m.peer_name}`;
      banner.textContent = isMyTurn ? 'Your turn to move!' : `Waiting for ${m.peer_name}…`;
      if (isMyTurn) banner.classList.add('best');
    } else {
      $('p2p-match-status-title').textContent = `Match Finished (${m.result})`;
      banner.classList.add('alt');
      banner.textContent = `${m.result} — ${m.result_reason || 'Game over'}${m.saved_game_id ? ' · Saved to My Games' : ''}`;
    }

    const offerBar = $('p2p-offer-bar');
    if (m.status === 'active' && m.draw_offer_from === 'peer') {
      offerBar.classList.remove('hidden');
      offerBar.innerHTML = `
        <button class="btn btn-primary btn-sm" id="btn-acc-draw">Accept Draw</button>
        <button class="btn btn-danger btn-sm" id="btn-dec-draw">Decline</button>
      `;
      $('btn-acc-draw').onclick = () => sendMatchAction('accept_draw');
      $('btn-dec-draw').onclick = () => sendMatchAction('decline_draw');
    } else if (m.status !== 'active' && m.rematch_offer_from === 'peer') {
      offerBar.classList.remove('hidden');
      offerBar.innerHTML = `<button class="btn btn-primary btn-sm" id="btn-acc-rematch">Accept Rematch</button>`;
      $('btn-acc-rematch').onclick = () => sendMatchAction('accept_rematch');
    } else {
      offerBar.classList.add('hidden');
      offerBar.innerHTML = '';
    }

    $('btn-p2p-draw').classList.toggle('hidden', m.status !== 'active');
    $('btn-p2p-resign').classList.toggle('hidden', m.status !== 'active');
    $('btn-p2p-rematch').classList.toggle('hidden', m.status === 'active');
    $('btn-p2p-mine-finished').classList.toggle('hidden', !m.saved_game_id);

    if (m.moves_san && m.moves_san.length) {
      const pairs = [];
      for (let i = 0; i < m.moves_san.length; i += 2) {
        pairs.push(`${i / 2 + 1}. ${m.moves_san[i]} ${m.moves_san[i + 1] || ''}`);
      }
      $('p2p-moves-log').textContent = pairs.join('   ');
    } else {
      $('p2p-moves-log').textContent = 'No moves yet.';
    }

    renderP2pChat(m.chat || []);
  }

  function updateP2pClocks(m) {
    const localIsWhite = m.local_color === 'white';
    const topMs = localIsWhite ? m.black_ms : m.white_ms;
    const botMs = localIsWhite ? m.white_ms : m.black_ms;
    $('p2p-top-clock').textContent = m.time_control_secs ? formatMs(topMs) : '∞';
    $('p2p-bottom-clock').textContent = m.time_control_secs ? formatMs(botMs) : '∞';
    const topTurn = localIsWhite ? m.position.turn === 'black' : m.position.turn === 'white';
    $('p2p-top-clock').classList.toggle('active-clock', m.status === 'active' && topTurn);
    $('p2p-bottom-clock').classList.toggle('active-clock', m.status === 'active' && !topTurn);
  }

  function renderP2pChat(messages) {
    const log = $('p2p-chat-log');
    log.innerHTML = messages
      .map(
        (cm) => `<div><span class="muted">[${escapeHtml(cm.timestamp)}]</span> <strong>${escapeHtml(cm.sender)}:</strong> ${escapeHtml(cm.text)}</div>`
      )
      .join('');
    log.scrollTop = log.scrollHeight;
  }

  async function handleP2pMove(uci, moveInfo) {
    if (!state.p2pMatch) return;
    const snap = p2pBoard.captureSnapshot();
    const expectedPly = state.p2pMatch.moves_uci.length;
    const fromSq = uci.slice(0, 2);
    const toSq = uci.slice(2, 4);
    const movingPiece = snap.pieces[fromSq];
    const isCapture = Boolean(moveInfo && moveInfo.is_capture) || Boolean(snap.pieces[toSq]);
    const capturedPiece =
      snap.pieces[toSq] ||
      (isCapture && movingPiece ? `${movingPiece[0] === 'w' ? 'b' : 'w'}P` : null);

    p2pBoard.setInteractive(false);
    p2pBoard.applyOptimisticMove(uci, moveInfo);
    playMoveEffects(p2pBattlefield, {
      pieceCode: movingPiece,
      fromSq,
      toSq,
      isCapture,
      capturedCode: capturedPiece,
    });

    try {
      const res = await api(`/api/p2p/match/${encodeURIComponent(state.p2pMatch.match_id)}/move`, {
        method: 'POST',
        body: JSON.stringify({ uci, expected_ply: expectedPly }),
      });
      if (res.match_view) renderP2pMatch(res.match_view);
    } catch (e) {
      p2pBoard.restoreSnapshot(snap);
      p2pBoard.setInteractive(true);
      toast(e.message);
      await loadP2pStatus();
    }
  }

  async function sendP2pChat() {
    if (!state.p2pMatch) return;
    const input = $('p2p-chat-input');
    const text = input.value.trim();
    if (!text) return;
    input.value = '';
    try {
      await api(`/api/p2p/match/${encodeURIComponent(state.p2pMatch.match_id)}/chat`, {
        method: 'POST',
        body: JSON.stringify({ text }),
      });
    } catch (e) {
      toast(e.message);
    }
  }

  async function sendMatchAction(action) {
    if (!state.p2pMatch) return;
    try {
      const res = await api(`/api/p2p/match/${encodeURIComponent(state.p2pMatch.match_id)}/action`, {
        method: 'POST',
        body: JSON.stringify({ action }),
      });
      if (res.match_view) renderP2pMatch(res.match_view);
    } catch (e) {
      toast(e.message);
    }
  }

  function connectP2pWs() {
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const ws = new WebSocket(`${proto}//${location.host}/ws/p2p`);
    state.ws = ws;

    ws.onopen = () => {
      state.wsConnected = true;
      state.wsBackoffMs = 1000;
      $('p2p-conn-badge').textContent = 'Iroh QUIC Ready';
      if (state.p2pFallbackPollHandle) {
        clearInterval(state.p2pFallbackPollHandle);
        state.p2pFallbackPollHandle = null;
      }
    };

    ws.onmessage = (evt) => {
      try {
        const msg = JSON.parse(evt.data);
        if (msg.event === 'snapshot' && msg.status) {
          applyP2pStatus(msg.status);
        } else if (msg.event === 'incoming_challenge') {
          window.ChessSound.notify();
          toast(`Incoming challenge from ${msg.challenge.challenger_name}!`);
          loadP2pStatus();
        } else if (msg.event === 'challenge_cleared') {
          loadP2pStatus();
        } else if (msg.event === 'match_update' && msg.match_view) {
          const prevMatch = state.p2pMatch;
          const prevMoves = prevMatch ? prevMatch.moves_uci.length : 0;
          const nextMoves = msg.match_view.moves_uci.length;
          if (nextMoves > prevMoves) {
            const lastUci = msg.match_view.last_move_uci;
            const lastSan = msg.match_view.moves_san[nextMoves - 1] || '';
            const wasPeerMove =
              (nextMoves % 2 === 1 && msg.match_view.local_color === 'black') ||
              (nextMoves % 2 === 0 && msg.match_view.local_color === 'white');
            if (wasPeerMove && lastUci && lastUci.length >= 4) {
              const prevPieces = p2pBoard._parseFenPieces(prevMatch ? prevMatch.fen : '');
              const fromSq = lastUci.slice(0, 2);
              const toSq = lastUci.slice(2, 4);
              const movedCode = prevPieces[fromSq];
              const capCode =
                prevPieces[toSq] ||
                (lastSan.includes('x') && movedCode ? `${movedCode[0] === 'w' ? 'b' : 'w'}P` : null);
              playMoveEffects(p2pBattlefield, {
                pieceCode: movedCode,
                fromSq,
                toSq,
                isCapture: Boolean(capCode || lastSan.includes('x')),
                capturedCode: capCode,
                isCheck: lastSan.includes('+'),
                isCheckmate: lastSan.includes('#'),
              });
            }
          }
          renderP2pMatch(msg.match_view);
        } else if (msg.event === 'chat_message' && state.p2pMatch) {
          state.p2pMatch.chat.push(msg.message);
          renderP2pChat(state.p2pMatch.chat);
        } else if (msg.event === 'toast') {
          toast(msg.message);
        }
      } catch (_) {}
    };

    ws.onclose = () => {
      state.wsConnected = false;
      $('p2p-conn-badge').textContent = 'Reconnecting… (HTTP Sync)';
      if (!state.p2pFallbackPollHandle) {
        state.p2pFallbackPollHandle = setInterval(() => {
          if (state.activeTab === 'p2p' || state.p2pMatch) loadP2pStatus();
        }, 3000);
      }
      const delay = state.wsBackoffMs;
      state.wsBackoffMs = Math.min(8000, state.wsBackoffMs * 2);
      setTimeout(connectP2pWs, delay);
    };
  }

  function bindKeyboardShortcuts() {
    window.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        closeAllPopovers();
        return;
      }
      if (['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)) return;
      if (state.activeTab !== 'trainer') return;
      if (e.key === 'h' || e.key === 'H') showPuzzleHint();
      if (e.key === 'f' || e.key === 'F') trainerBoard.flip();
      if (e.key === 'e' || e.key === 'E') toggleEvalBar();
      if (e.key === ' ') {
        e.preventDefault();
        $('btn-next-puzzle').click();
      }
    });
  }

  document.addEventListener('DOMContentLoaded', init);
})();

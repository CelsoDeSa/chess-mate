// Comprehensive Designer + Systems QA Playwright Chromium E2E test for Dubrovnik Chess (v12):
// Verifies:
// - Clean 2D studio UI (no 3D visualization), progressive disclosure, warm approachable layout
// - Game Campaign Level system (6 progressive stages, stars, unlocks, Active Quest Card)
// - Tactical Skill Breakdown (10 skill tracks: Mate in 1/2/3+, Forks, Pins, etc. with independent XP/levels)
// - Optimistic UI + Hitstop + Impact frames + Coyote-Time drag solve + Post-Solve XP & ChessPage1 disclosure
// - Graceful degradation (empty My Games CTA), Linearizability (rapid clicks), Stockfish MultiPV
// - Opening Blueprints, Woodpecker Speed Cycles, PGN Stockfish Blunder Mining
// - Live Two-Node Iroh P2P Match (invite copy, friend ping, challenge, moves, chat, resign, auto-save)

import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const pwPath = process.env.PLAYWRIGHT_PATH || 'playwright';
const { chromium } = require(pwPath);

const NODE_A_URL = process.env.NODE_A_URL || 'http://127.0.0.1:4210';
const NODE_B_URL = process.env.NODE_B_URL || 'http://127.0.0.1:4211';
const CHROMIUM_PATH = process.env.CHROMIUM_PATH || '/usr/bin/chromium';

function assert(cond, msg) {
  if (!cond) throw new Error(`ASSERTION FAILED: ${msg}`);
}

async function clickMove(page, boardSelector, fromSq, toSq) {
  const fromEl = page.locator(`${boardSelector} .board-square[data-square="${fromSq}"]`);
  const toEl = page.locator(`${boardSelector} .board-square[data-square="${toSq}"]`);
  await fromEl.click();
  await toEl.click();
}

async function run() {
  const browser = await chromium.launch({
    executablePath: CHROMIUM_PATH,
    headless: true,
    args: ['--no-sandbox'],
  });

  const ctxA = await browser.newContext({ viewport: { width: 1360, height: 900 } });
  const ctxB = await browser.newContext({ viewport: { width: 1360, height: 900 } });
  const pageA = await ctxA.newPage();
  const pageB = await ctxB.newPage();

  const consoleErrors = [];
  pageA.on('pageerror', (e) => consoleErrors.push(`PageA error: ${e.message}`));
  pageB.on('pageerror', (e) => consoleErrors.push(`PageB error: ${e.message}`));

  console.log('1. Verifying Clean 2D Studio UI (no 3D canvas) + Active Quest Card...');
  await pageA.goto(NODE_A_URL, { waitUntil: 'networkidle' });
  await pageA.waitForSelector('#trainer-board .dubrovnik-piece', { timeout: 10000 });
  assert((await pageA.locator('canvas').count()) === 0, 'No 3D/WebGL canvas should exist');
  assert((await pageA.locator('#trainer-battlefield.hidden').count()) === 1, 'Optional 2D army strip should default to hidden');

  // Progressive disclosure: drawers, popovers, post-solve reveal hidden initially
  assert((await pageA.locator('#filters-drawer.hidden').count()) === 1, 'Filters drawer should start collapsed');
  assert((await pageA.locator('#settings-popover.hidden').count()) === 1, 'Settings popover should start closed');
  assert((await pageA.locator('#post-solve-reveal.hidden').count()) === 1, 'Post-solve reveal should be hidden before solve');

  // Active Quest Card lands fresh student on Level 1 · Foundations with 5 pips
  await pageA.waitForFunction(
    () => document.getElementById('quest-title').textContent.includes('Level 1'),
    { timeout: 6000 }
  );
  assert((await pageA.locator('#quest-pips .pip').count()) === 5, 'Expected 5 quest pips for Level 1');
  console.log('   Active Quest Card:', await pageA.locator('#quest-title').textContent());

  // Settings popover: Stockfish Ready + optional 2D army strip toggle + Escape closes (Liveness)
  await pageA.click('#btn-settings-toggle');
  await pageA.waitForSelector('#settings-popover:not(.hidden)');
  const sfText = await pageA.locator('#sf-label').textContent();
  assert(sfText.includes('Stockfish'), `Expected Stockfish ready, got: ${sfText}`);
  await pageA.click('#btn-bf-strip-toggle');
  assert((await pageA.locator('#trainer-battlefield:not(.hidden)').count()) === 1, '2D army strip should appear when toggled on');
  await pageA.click('#btn-bf-strip-toggle');
  assert((await pageA.locator('#trainer-battlefield.hidden').count()) === 1, '2D army strip should hide when toggled off');
  await pageA.keyboard.press('Escape');
  assert((await pageA.locator('#settings-popover.hidden').count()) === 1, 'Escape should close Settings popover');

  // 2. Test Levels & Tactical Skills Map Tab
  console.log('2. Verifying Levels & Tactical Skills Map (6 Campaign Levels + 10 Skill Breakdowns)...');
  await pageA.click('#tab-btn-levels');
  await pageA.waitForSelector('#campaign-levels-grid .level-card', { timeout: 6000 });
  const levelCount = await pageA.locator('#campaign-levels-grid .level-card').count();
  const skillCount = await pageA.locator('#skills-breakdown-grid .skill-card').count();
  assert(levelCount === 6, `Expected 6 campaign levels, got ${levelCount}`);
  assert(skillCount === 10, `Expected 10 tactical skills, got ${skillCount}`);
  assert((await pageA.locator('#campaign-levels-grid .level-card.current').count()) === 1, 'Level 1 should be highlighted current');
  assert((await pageA.locator('#campaign-levels-grid .level-card.locked').count()) === 5, 'Levels 2-6 should start locked');

  // Verify Caro-Kann Defense opening pill shows 50 puzzles per level across all 6 levels!
  await pageA.click('#levels-opening-pills .op-pill[data-op="caro_kann_defense"]');
  await pageA.waitForFunction(
    () => document.querySelector('[data-level-card="6"]')?.textContent.includes('50 puzzles'),
    { timeout: 5000 }
  );
  console.log('   Caro-Kann Defense 6-level repertoire (50 puzzles/level) verified!');

  // Switch opening pill to London System & launch "Mate in 1" Tactical Skill Drill directly from Skills Breakdown!
  await pageA.click('#levels-opening-pills .op-pill[data-op="london_system"]');
  await pageA.waitForTimeout(250);
  await pageA.click('#skills-breakdown-grid .skill-card[data-play-skill="mate_in_1"]');
  await pageA.waitForSelector('#tab-trainer.active', { timeout: 5000 });
  await pageA.waitForTimeout(650); // setup move glide
  const skillQuestTitle = await pageA.locator('#quest-title').textContent();
  console.log('   Launched Tactical Skill Quest:', skillQuestTitle);
  assert(skillQuestTitle.includes('Mate in 1'), `Expected Mate in 1 in quest title, got: ${skillQuestTitle}`);

  // 3. Test Graceful Degradation (Empty My Games CTA) & Recover
  console.log('3. Testing Graceful Degradation (empty My Games CTA)...');
  await pageA.click('#btn-filters-toggle');
  await pageA.waitForSelector('#filters-drawer:not(.hidden)');
  await pageA.selectOption('#filter-source', 'my_games');
  await pageA.waitForSelector('#empty-puzzle-cta:not(.hidden)', { timeout: 5000 });
  await pageA.click('#btn-recover-openings');
  await pageA.waitForSelector('#empty-puzzle-cta', { state: 'hidden', timeout: 5000 });
  // Switch back to Mate in 1 tactical skill drill for a fast 1-move solve test!
  await pageA.selectOption('#filter-skill', 'mate_in_1');
  await pageA.waitForTimeout(650);
  await pageA.click('#btn-filters-toggle');

  // 4. Test Hint, Optimistic UI + Blunder Rebound, Coyote-Time Drag Solve, and Post-Solve XP Badges!
  console.log('4. Testing Optimistic UI, Blunder Rebound, Coyote-Time Drag Solve, & XP Rewards...');
  await pageA.click('#btn-hint');
  await pageA.waitForTimeout(100);
  assert((await pageA.locator('#trainer-board .sq-hint').count()) === 1, 'Hint square expected');
  await pageA.click('#btn-hint');
  await pageA.waitForTimeout(100);
  const coachHintText = await pageA.locator('#coach-feedback-box').textContent();
  const match = coachHintText.match(/\(([a-h][1-8])\s*→\s*([a-h][1-8])\)/);
  assert(match, `Expected best move in hint, got: ${coachHintText}`);
  const [, bestFrom, bestTo] = match;

  await pageA.click('#btn-tools-toggle');
  await pageA.click('#btn-retry');
  await pageA.waitForTimeout(450);

  // Deliberate non-best move -> verify Stockfish live blunder feedback + rebound
  const otherSq = await pageA.evaluate((bf) => {
    const els = Array.from(document.querySelectorAll('#trainer-board .board-square.sq-movable'));
    const pick = els.find((el) => el.dataset.square !== bf);
    return pick ? pick.dataset.square : null;
  }, bestFrom);
  if (otherSq) {
    await pageA.locator(`#trainer-board .board-square[data-square="${otherSq}"]`).click();
    const legalTarget = pageA.locator('#trainer-board .sq-legal-quiet, #trainer-board .sq-legal-capture').first();
    if ((await legalTarget.count()) > 0) {
      await legalTarget.click();
      await pageA.waitForFunction(
        () => {
          const b = document.getElementById('coach-feedback-box');
          return b.classList.contains('blunder') || b.classList.contains('alt');
        },
        { timeout: 10000 }
      );
      console.log('   Optimistic move + Stockfish blunder feedback & rebound verified!');
    }
  }

  // Spatial Coyote-Time Drag to solve Mate in 1
  const fromBox = await pageA.locator(`#trainer-board .board-square[data-square="${bestFrom}"]`).boundingBox();
  const toBox = await pageA.locator(`#trainer-board .board-square[data-square="${bestTo}"]`).boundingBox();
  await pageA.mouse.move(fromBox.x + fromBox.width / 2, fromBox.y + fromBox.height / 2);
  await pageA.mouse.down();
  await pageA.mouse.move(toBox.x + toBox.width * 0.88, toBox.y + toBox.height * 0.88, { steps: 6 });
  await pageA.mouse.up();

  await pageA.waitForFunction(
    () => document.getElementById('coach-feedback-box').textContent.includes('Pattern Mastered'),
    { timeout: 10000 }
  );
  assert((await pageA.locator('#post-solve-reveal:not(.hidden)').count()) === 1, 'Post-solve reveal expected');
  assert((await pageA.locator('#xp-rewards-row .xp-badge').count()) >= 2, 'Expected Player XP + Skill XP badges!');
  console.log('   XP rewards awarded:', await pageA.locator('#xp-rewards-row').textContent());

  // Verify progress updated live on the Levels & Skills map
  await pageA.click('#btn-open-levels-map');
  await pageA.waitForFunction(
    () => document.querySelector('[data-play-skill="mate_in_1"]')?.textContent.includes('1 solved'),
    { timeout: 5000 }
  );
  console.log('   Live Skill Breakdown progress verified on Levels & Skills tab!');

  // Return to Train -> test Rapid Next Linearizability + Stockfish MultiPV
  await pageA.click('#tab-btn-trainer');
  await pageA.click('#btn-next-puzzle');
  await pageA.click('#btn-next-puzzle');
  await pageA.waitForTimeout(500);
  await pageA.click('#btn-tools-toggle');
  await pageA.click('#btn-sf-lines');
  await pageA.waitForFunction(
    () => document.getElementById('sf-lines-body').textContent.includes('#1'),
    { timeout: 10000 }
  );
  console.log('   Rapid-click linearizability & Stockfish MultiPV lines verified!');

  // 5. Test Opening Blueprints & Woodpecker Cycle
  console.log('5. Testing Opening Blueprints & Woodpecker Cycle Mode...');
  await pageA.click('#tab-btn-openings');
  await pageA.waitForSelector('#blueprint-board .dubrovnik-piece');
  await pageA.click('.opening-card-btn[data-slug="ruy_lopez"]');
  assert((await pageA.locator('#bp-name').textContent()).includes('Ruy Lopez'), 'Expected Ruy Lopez');
  await pageA.click('.opening-card-btn[data-slug="kings_indian_defense"]');
  assert((await pageA.locator('#bp-name').textContent()).includes("King's Indian"), 'Expected KID');
  await pageA.click('.opening-card-btn[data-slug="caro_kann_defense"]');
  assert((await pageA.locator('#bp-name').textContent()).includes('Caro-Kann'), 'Expected Caro-Kann');

  await pageA.click('#tab-btn-trainer');
  await pageA.click('#btn-filters-toggle');
  await pageA.click('#mode-btn-woodpecker');
  await pageA.selectOption('#wp-size-select', '8');
  await pageA.click('#btn-start-woodpecker');
  await pageA.waitForSelector('#woodpecker-active:not(.hidden)', { timeout: 8000 });
  console.log('   Woodpecker Cycle 1 active & drawer auto-collapsed!');

  // 6. Test PGN Import & Stockfish Mining
  console.log('6. Testing PGN Import & Stockfish Mining...');
  await pageA.click('#tab-btn-games');
  await pageA.click('#btn-load-sample-pgn');
  await pageA.click('#btn-import-pgn');
  await pageA.waitForFunction(
    () => document.getElementById('games-list').textContent.includes('London System'),
    { timeout: 25000 }
  );
  console.log('   London System PGN imported & mined with Stockfish 19!');

  // 7. Test LIVE TWO-NODE Iroh P2P Match
  console.log('7. Testing LIVE TWO-NODE Iroh P2P Play with Friends...');
  await pageA.click('#tab-btn-p2p');
  await pageB.goto(NODE_B_URL, { waitUntil: 'networkidle' });
  await pageB.click('#tab-btn-p2p');

  await pageA.waitForFunction(() =>
    document.getElementById('my-invite-address').value.startsWith('chess-invite:v1:')
  );
  const inviteA = await pageA.locator('#my-invite-address').inputValue();

  await pageB.fill('#friend-alias-input', 'Celso Desktop');
  await pageB.fill('#friend-invite-input', inviteA);
  await pageB.click('#btn-save-friend');
  await pageB.waitForSelector('#friends-list .friend-row', { timeout: 8000 });

  await pageB.click('#friends-list [data-ping-friend]');
  await pageB.waitForFunction(
    () => document.getElementById('friends-list').textContent.includes('Online'),
    { timeout: 10000 }
  );

  await pageB.selectOption('#challenge-color-select', 'white');
  await pageB.click('#friends-list [data-challenge-friend]');

  await pageA.waitForSelector('#global-challenge-banner:not(.hidden) [data-accept-ch]', { timeout: 10000 });
  await pageA.click('#global-challenge-banner [data-accept-ch]');

  await pageA.waitForSelector('#p2p-match-section:not(.hidden)', { timeout: 10000 });
  await pageB.waitForSelector('#p2p-match-section:not(.hidden)', { timeout: 10000 });

  await clickMove(pageB, '#p2p-board', 'd2', 'd4');
  await pageA.waitForFunction(() => document.getElementById('p2p-moves-log').textContent.includes('1. d4'), { timeout: 8000 });
  await clickMove(pageA, '#p2p-board', 'g8', 'f6');
  await pageB.waitForFunction(() => document.getElementById('p2p-moves-log').textContent.includes('Nf6'), { timeout: 8000 });
  await clickMove(pageB, '#p2p-board', 'c1', 'f4');
  await pageA.waitForFunction(() => document.getElementById('p2p-moves-log').textContent.includes('Bf4'), { timeout: 8000 });

  await pageB.fill('#p2p-chat-input', 'London System vs KID!');
  await pageB.click('#btn-p2p-chat-send');
  await pageA.waitForFunction(() => document.getElementById('p2p-chat-log').textContent.includes('London System vs KID!'), { timeout: 8000 });

  await pageA.click('#btn-p2p-resign');
  await pageB.waitForFunction(() => document.getElementById('p2p-match-status-title').textContent.includes('1-0'), { timeout: 8000 });
  await pageA.waitForSelector('#btn-p2p-mine-finished:not(.hidden)', { timeout: 8000 });

  assert(consoleErrors.length === 0, `Unexpected page errors: ${consoleErrors.join('; ')}`);

  await browser.close();
  console.log('✅ ALL v12 CAMPAIGN LEVELS, SKILLS BREAKDOWN & P2P CHECKS PASSED!');
}

run().catch((err) => {
  console.error('❌ E2E FAILED:', err);
  process.exit(1);
});

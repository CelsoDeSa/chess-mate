// Side-View Miniature Battlefield Diorama Engine (active when Plastic Army piece set is selected)
// Shows real unit traversal (marching soldiers, rolling tanks, revving motorcycles, hovering chopper snipers)
// and live combat engagements (muzzle flashes, tracers, tank shells, sniper beams, explosions, hitstop & shake).

window.BattlefieldView = class BattlefieldView {
  constructor(containerEl) {
    this.container = containerEl;
    this.seq = 0;
    this.timers = [];
    this.reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    // Natural horizontal facing direction of each sliced army PNG: 1 = faces right, -1 = faces left
    this.NATURAL_FACING = {
      wP: 1, wR: 1, wN: 1, wB: 1, wQ: 1, wK: 1,
      bP: 1, bR: 1, bN: -1, bB: 1, bQ: 1, bK: -1,
    };

    this.ROLE_NAMES = {
      P: 'Infantry',
      R: 'Tank',
      N: 'Moto Scout',
      B: 'Sniper',
      Q: 'Heli Sniper',
      K: 'General',
    };

    this._buildDom();
    this.renderStandby();
  }

  _buildDom() {
    this.container.innerHTML = `
      <div class="bf-stage">
        <div class="bf-sky-fx"></div>
        <div class="bf-units-layer"></div>
        <div class="bf-fx-layer"></div>
        <div class="bf-hud">
          <span class="bf-badge">SIDE-VIEW BATTLEFIELD</span>
          <span class="bf-caption">Tan Army vs Olive Army — Standby</span>
        </div>
      </div>
    `;
    this.stageEl = this.container.querySelector('.bf-stage');
    this.unitsLayer = this.container.querySelector('.bf-units-layer');
    this.fxLayer = this.container.querySelector('.bf-fx-layer');
    this.captionEl = this.container.querySelector('.bf-caption');
  }

  _clearAll() {
    this.timers.forEach((t) => clearTimeout(t));
    this.timers = [];
    this.unitsLayer.innerHTML = '';
    this.fxLayer.innerHTML = '';
    this.stageEl.classList.remove('bf-shake', 'bf-flash');
  }

  _after(ms, fn) {
    const mySeq = this.seq;
    const id = setTimeout(() => {
      if (mySeq !== this.seq) return;
      fn();
    }, ms);
    this.timers.push(id);
  }

  _isArmyActive() {
    return window.DubrovnikPieces && window.DubrovnikPieces.getSet() === 'army';
  }

  setVisible(visible) {
    this.container.classList.toggle('hidden', !visible);
  }

  _createUnit(pieceCode, sideDir) {
    const role = pieceCode[1];
    const nat = this.NATURAL_FACING[pieceCode] || 1;
    const flip = sideDir === nat ? 1 : -1;
    const isAir = role === 'Q';

    const wrap = document.createElement('div');
    wrap.className = `bf-unit bf-role-${role.toLowerCase()} ${isAir ? 'bf-air' : 'bf-ground'}`;
    wrap.style.setProperty('--facing', String(flip));

    const img = document.createElement('img');
    img.src = `/pieces/army/${pieceCode}.png`;
    img.alt = pieceCode;
    img.draggable = false;
    wrap.appendChild(img);
    this.unitsLayer.appendChild(wrap);
    return wrap;
  }

  renderStandby(caption = 'Tan Army vs Olive Army — Ready') {
    this.seq++;
    this._clearAll();
    this.captionEl.textContent = caption;

    const wSold = this._createUnit('wP', 1);
    wSold.style.left = '14%';
    wSold.classList.add('bf-idle');

    const wTank = this._createUnit('wR', 1);
    wTank.style.left = '27%';
    wTank.classList.add('bf-idle');

    const bTank = this._createUnit('bR', -1);
    bTank.style.left = '73%';
    bTank.classList.add('bf-idle');

    const bSold = this._createUnit('bP', -1);
    bSold.style.left = '86%';
    bSold.classList.add('bf-idle');
  }

  _spawnDust(xPct, yPct, count = 4, delayStep = 85) {
    if (this.reducedMotion) return;
    for (let i = 0; i < count; i++) {
      this._after(i * delayStep, () => {
        const d = document.createElement('div');
        d.className = 'bf-dust';
        d.style.left = `${xPct + (Math.random() * 6 - 3)}%`;
        d.style.bottom = `${yPct + (Math.random() * 5)}%`;
        this.fxLayer.appendChild(d);
        this._after(520, () => d.remove());
      });
    }
  }

  _spawnMuzzleFlash(xPct, bottomPct) {
    const f = document.createElement('div');
    f.className = 'bf-muzzle';
    f.style.left = `${xPct}%`;
    f.style.bottom = `${bottomPct}%`;
    this.fxLayer.appendChild(f);
    this._after(130, () => f.remove());
  }

  _spawnTracer(x1Pct, bottom1Pct, x2Pct, bottom2Pct, kind = 'bullet') {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 100 100');
    svg.setAttribute('preserveAspectRatio', 'none');
    svg.classList.add('bf-tracer-svg');

    const line = document.createElementNS('http://www.w3.org/2000/svg', 'line');
    line.setAttribute('x1', String(x1Pct));
    line.setAttribute('y1', String(100 - bottom1Pct));
    line.setAttribute('x2', String(x2Pct));
    line.setAttribute('y2', String(100 - bottom2Pct));
    line.classList.add('bf-tracer-line', `bf-tracer-${kind}`);
    svg.appendChild(line);

    this.fxLayer.appendChild(svg);
    this._after(kind === 'sniper' ? 320 : 210, () => svg.remove());
  }

  _spawnExplosion(xPct, bottomPct, big = false) {
    const exp = document.createElement('div');
    exp.className = `bf-explosion ${big ? 'bf-explosion-big' : ''}`;
    exp.style.left = `${xPct}%`;
    exp.style.bottom = `${bottomPct}%`;
    this.fxLayer.appendChild(exp);
    this._after(520, () => exp.remove());

    // Flying sparks/debris
    if (!this.reducedMotion) {
      const n = big ? 8 : 5;
      for (let i = 0; i < n; i++) {
        const sp = document.createElement('div');
        sp.className = 'bf-spark';
        sp.style.left = `${xPct}%`;
        sp.style.bottom = `${bottomPct}%`;
        const angle = (Math.PI * 2 * i) / n + (Math.random() * 0.4);
        const dist = (big ? 36 : 24) + Math.random() * 18;
        sp.style.setProperty('--dx', `${Math.cos(angle) * dist}px`);
        sp.style.setProperty('--dy', `${Math.sin(angle) * dist}px`);
        this.fxLayer.appendChild(sp);
        this._after(460, () => sp.remove());
      }
    }
  }

  _shakeStage(flash = false) {
    if (this.reducedMotion) return;
    this.stageEl.classList.remove('bf-shake', 'bf-flash');
    void this.stageEl.offsetWidth;
    this.stageEl.classList.add('bf-shake');
    if (flash) this.stageEl.classList.add('bf-flash');
    this._after(260, () => this.stageEl.classList.remove('bf-shake', 'bf-flash'));
  }

  /**
   * Plays either a quiet tactical move (walking / driving / flying across the battlefield)
   * OR a full combat engagement with shooting, tracers, explosions, and real piece sounds!
   */
  playMove({ pieceCode, fromSq, toSq, isCapture, capturedCode, isCheck, isCheckmate, silent = false }) {
    if (!this._isArmyActive() || !pieceCode) return;

    this.seq++;
    this._clearAll();

    const isWhite = pieceCode[0] === 'w';
    const role = pieceCode[1];
    const armyLabel = isWhite ? 'Tan' : 'Olive';
    const roleName = this.ROLE_NAMES[role] || 'Unit';
    const moveDir = isWhite ? 1 : -1;

    if (!isCapture) {
      // ==================== QUIET MOVE: MARCH / DRIVE / FLY ====================
      const verb =
        role === 'P' ? 'marches'
        : role === 'R' ? 'rolls forward'
        : role === 'N' ? 'speeds'
        : role === 'B' ? 'repositions'
        : role === 'Q' ? 'swoops'
        : 'advances';

      this.captionEl.textContent = `${armyLabel} ${roleName} ${verb} ${fromSq} → ${toSq}${isCheck ? ' · CHECK!' : ''}`;
      if (!silent) window.ChessSound.armyMove(role);

      const unit = this._createUnit(pieceCode, moveDir);
      const startX = isWhite ? 18 : 82;
      const endX = isWhite ? 66 : 34;
      unit.style.left = `${startX}%`;

      // Piece-specific gait / vehicle kinematic class
      const gaitClass =
        role === 'P' ? 'bf-walk'
        : role === 'R' ? 'bf-roll'
        : role === 'N' ? 'bf-moto'
        : role === 'B' ? 'bf-creep'
        : role === 'Q' ? 'bf-fly'
        : 'bf-march';
      unit.classList.add(gaitClass);

      // Force layout then glide smoothly across the diorama terrain
      void unit.offsetWidth;
      unit.style.transition = `left ${role === 'N' || role === 'Q' ? 460 : 580}ms cubic-bezier(0.22, 1, 0.36, 1)`;
      unit.style.left = `${endX}%`;

      if (role !== 'Q') {
        this._spawnDust(isWhite ? startX + 8 : startX - 8, 13, 4, 95);
        this._spawnDust(isWhite ? 45 : 55, 13, 3, 110);
      } else {
        // Rotor downwash ripples on the dirt below the helicopter
        this._spawnDust(50, 11, 5, 80);
      }

      this._after(620, () => {
        unit.classList.remove(gaitClass);
        unit.classList.add('bf-idle');
      });
      return;
    }

    // ==================== CAPTURE: LIVE SHOOTING & COMBAT ENGAGEMENT! ====================
    const targetCode = capturedCode || (isWhite ? 'bP' : 'wP');
    const targetName = this.ROLE_NAMES[targetCode[1]] || 'Target';
    const enemyLabel = isWhite ? 'Olive' : 'Tan';
    this.captionEl.textContent = `⚔ ${armyLabel} ${roleName} engages ${enemyLabel} ${targetName} on ${toSq}!`;

    const attStartX = isWhite ? 14 : 86;
    const attFireX = role === 'Q' ? (isWhite ? 32 : 68) : (isWhite ? 26 : 74);
    const defX = isWhite ? 76 : 24;

    const attacker = this._createUnit(pieceCode, moveDir);
    const defender = this._createUnit(targetCode, -moveDir);
    attacker.style.left = `${attStartX}%`;
    defender.style.left = `${defX}%`;
    defender.classList.add('bf-idle');

    // Approach into firing stance
    void attacker.offsetWidth;
    attacker.style.transition = 'left 210ms cubic-bezier(0.22, 1, 0.36, 1)';
    attacker.style.left = `${attFireX}%`;

    const muzzleX = isWhite ? attFireX + 9 : attFireX - 9;
    const muzzleY = role === 'Q' ? 56 : role === 'R' ? 36 : 32;
    const targetY = targetCode[1] === 'Q' ? 56 : 28;

    // Vary rifle volley between 2 or 3 shots so firefights feel organic
    const volleyCount = role === 'P' ? (Math.random() < 0.65 ? 3 : 2) : role === 'N' ? 4 : role === 'Q' ? 2 : 1;

    if (!silent) window.ChessSound.armyAttack(role, volleyCount);

    // Fire weapon choreography!
    this._after(140, () => {
      if (role === 'P') {
        // Assault rifle burst
        for (let i = 0; i < volleyCount; i++) {
          this._after(i * 90, () => {
            attacker.classList.add('bf-recoil');
            this._spawnMuzzleFlash(muzzleX, muzzleY);
            this._spawnTracer(muzzleX, muzzleY, defX, targetY + (Math.random() * 8 - 4), 'bullet');
            this._after(75, () => attacker.classList.remove('bf-recoil'));
          });
        }
      } else if (role === 'B') {
        // Sniper: scope glint -> laser-crisp supersonic shot!
        this._spawnMuzzleFlash(muzzleX, muzzleY + 2);
        this._after(110, () => {
          attacker.classList.add('bf-recoil');
          this._spawnMuzzleFlash(muzzleX, muzzleY);
          this._spawnTracer(muzzleX, muzzleY, defX, targetY, 'sniper');
          this._after(120, () => attacker.classList.remove('bf-recoil'));
        });
      } else if (role === 'R') {
        // Tank main cannon blast!
        attacker.classList.add('bf-recoil-heavy');
        this._spawnMuzzleFlash(muzzleX, muzzleY);
        this._spawnTracer(muzzleX, muzzleY, defX, targetY, 'cannon');
        this._spawnDust(attFireX, 12, 4, 40);
        this._after(180, () => attacker.classList.remove('bf-recoil-heavy'));
      } else if (role === 'N') {
        // Motorcycle drive-by strafe!
        attacker.classList.add('bf-moto');
        attacker.style.transition = 'left 340ms ease-out';
        attacker.style.left = `${isWhite ? 48 : 52}%`;
        for (let i = 0; i < 4; i++) {
          this._after(i * 65, () => {
            const curX = isWhite ? attFireX + 6 + i * 5 : attFireX - 6 - i * 5;
            this._spawnMuzzleFlash(curX, 30);
            this._spawnTracer(curX, 30, defX, targetY + (Math.random() * 10 - 5), 'bullet');
          });
        }
      } else if (role === 'Q') {
        // Helicopter sniper hovering overhead & firing diagonal bursts down!
        attacker.classList.add('bf-fly');
        for (let i = 0; i < 2; i++) {
          this._after(i * 140, () => {
            this._spawnMuzzleFlash(muzzleX, muzzleY);
            this._spawnTracer(muzzleX, muzzleY, defX, targetY, 'sniper');
          });
        }
      } else if (role === 'K') {
        // General calls in an orbital/artillery shell from top of sky straight onto defender!
        this._after(140, () => {
          this._spawnTracer(defX - moveDir * 14, 96, defX, targetY, 'cannon');
        });
      }
    });

    // Hitstop + Explosion Impact Frame + Target Elimination!
    const impactDelay = role === 'R' || role === 'K' || role === 'Q' ? 370 : role === 'B' ? 310 : 340;
    this._after(impactDelay, () => {
      const isHeavy = role === 'R' || role === 'K' || role === 'Q' || isCheckmate;
      this._spawnExplosion(defX, targetY, isHeavy);
      this._shakeStage(true);
      defender.classList.add('bf-hit');
      this._after(110, () => {
        defender.classList.add('bf-eliminated');
      });
      this._after(360, () => {
        attacker.classList.remove('bf-moto', 'bf-fly');
        attacker.classList.add('bf-idle');
        if (isCheckmate) {
          this.captionEl.textContent = `🏆 CHECKMATE! ${armyLabel} Army secures the field!`;
        }
      });
    });
  }

  playBlunderAmbush(attackerCode) {
    if (!this._isArmyActive() || !attackerCode) return;
    this.seq++;
    this._clearAll();

    const isWhite = attackerCode[0] === 'w';
    const enemySniper = isWhite ? 'bB' : 'wB';
    const attX = isWhite ? 32 : 68;
    const defX = isWhite ? 74 : 26;

    this.captionEl.textContent = '⚠ Enemy ambush! Your unit pulls back under fire.';
    window.ChessSound.armyCounterFire();

    const att = this._createUnit(attackerCode, isWhite ? 1 : -1);
    const enemy = this._createUnit(enemySniper, isWhite ? -1 : 1);
    att.style.left = `${attX}%`;
    enemy.style.left = `${defX}%`;

    this._after(50, () => {
      this._spawnMuzzleFlash(isWhite ? defX - 8 : defX + 8, 32);
      this._spawnTracer(isWhite ? defX - 8 : defX + 8, 32, attX, 30, 'red');
      this._shakeStage(false);
      att.classList.add('bf-hit');
      att.style.transition = 'left 260ms ease-out';
      att.style.left = `${isWhite ? 14 : 86}%`;
    });
  }

  playVictory(winnerColor = 'white') {
    if (!this._isArmyActive()) return;
    this.seq++;
    this._clearAll();
    const generalCode = winnerColor === 'black' ? 'bK' : 'wK';
    const armyName = winnerColor === 'black' ? 'Olive' : 'Tan';
    this.captionEl.textContent = `★ ${armyName} General claims victory on the battlefield!`;

    const gen = this._createUnit(generalCode, winnerColor === 'black' ? -1 : 1);
    gen.style.left = '50%';
    gen.classList.add('bf-victory-hop');
    this._spawnExplosion(28, 65, false);
    this._after(160, () => this._spawnExplosion(72, 68, false));
  }
};

// Interactive 2D Dubrovnik Chess Board
// Engineered with:
// - Optimistic UI move placement & snapshot rollback
// - Coyote time: spatial magnetic drop tolerance, temporal click/drag grace, and pre-unlock input buffering
// - Tactile impact frames (capture shockwave, check pulse, blunder shake, victory glow)
// - Smooth piece glide animations for opponent moves & P2P updates
// - Information scent (.sq-movable hover lift, legal dots, capture rings, right-click calculation arrows)

window.DubrovnikBoard = class DubrovnikBoard {
  constructor(containerEl, opts = {}) {
    this.container = containerEl;
    this._svgUid = 'b' + Math.random().toString(36).slice(2, 7);
    this.orientation = opts.orientation || 'white';
    this.interactive = opts.interactive !== false;
    this.onMove = opts.onMove || (() => {});
    this.fen = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
    this.pieces = {};
    this.legalDestinations = {};
    this.selectedSquare = null;
    this.lastMove = null;
    this.checkSquare = null;
    this.coachArrows = [];
    this.userArrows = [];
    this.userHighlights = new Set();
    this.hintSquare = null;
    this.dragState = null;
    this.rightDragFrom = null;
    this.allowedColor = null;

    // Coyote time: buffered piece selection when user clicks slightly before turn unlocks
    this.bufferedClick = null; // { sq, ts }
    this.COYOTE_BUFFER_MS = 280;
    this.COYOTE_CLICK_GRACE_MS = 220;

    this._buildDom();
    this._bindEvents();
  }

  _buildDom() {
    this.container.innerHTML = '';
    this.container.classList.add('chess-board-wrap');

    this.gridEl = document.createElement('div');
    this.gridEl.className = 'chess-board-grid';

    this.svgEl = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    this.svgEl.setAttribute('viewBox', '0 0 800 800');
    this.svgEl.classList.add('board-arrows-svg');

    this.promoEl = document.createElement('div');
    this.promoEl.className = 'promotion-picker hidden';

    this.container.appendChild(this.gridEl);
    this.container.appendChild(this.svgEl);
    this.container.appendChild(this.promoEl);
    this._renderSquares();
  }

  setOrientation(color) {
    const next = color === 'black' ? 'black' : 'white';
    if (this.orientation === next && this.squareEls) return;
    this.orientation = next;
    this._renderSquares();
    this._renderPieces();
    this._renderHighlights();
    this._renderArrows();
  }

  flip() {
    this.setOrientation(this.orientation === 'white' ? 'black' : 'white');
  }

  captureSnapshot() {
    return {
      fen: this.fen,
      pieces: { ...this.pieces },
      legalDestinations: this.legalDestinations,
      lastMove: this.lastMove ? { ...this.lastMove } : null,
      checkSquare: this.checkSquare,
      allowedColor: this.allowedColor,
    };
  }

  restoreSnapshot(snap, opts = {}) {
    if (!snap) return;
    this.fen = snap.fen;
    this.pieces = { ...snap.pieces };
    this.legalDestinations = snap.legalDestinations || {};
    this.lastMove = snap.lastMove ? { ...snap.lastMove } : null;
    this.checkSquare = snap.checkSquare || null;
    this.allowedColor = snap.allowedColor;
    this.selectedSquare = null;
    if (opts.coachArrows !== undefined) this.coachArrows = opts.coachArrows;
    this._hidePromotion();
    this._renderPieces();
    this._renderHighlights();
    this._renderArrows();
  }

  // Optimistic UI: immediately places a legal move locally (<16ms) before backend confirmation
  applyOptimisticMove(uci, moveInfo = null) {
    if (!uci || uci.length < 4) return;
    const from = uci.slice(0, 2);
    const to = uci.slice(2, 4);
    const promo = uci.length >= 5 ? uci[4].toUpperCase() : null;
    const movingCode = this.pieces[from];
    if (!movingCode) return;

    const wasCapture = Boolean(this.pieces[to] || (moveInfo && moveInfo.is_capture));

    // Handle en passant capture optimistically (pawn diagonal move to empty square)
    if (movingCode[1] === 'P' && from[0] !== to[0] && !this.pieces[to]) {
      const epSq = to[0] + from[1];
      delete this.pieces[epSq];
    }

    // Handle castling rook move optimistically
    if (movingCode[1] === 'K' && Math.abs(from.charCodeAt(0) - to.charCodeAt(0)) === 2) {
      const rank = from[1];
      if (to[0] === 'g') {
        this.pieces['f' + rank] = this.pieces['h' + rank];
        delete this.pieces['h' + rank];
      } else if (to[0] === 'c') {
        this.pieces['d' + rank] = this.pieces['a' + rank];
        delete this.pieces['a' + rank];
      }
    }

    delete this.pieces[from];
    this.pieces[to] = promo ? movingCode[0] + promo : movingCode;
    this.lastMove = { from, to };
    this.selectedSquare = null;
    this.hintSquare = null;
    this.coachArrows = [];
    this._renderPieces();
    this._renderHighlights();
    this._renderArrows();

    if (wasCapture) {
      this.triggerImpact('capture', to);
    }
  }

  // Smooth piece glide animation for setup moves & opponent replies (reduces perceived latency)
  animateGlide(fromSq, toSq, pieceCode, onDone) {
    const fromEl = this.squareEls[fromSq];
    const toEl = this.squareEls[toSq];
    if (!fromEl || !toEl || !pieceCode || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      if (onDone) onDone();
      return;
    }

    const boardRect = this.gridEl.getBoundingClientRect();
    const r1 = fromEl.getBoundingClientRect();
    const r2 = toEl.getBoundingClientRect();

    // Temporarily hide source piece while ghost glides
    const srcSlot = fromEl.querySelector('.piece-slot');
    if (srcSlot) srcSlot.style.opacity = '0';

    const ghost = document.createElement('div');
    ghost.className = 'move-glide-ghost';
    ghost.style.width = `${r1.width * 0.9}px`;
    ghost.style.height = `${r1.height * 0.9}px`;
    ghost.style.left = `${r1.left - boardRect.left + r1.width * 0.05}px`;
    ghost.style.top = `${r1.top - boardRect.top + r1.height * 0.05}px`;
    ghost.innerHTML = window.DubrovnikPieces.getSvg(pieceCode);
    this.container.appendChild(ghost);

    // Force layout flush then transition
    ghost.getBoundingClientRect();
    const dx = r2.left - r1.left;
    const dy = r2.top - r1.top;
    ghost.style.transform = `translate3d(${dx}px, ${dy}px, 0)`;

    let finished = false;
    const finish = () => {
      if (finished) return;
      finished = true;
      ghost.remove();
      if (srcSlot) srcSlot.style.opacity = '';
      if (onDone) onDone();
    };
    ghost.addEventListener('transitionend', finish, { once: true });
    setTimeout(finish, 175); // Liveness guarantee even if transitionend doesn't fire (hidden tab)
  }

  triggerImpact(kind, sq = null) {
    if (kind === 'victory') {
      this.container.classList.remove('impact-victory');
      void this.container.offsetWidth;
      this.container.classList.add('impact-victory');
      setTimeout(() => this.container.classList.remove('impact-victory'), 520);
      return;
    }
    if (!sq || !this.squareEls[sq]) return;
    const el = this.squareEls[sq];
    const cls =
      kind === 'capture' ? 'impact-capture' : kind === 'check' ? 'impact-check' : 'impact-shake';
    el.classList.remove(cls);
    void el.offsetWidth;
    el.classList.add(cls);
    setTimeout(() => el.classList.remove(cls), 280);
  }

  setPosition(fen, legalDestinations = {}, opts = {}) {
    this.fen = fen;
    this.pieces = this._parseFenPieces(fen);
    this.legalDestinations = legalDestinations || {};
    this.selectedSquare = null;
    this.hintSquare = null;
    if (opts.lastMove !== undefined) this.lastMove = opts.lastMove;
    if (opts.checkSquare !== undefined) this.checkSquare = opts.checkSquare;
    if (opts.allowedColor !== undefined) this.allowedColor = opts.allowedColor;
    if (opts.coachArrows !== undefined) {
      this.coachArrows = opts.coachArrows || [];
    } else if (opts.clearCoachArrows !== false) {
      this.coachArrows = [];
    }
    this.userArrows = [];
    this.userHighlights.clear();
    this._hidePromotion();
    this._renderPieces();
    this._renderHighlights();
    this._renderArrows();

    if (this.checkSquare && opts.animateCheck) {
      this.triggerImpact('check', this.checkSquare);
    }
    this._consumeBufferedClickIfValid();
  }

  setCoachArrows(arrows) {
    this.coachArrows = arrows || [];
    this._renderArrows();
  }

  setHintSquare(sq) {
    this.hintSquare = sq;
    this._renderHighlights();
  }

  setInteractive(flag) {
    this.interactive = !!flag;
    if (!this.interactive) {
      this.selectedSquare = null;
    }
    this._renderHighlights();
    if (this.interactive) {
      this._consumeBufferedClickIfValid();
    }
  }

  _consumeBufferedClickIfValid() {
    if (!this.interactive || !this.bufferedClick) return;
    const { sq, ts } = this.bufferedClick;
    this.bufferedClick = null;
    if (Date.now() - ts <= this.COYOTE_BUFFER_MS && this._canPickUp(sq)) {
      this.selectedSquare = sq;
      this._renderHighlights();
    }
  }

  _parseFenPieces(fen) {
    const map = {};
    const placement = (fen || '').split(' ')[0] || '';
    const ranks = placement.split('/');
    const files = 'abcdefgh';
    ranks.forEach((rankStr, rIdx) => {
      const rankNum = 8 - rIdx;
      let fIdx = 0;
      for (const ch of rankStr) {
        if (ch >= '1' && ch <= '8') {
          fIdx += parseInt(ch, 10);
        } else {
          map[files[fIdx] + rankNum] = window.DubrovnikPieces.fromFenChar(ch);
          fIdx++;
        }
      }
    });
    return map;
  }

  _squareOrder() {
    const files = this.orientation === 'white' ? ['a','b','c','d','e','f','g','h'] : ['h','g','f','e','d','c','b','a'];
    const ranks = this.orientation === 'white' ? [8,7,6,5,4,3,2,1] : [1,2,3,4,5,6,7,8];
    const list = [];
    for (let r = 0; r < 8; r++) {
      for (let f = 0; f < 8; f++) {
        list.push({
          sq: files[f] + ranks[r],
          file: files[f],
          rank: ranks[r],
          isLight: (files[f].charCodeAt(0) - 97 + ranks[r]) % 2 === 1,
          row: r,
          col: f,
        });
      }
    }
    return list;
  }

  _squareToCenter(sq) {
    const f = sq.charCodeAt(0) - 97;
    const r = parseInt(sq[1], 10) - 1;
    const col = this.orientation === 'white' ? f : 7 - f;
    const row = this.orientation === 'white' ? 7 - r : r;
    return { x: col * 100 + 50, y: row * 100 + 50 };
  }

  _renderSquares() {
    this.gridEl.innerHTML = '';
    this.squareEls = {};
    for (const item of this._squareOrder()) {
      const sqEl = document.createElement('div');
      sqEl.className = `board-square ${item.isLight ? 'sq-light' : 'sq-dark'}`;
      sqEl.dataset.square = item.sq;

      if (item.col === 0) {
        const rankLbl = document.createElement('span');
        rankLbl.className = 'coord-rank';
        rankLbl.textContent = item.rank;
        sqEl.appendChild(rankLbl);
      }
      if (item.row === 7) {
        const fileLbl = document.createElement('span');
        fileLbl.className = 'coord-file';
        fileLbl.textContent = item.file;
        sqEl.appendChild(fileLbl);
      }

      const pieceLayer = document.createElement('div');
      pieceLayer.className = 'piece-slot';
      sqEl.appendChild(pieceLayer);

      const marker = document.createElement('div');
      marker.className = 'move-marker';
      sqEl.appendChild(marker);

      this.gridEl.appendChild(sqEl);
      this.squareEls[item.sq] = sqEl;
    }
  }

  _renderPieces() {
    for (const [sq, el] of Object.entries(this.squareEls)) {
      const slot = el.querySelector('.piece-slot');
      const code = this.pieces[sq];
      if (code) {
        slot.innerHTML = window.DubrovnikPieces.getSvg(code);
        el.dataset.piece = code;
      } else {
        slot.innerHTML = '';
        delete el.dataset.piece;
      }
    }
  }

  _renderHighlights() {
    const legalTargets = new Map();
    if (this.selectedSquare && this.legalDestinations[this.selectedSquare]) {
      for (const mv of this.legalDestinations[this.selectedSquare]) {
        legalTargets.set(mv.to, mv);
      }
    }

    for (const [sq, el] of Object.entries(this.squareEls)) {
      el.classList.remove(
        'sq-selected',
        'sq-last-from',
        'sq-last-to',
        'sq-check',
        'sq-user-hl',
        'sq-hint',
        'sq-legal-quiet',
        'sq-legal-capture',
        'sq-movable'
      );
      if (this._canPickUp(sq)) el.classList.add('sq-movable');
      if (this.selectedSquare === sq) el.classList.add('sq-selected');
      if (this.lastMove && this.lastMove.from === sq) el.classList.add('sq-last-from');
      if (this.lastMove && this.lastMove.to === sq) el.classList.add('sq-last-to');
      if (this.checkSquare === sq) el.classList.add('sq-check');
      if (this.userHighlights.has(sq)) el.classList.add('sq-user-hl');
      if (this.hintSquare === sq) el.classList.add('sq-hint');

      const legal = legalTargets.get(sq);
      if (legal) {
        el.classList.add(legal.is_capture ? 'sq-legal-capture' : 'sq-legal-quiet');
      }
    }
  }

  _renderArrows() {
    const colors = {
      green: '#56c972',
      blue: '#58a6ff',
      red: '#ff5858',
      gold: '#e8b95c',
      user: 'rgba(240, 185, 68, 0.85)',
    };

    const all = [
      ...this.coachArrows.map((a) => ({ ...a, stroke: colors[a.color] || colors.green })),
      ...this.userArrows.map((a) => ({ ...a, color: 'user', stroke: colors.user })),
    ];

    let defsHtml = '<defs>';
    for (const [key, hex] of Object.entries(colors)) {
      defsHtml += `
        <marker id="${this._svgUid}_arrow_${key}" markerWidth="4.2" markerHeight="4.2" refX="2.4" refY="2.1" orient="auto">
          <path d="M0,0.3 L3.8,2.1 L0,3.9 Z" fill="${hex}" />
        </marker>`;
    }
    defsHtml += '</defs>';

    let shapes = '';
    for (const a of all) {
      if (!a.from || !a.to || a.from === a.to) continue;
      const p1 = this._squareToCenter(a.from);
      const p2 = this._squareToCenter(a.to);
      const dx = p2.x - p1.x;
      const dy = p2.y - p1.y;
      const dist = Math.hypot(dx, dy) || 1;
      const x1 = p1.x + (dx / dist) * 14;
      const y1 = p1.y + (dy / dist) * 14;
      const x2 = p2.x - (dx / dist) * 22;
      const y2 = p2.y - (dy / dist) * 22;
      const mKey = colors[a.color] ? a.color : 'green';
      shapes += `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${a.stroke}" stroke-width="14" stroke-linecap="round" opacity="0.88" marker-end="url(#${this._svgUid}_arrow_${mKey})" />`;
    }
    this.svgEl.innerHTML = defsHtml + shapes;
  }

  // Spatial coyote time: clamps drops within an 18% square margin outside board edges
  _squareFromPoint(clientX, clientY, allowEdgeCoyote = false) {
    const rect = this.gridEl.getBoundingClientRect();
    const sqSize = rect.width / 8;
    const margin = allowEdgeCoyote ? sqSize * 0.22 : 0;
    if (
      clientX < rect.left - margin ||
      clientX > rect.right + margin ||
      clientY < rect.top - margin ||
      clientY > rect.bottom + margin
    ) {
      return null;
    }
    const clampedX = Math.max(rect.left, Math.min(rect.right - 0.1, clientX));
    const clampedY = Math.max(rect.top, Math.min(rect.bottom - 0.1, clientY));
    const col = Math.floor(((clampedX - rect.left) / rect.width) * 8);
    const row = Math.floor(((clampedY - rect.top) / rect.height) * 8);
    const files = this.orientation === 'white' ? 'abcdefgh' : 'hgfedcba';
    const rank = this.orientation === 'white' ? 8 - row : row + 1;
    return files[col] + rank;
  }

  // Spatial magnetic snap coyote time: if drop lands slightly off a legal target square,
  // find the closest legal destination within 0.62 * squareWidth!
  _resolveDropSquareWithCoyote(fromSq, clientX, clientY) {
    const direct = this._squareFromPoint(clientX, clientY, true);
    const legalList = this.legalDestinations[fromSq] || [];
    if (direct && legalList.some((m) => m.to === direct)) {
      return direct;
    }
    const rect = this.gridEl.getBoundingClientRect();
    const sqSize = rect.width / 8;
    const maxSnapDist = sqSize * 0.62;
    let bestSq = null;
    let bestDist = Infinity;

    const uniqueTargets = [...new Set(legalList.map((m) => m.to))];
    for (const target of uniqueTargets) {
      const el = this.squareEls[target];
      if (!el) continue;
      const tr = el.getBoundingClientRect();
      const cx = tr.left + tr.width / 2;
      const cy = tr.top + tr.height / 2;
      const d = Math.hypot(clientX - cx, clientY - cy);
      if (d <= maxSnapDist && d < bestDist) {
        bestDist = d;
        bestSq = target;
      }
    }
    return bestSq;
  }

  _canPickUp(sq) {
    if (!this.interactive) return false;
    const code = this.pieces[sq];
    if (!code) return false;
    if (this.allowedColor) {
      const pieceColor = code[0] === 'w' ? 'white' : 'black';
      if (pieceColor !== this.allowedColor) return false;
    }
    return Boolean(this.legalDestinations[sq] && this.legalDestinations[sq].length > 0);
  }

  _attemptMove(from, to) {
    const list = this.legalDestinations[from] || [];
    const matching = list.filter((m) => m.to === to);
    if (matching.length === 0) return false;

    if (matching.length > 1 && matching[0].is_promotion) {
      this._showPromotion(from, to, matching);
      return true;
    }
    this.selectedSquare = null;
    this._renderHighlights();
    this.onMove(matching[0].uci, matching[0]);
    return true;
  }

  _showPromotion(from, to, moves) {
    const colorChar = (this.pieces[from] || 'wP')[0];
    this.promoEl.innerHTML = '';
    const title = document.createElement('div');
    title.className = 'promo-title';
    title.textContent = 'Promote to';
    this.promoEl.appendChild(title);

    const row = document.createElement('div');
    row.className = 'promo-choices';
    for (const role of ['q', 'r', 'b', 'n']) {
      const mv = moves.find((m) => m.promotion === role);
      if (!mv) continue;
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'promo-btn';
      btn.innerHTML = window.DubrovnikPieces.getSvg(colorChar + role.toUpperCase());
      btn.addEventListener('click', () => {
        this._hidePromotion();
        this.selectedSquare = null;
        this._renderHighlights();
        this.onMove(mv.uci, mv);
      });
      row.appendChild(btn);
    }
    this.promoEl.appendChild(row);
    this.promoEl.classList.remove('hidden');
  }

  _hidePromotion() {
    this.promoEl.classList.add('hidden');
    this.promoEl.innerHTML = '';
  }

  _bindEvents() {
    this.gridEl.addEventListener('contextmenu', (e) => e.preventDefault());

    this.gridEl.addEventListener('pointerdown', (e) => {
      const sq = this._squareFromPoint(e.clientX, e.clientY, false);
      if (!sq) return;

      if (e.button === 2) {
        this.rightDragFrom = sq;
        return;
      }
      if (e.button !== 0) return;

      if (this.userArrows.length || this.userHighlights.size) {
        this.userArrows = [];
        this.userHighlights.clear();
        this._renderHighlights();
        this._renderArrows();
      }

      // Coyote buffer: if turn is momentarily locked during animation, remember click!
      if (!this.interactive) {
        this.bufferedClick = { sq, ts: Date.now() };
        return;
      }

      if (this.selectedSquare && this.selectedSquare !== sq) {
        if (this._attemptMove(this.selectedSquare, sq)) {
          return;
        }
      }

      if (this._canPickUp(sq)) {
        const wasSelected = this.selectedSquare === sq;
        this.selectedSquare = sq;
        this._renderHighlights();

        const code = this.pieces[sq];
        const ghost = document.createElement('div');
        ghost.className = 'drag-ghost';
        ghost.innerHTML = window.DubrovnikPieces.getSvg(code);
        document.body.appendChild(ghost);
        ghost.style.left = `${e.clientX}px`;
        ghost.style.top = `${e.clientY}px`;

        this.squareEls[sq].classList.add('sq-dragging');
        this.dragState = {
          from: sq,
          ghost,
          startX: e.clientX,
          startY: e.clientY,
          startedAt: Date.now(),
          moved: false,
          wasSelected,
        };
      } else {
        this.selectedSquare = null;
        this._renderHighlights();
      }
    });

    window.addEventListener('pointermove', (e) => {
      if (!this.dragState) return;
      const dx = Math.abs(e.clientX - this.dragState.startX);
      const dy = Math.abs(e.clientY - this.dragState.startY);
      if (dx > 5 || dy > 5) this.dragState.moved = true;
      this.dragState.ghost.style.left = `${e.clientX}px`;
      this.dragState.ghost.style.top = `${e.clientY}px`;
    });

    window.addEventListener('pointerup', (e) => {
      if (e.button === 2 && this.rightDragFrom) {
        const toSq = this._squareFromPoint(e.clientX, e.clientY, true);
        const fromSq = this.rightDragFrom;
        this.rightDragFrom = null;
        if (!toSq) return;
        if (fromSq === toSq) {
          if (this.userHighlights.has(toSq)) this.userHighlights.delete(toSq);
          else this.userHighlights.add(toSq);
          this._renderHighlights();
        } else {
          const idx = this.userArrows.findIndex((a) => a.from === fromSq && a.to === toSq);
          if (idx >= 0) this.userArrows.splice(idx, 1);
          else this.userArrows.push({ from: fromSq, to: toSq });
          this._renderArrows();
        }
        return;
      }

      if (!this.dragState) return;
      const st = this.dragState;
      this.dragState = null;
      st.ghost.remove();
      if (this.squareEls[st.from]) {
        this.squareEls[st.from].classList.remove('sq-dragging');
      }

      const elapsed = Date.now() - st.startedAt;
      const targetSq = this._resolveDropSquareWithCoyote(st.from, e.clientX, e.clientY);

      if (targetSq && targetSq !== st.from) {
        if (!this._attemptMove(st.from, targetSq)) {
          this._renderHighlights();
        }
      } else if (!st.moved && st.wasSelected) {
        // Explicit second click on same piece deselects it
        this.selectedSquare = null;
        this._renderHighlights();
      } else if (elapsed <= this.COYOTE_CLICK_GRACE_MS) {
        // Temporal coyote grace: brief sloppy click-wobble keeps piece selected!
        this.selectedSquare = st.from;
        this._renderHighlights();
      }
    });
  }
};

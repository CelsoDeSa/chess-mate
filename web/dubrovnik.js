// Multi-Set 2D Piece Loader:
// - 'army': Bespoke Plastic Army Men (Infantry Pawn, Tank Rook, Motorcycle Knight, Sniper Bishop, Helicopter Sniper Queen, General King)
// - 'dubrovny': Authentic Handcrafted 1950 Dubrovnik SVGs (by sadsnake1, CC BY-NC-SA 4.0)

window.DubrovnikPieces = (() => {
  const CODES = ['wK', 'wQ', 'wR', 'wB', 'wN', 'wP', 'bK', 'bQ', 'bR', 'bB', 'bN', 'bP'];
  const SETS = {
    army: { base: '/pieces/army', ext: 'png', brandCode: 'wK' },
    dubrovny: { base: '/pieces/dubrovny', ext: 'svg', brandCode: 'wB' },
  };

  let activeSet = localStorage.getItem('dubrovnik_piece_set') || 'army';
  if (!SETS[activeSet]) activeSet = 'army';

  function preload(setKey) {
    const cfg = SETS[setKey];
    if (!cfg) return;
    for (const code of CODES) {
      const img = new Image();
      img.src = `${cfg.base}/${code}.${cfg.ext}`;
    }
  }

  preload(activeSet);

  return {
    getSet() {
      return activeSet;
    },
    setPieceSet(setKey) {
      if (!SETS[setKey]) return activeSet;
      activeSet = setKey;
      try {
        localStorage.setItem('dubrovnik_piece_set', setKey);
      } catch (_) {}
      preload(setKey);
      return activeSet;
    },
    getBrandSvg() {
      const cfg = SETS[activeSet];
      return this.getSvg(cfg.brandCode);
    },
    getSvg(code) {
      if (!CODES.includes(code)) return '';
      const cfg = SETS[activeSet];
      return `<img src="${cfg.base}/${code}.${cfg.ext}" class="dubrovnik-piece" data-piece="${code}" data-set="${activeSet}" draggable="false" decoding="async" alt="${code}" />`;
    },
    fromFenChar(ch) {
      if (!ch) return '';
      const isWhite = ch === ch.toUpperCase();
      return (isWhite ? 'w' : 'b') + ch.toUpperCase();
    },
  };
})();

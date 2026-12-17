// Synthesized Chess & Piece-Specific Plastic Army Audio Engine (Web Audio API — zero external assets)

window.ChessSound = (() => {
  let ctx = null;
  let noiseBuf = null;
  let enabled = true;

  function ensureCtx() {
    if (!enabled) return null;
    if (!ctx) {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (AC) ctx = new AC();
    }
    if (ctx && ctx.state === 'suspended') {
      ctx.resume().catch(() => {});
    }
    if (ctx && !noiseBuf) {
      const len = ctx.sampleRate * 1.5;
      noiseBuf = ctx.createBuffer(1, len, ctx.sampleRate);
      const data = noiseBuf.getChannelData(0);
      for (let i = 0; i < len; i++) {
        data[i] = Math.random() * 2 - 1;
      }
    }
    return ctx;
  }

  function playWoodClick(freqStart, freqEnd, duration, gainPeak) {
    const c = ensureCtx();
    if (!c) return;
    const now = c.currentTime;
    const osc = c.createOscillator();
    const gain = c.createGain();
    osc.type = 'triangle';
    osc.frequency.setValueAtTime(freqStart, now);
    osc.frequency.exponentialRampToValueAtTime(freqEnd, now + duration);
    gain.gain.setValueAtTime(0.001, now);
    gain.gain.linearRampToValueAtTime(gainPeak, now + 0.006);
    gain.gain.exponentialRampToValueAtTime(0.001, now + duration);
    osc.connect(gain);
    gain.connect(c.destination);
    osc.start(now);
    osc.stop(now + duration + 0.01);
  }

  function playTone(freq, delay, duration, type = 'sine', vol = 0.12) {
    const c = ensureCtx();
    if (!c) return;
    const now = c.currentTime + delay;
    const osc = c.createOscillator();
    const gain = c.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, now);
    gain.gain.setValueAtTime(0.001, now);
    gain.gain.linearRampToValueAtTime(vol, now + 0.012);
    gain.gain.exponentialRampToValueAtTime(0.001, now + duration);
    osc.connect(gain);
    gain.connect(c.destination);
    osc.start(now);
    osc.stop(now + duration + 0.02);
  }

  function oscSweep(delay, duration, type, freqStart, freqEnd, vol = 0.15) {
    const c = ensureCtx();
    if (!c) return;
    const t0 = c.currentTime + delay;
    const osc = c.createOscillator();
    const gain = c.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(Math.max(18, freqStart), t0);
    osc.frequency.exponentialRampToValueAtTime(Math.max(18, freqEnd), t0 + duration);
    gain.gain.setValueAtTime(0.001, t0);
    gain.gain.linearRampToValueAtTime(vol, t0 + Math.min(0.02, duration * 0.2));
    gain.gain.exponentialRampToValueAtTime(0.001, t0 + duration);
    osc.connect(gain);
    gain.connect(c.destination);
    osc.start(t0);
    osc.stop(t0 + duration + 0.02);
  }

  function noiseBurst(delay, duration, filterType, freqStart, freqEnd, vol = 0.2, q = 1.0) {
    const c = ensureCtx();
    if (!c || !noiseBuf) return;
    const t0 = c.currentTime + delay;
    const src = c.createBufferSource();
    src.buffer = noiseBuf;

    const filter = c.createBiquadFilter();
    filter.type = filterType;
    filter.Q.setValueAtTime(q, t0);
    filter.frequency.setValueAtTime(Math.max(30, freqStart), t0);
    if (freqEnd !== freqStart) {
      filter.frequency.exponentialRampToValueAtTime(Math.max(30, freqEnd), t0 + duration);
    }

    const gain = c.createGain();
    gain.gain.setValueAtTime(0.001, t0);
    gain.gain.linearRampToValueAtTime(vol, t0 + Math.min(0.008, duration * 0.15));
    gain.gain.exponentialRampToValueAtTime(0.001, t0 + duration);

    src.connect(filter);
    filter.connect(gain);
    gain.connect(c.destination);
    src.start(t0, Math.random() * 0.4, duration + 0.02);
  }

  // ==================== PIECE-SPECIFIC MILITARY MOVEMENT SOUNDS ====================

  function armyMove(role) {
    const r = (role || 'P').toUpperCase();
    if (!ensureCtx()) return;

    if (r === 'P') {
      // Little soldier marching boots on dirt/gravel (4 rhythmic steps)
      [0, 0.095, 0.19, 0.285].forEach((t, i) => {
        noiseBurst(t, 0.055, 'bandpass', 650 + (i % 2) * 140, 320, 0.13, 1.4);
        oscSweep(t, 0.045, 'sine', 120, 58, 0.08);
      });
    } else if (r === 'R') {
      // Tank: heavy low diesel rumble + metallic tread clatter
      oscSweep(0, 0.42, 'sawtooth', 48, 64, 0.11);
      oscSweep(0.02, 0.40, 'triangle', 96, 118, 0.07);
      for (let i = 0; i < 6; i++) {
        noiseBurst(i * 0.065, 0.045, 'bandpass', 420 + (i % 2) * 90, 260, 0.09, 2.2);
      }
    } else if (r === 'N') {
      // Motorcycle scout: unmistakable 2-stroke engine rev & gear shift!
      oscSweep(0.0, 0.16, 'sawtooth', 88, 225, 0.11);
      oscSweep(0.16, 0.26, 'sawtooth', 165, 250, 0.10);
      oscSweep(0.0, 0.40, 'triangle', 176, 390, 0.05);
      noiseBurst(0.02, 0.36, 'bandpass', 900, 1400, 0.05, 1.8);
    } else if (r === 'B') {
      // Sniper: quiet stealth footsteps + crisp metallic bolt-action rack ("chk-clack!")
      noiseBurst(0.0, 0.05, 'lowpass', 500, 240, 0.08, 1.0);
      noiseBurst(0.11, 0.05, 'lowpass', 460, 220, 0.08, 1.0);
      noiseBurst(0.22, 0.035, 'highpass', 2400, 3600, 0.14, 2.5);
      noiseBurst(0.28, 0.04, 'highpass', 2800, 1800, 0.15, 2.5);
    } else if (r === 'Q') {
      // Helicopter: authentic rhythmic chopper rotor thump-thump-thump + turbine hum
      oscSweep(0, 0.48, 'sine', 420, 490, 0.045);
      for (let i = 0; i < 6; i++) {
        const t = i * 0.075;
        noiseBurst(t, 0.06, 'lowpass', 360, 140, 0.19, 1.2);
        oscSweep(t, 0.055, 'triangle', 74, 42, 0.09);
      }
    } else if (r === 'K') {
      // General: firm boots + tactical walkie-talkie radio chirp
      noiseBurst(0.0, 0.06, 'bandpass', 520, 260, 0.11, 1.2);
      noiseBurst(0.13, 0.06, 'bandpass', 480, 240, 0.11, 1.2);
      noiseBurst(0.24, 0.07, 'bandpass', 2200, 2800, 0.07, 4.0);
      playTone(1380, 0.25, 0.055, 'sine', 0.08);
      playTone(1760, 0.31, 0.055, 'sine', 0.07);
    }
  }

  // ==================== PIECE-SPECIFIC COMBAT & SHOOTING SOUNDS ====================

  function armyExplosion(delay = 0) {
    if (!ensureCtx()) return;
    oscSweep(delay, 0.34, 'sine', 125, 26, 0.26);
    noiseBurst(delay, 0.36, 'lowpass', 1400, 160, 0.28, 0.9);
    // Tiny plastic clatter tail
    noiseBurst(delay + 0.14, 0.05, 'bandpass', 1900, 1100, 0.07, 2.0);
  }

  function armyAttack(role, volleyCount = 3) {
    const r = (role || 'P').toUpperCase();
    if (!ensureCtx()) return;

    if (r === 'P') {
      // Infantry assault rifle burst (rat-tat-tat!)
      const shots = Math.max(1, Math.min(4, volleyCount));
      for (let i = 0; i < shots; i++) {
        const t = 0.05 + i * 0.09;
        noiseBurst(t, 0.075, 'bandpass', 2200, 520, 0.26, 0.85);
        oscSweep(t, 0.055, 'triangle', 260, 75, 0.16);
      }
      armyExplosion(0.08 + shots * 0.09);
    } else if (r === 'B') {
      // Sniper: tense optic chime -> ONE thunderous high-caliber supersonic CRACK!
      playTone(1950, 0.02, 0.07, 'sine', 0.06);
      noiseBurst(0.16, 0.16, 'highpass', 1100, 320, 0.32, 0.7);
      oscSweep(0.16, 0.12, 'sawtooth', 380, 62, 0.22);
      noiseBurst(0.24, 0.24, 'bandpass', 750, 260, 0.14, 1.2); // canyon echo
      armyExplosion(0.28);
    } else if (r === 'R') {
      // Tank main cannon BOOM + metallic breech clink!
      oscSweep(0.0, 0.12, 'sawtooth', 52, 62, 0.10);
      oscSweep(0.12, 0.38, 'sine', 155, 24, 0.34);
      noiseBurst(0.12, 0.36, 'lowpass', 1800, 140, 0.34, 0.8);
      playTone(2150, 0.48, 0.09, 'triangle', 0.07); // ejected casing clink
      armyExplosion(0.32);
    } else if (r === 'N') {
      // Motorcycle scout drive-by: rev roar + fast SMG burst!
      oscSweep(0.0, 0.38, 'sawtooth', 95, 245, 0.12);
      for (let i = 0; i < 4; i++) {
        const t = 0.10 + i * 0.065;
        noiseBurst(t, 0.055, 'bandpass', 2500, 700, 0.22, 1.0);
      }
      armyExplosion(0.36);
    } else if (r === 'Q') {
      // Helicopter sniper: rhythmic chopper rotor + heavy aerial precision shots!
      for (let i = 0; i < 6; i++) {
        noiseBurst(i * 0.075, 0.055, 'lowpass', 360, 140, 0.17, 1.2);
      }
      for (let i = 0; i < 2; i++) {
        const t = 0.14 + i * 0.14;
        noiseBurst(t, 0.12, 'bandpass', 1900, 420, 0.30, 0.8);
        oscSweep(t, 0.09, 'sawtooth', 320, 68, 0.19);
      }
      armyExplosion(0.40);
    } else if (r === 'K') {
      // General artillery call-in: radio chirp -> falling shell whistle -> KABOOM!
      playTone(1520, 0.0, 0.05, 'sine', 0.08);
      oscSweep(0.08, 0.28, 'sine', 1450, 340, 0.10);
      armyExplosion(0.35);
    }
  }

  function armyCounterFire() {
    if (!ensureCtx()) return;
    noiseBurst(0.04, 0.09, 'bandpass', 1900, 480, 0.25, 0.9);
    noiseBurst(0.14, 0.10, 'bandpass', 1700, 420, 0.24, 0.9);
    oscSweep(0.05, 0.18, 'sawtooth', 220, 110, 0.11);
  }

  return {
    setEnabled(val) {
      enabled = !!val;
    },
    isEnabled() {
      return enabled;
    },
    move() {
      playWoodClick(240, 85, 0.065, 0.22);
    },
    capture() {
      playWoodClick(340, 95, 0.085, 0.28);
      playTone(150, 0.02, 0.06, 'sawtooth', 0.07);
    },
    check() {
      playWoodClick(310, 110, 0.07, 0.22);
      playTone(620, 0.03, 0.14, 'triangle', 0.12);
    },
    success() {
      playTone(523.25, 0.0, 0.14, 'triangle', 0.13);
      playTone(659.25, 0.08, 0.14, 'triangle', 0.13);
      playTone(783.99, 0.16, 0.24, 'triangle', 0.15);
    },
    alternative() {
      playTone(440, 0.0, 0.14, 'sine', 0.12);
      playTone(554.37, 0.09, 0.18, 'sine', 0.12);
    },
    blunder() {
      playTone(195, 0.0, 0.16, 'sawtooth', 0.10);
      playTone(145, 0.11, 0.22, 'sawtooth', 0.10);
    },
    notify() {
      playTone(660, 0.0, 0.12, 'sine', 0.12);
      playTone(880, 0.12, 0.18, 'sine', 0.12);
    },
    armyMove,
    armyAttack,
    armyExplosion,
    armyCounterFire,
  };
})();

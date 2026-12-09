// Sound for clips that play on hover (Library cards, Orbit): muted until you unmute, and the
// scroll wheel over a playing clip sets the volume. Shared so every page sounds the same;
// lasts until the app closes.
// `level` is true for a moment after the volume changes, so the level can show and then fade.
export const hoverSound = $state({ muted: true, volume: 0.6, level: false });
let levelTimer;

/** Wheel handler for a playing hover clip: up is louder, down quieter; 0% mutes. */
export function wheelVolume(e) {
  e.preventDefault();
  hoverSound.volume = Math.round(Math.max(0, Math.min(1, hoverSound.volume - e.deltaY * 0.0008)) * 100) / 100;
  hoverSound.muted = hoverSound.volume === 0;
  hoverSound.level = true;
  clearTimeout(levelTimer);
  levelTimer = setTimeout(() => (hoverSound.level = false), 1200);
}

export function toggleMute() {
  hoverSound.muted = !hoverSound.muted;
  if (!hoverSound.muted && hoverSound.volume === 0) hoverSound.volume = 0.6;
}

// Game badge from the Library mockup: a two-letter tile with a gradient whose hue comes from the name.
export function gameAbbr(game) {
  const words = game.replace(/([a-z])([A-Z])/g, '$1 $2').split(/[\s_\-:]+/).filter(Boolean);
  return (words.length > 1 ? words[0][0] + words[1][0] : game.slice(0, 2)).toUpperCase();
}

export function gameIcon(game) {
  if (game === 'Desktop') return 'linear-gradient(135deg, #3a4466, #1b2238)';
  let h = 0;
  for (const ch of game) h = (h * 31 + ch.charCodeAt(0)) % 360;
  return `linear-gradient(135deg, hsl(${h} 45% 52%), hsl(${(h + 20) % 360} 40% 26%))`;
}

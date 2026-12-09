<script>
  // Loading spinner A, "Orbiting comet" (UX spec, Motion and delight; Spinner board): the moon with a
  // comet circling it on the icon's tilted ring every 1.4 s, behind it and back in front.
  // OG2 colors (dark themes). With reduced motion it is the still icon.
  let { size = 48, label = 'Loading' } = $props();
  const id = `sp${Math.random().toString(36).slice(2, 8)}`;
  const ring = 'M-230 0 A230 70 0 0 0 230 0 A230 70 0 0 0 -230 0';
  // dash length, opacity, width: a fading tail behind a bright head
  const comet = [
    [46, 0.18, 26, '#3a46a8'],
    [26, 0.45, 30, null],
    [10, 1, 34, '#7f8de0'],
  ];
</script>

<svg width={size} height={size} viewBox="0 0 512 512" role="img" aria-label={label}>
  <defs>
    <radialGradient id="{id}m" cx="0.3" cy="0.7" r="0.85"><stop offset="0" stop-color="#fff0e4" /><stop offset="0.5" stop-color="#ffc9a3" /><stop offset="1" stop-color="#c47fa0" /></radialGradient>
    <linearGradient id="{id}r" gradientUnits="userSpaceOnUse" x1="-230" y1="0" x2="250" y2="0"><stop offset="0" stop-color="#3a46a8" /><stop offset="1" stop-color="#7f8de0" /></linearGradient>
    <linearGradient id="{id}t" gradientUnits="userSpaceOnUse" x1="200" y1="0" x2="-230" y2="0"><stop offset="0" stop-color="#3a46a8" stop-opacity="0" /><stop offset="1" stop-color="#3a46a8" /></linearGradient>
    <clipPath id="{id}f"><rect x="-300" y="0" width="600" height="200" /></clipPath>
  </defs>
  {#snippet orbit(front)}
    <g class="moving" transform="translate(256 256) rotate(-18)" clip-path={front ? `url(#${id}f)` : undefined}>
      {#each comet as [dash, opacity, width, color] (dash)}
        <path class="c{dash}" d={ring} pathLength="100" fill="none" stroke={color ?? `url(#${id}r)`} stroke-opacity={opacity} stroke-width={width} stroke-linecap="round" stroke-dasharray="{dash} {100 - dash}" />
      {/each}
    </g>
  {/snippet}
  {@render orbit(false)}
  <!-- the still icon, shown instead of the comet under reduced motion -->
  <g class="still" transform="translate(256 256) rotate(-18)"><path d="M199.2 -35 A230 70 0 0 0 -230 0" fill="none" stroke="url(#{id}t)" stroke-width="32" stroke-linecap="round" /></g>
  <path d="M241.2 106.7 A150 150 0 1 0 395.7 310.7 A128 128 0 0 1 241.2 106.7Z" fill="url(#{id}m)" />
  {@render orbit(true)}
  <g class="still" transform="translate(256 256) rotate(-18)">
    <path d="M-230 0 A230 70 0 0 0 188.4 40.15" fill="none" stroke="url(#{id}r)" stroke-width="32" stroke-linecap="round" />
    <path d="M237.9 18.7 L197 80 L165.2 6.6Z" fill="#7f8de0" stroke="#7f8de0" stroke-width="8" stroke-linejoin="round" />
  </g>
</svg>

<style>
  svg {
    flex: none;
    overflow: visible;
  }
  .c46 { animation: c46 1.4s linear infinite; }
  .c26 { animation: c26 1.4s linear infinite; }
  .c10 { animation: c10 1.4s linear infinite; }
  @keyframes c46 { from { stroke-dashoffset: 46; } to { stroke-dashoffset: -54; } }
  @keyframes c26 { from { stroke-dashoffset: 26; } to { stroke-dashoffset: -74; } }
  @keyframes c10 { from { stroke-dashoffset: 10; } to { stroke-dashoffset: -90; } }
  .still {
    display: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .moving {
      display: none;
    }
    .still {
      display: inline;
    }
  }
</style>

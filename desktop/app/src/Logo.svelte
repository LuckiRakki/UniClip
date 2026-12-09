<script>
  // The UniClip mark (OG2, docs/design/icons/uniclip-icon-dark.svg: the dark-theme version), animated: the orbit draws itself and the
  // arrow lands. Plays on mount; App replays it by re-keying when a clip is saved.
  // The Light theme uses OG1 (uniclip-icon.svg): indigo moon, rose-to-peach ring.
  import { settings } from './settings.svelte.js';
  let { size = 34 } = $props();
  const light = $derived(settings.value?.theme === 'light');
</script>

<svg width={size} height={size} viewBox="0 0 512 512" aria-hidden="true">
  <defs>
    {#if light}
      <radialGradient id="logo-moon" cx="0.3" cy="0.7" r="0.85"><stop offset="0" stop-color="#d6d9ff" /><stop offset="0.4" stop-color="#7f8de0" /><stop offset="0.8" stop-color="#3a46a8" /><stop offset="1" stop-color="#1a1f5a" /></radialGradient>
      <linearGradient id="logo-ring" gradientUnits="userSpaceOnUse" x1="-230" y1="0" x2="250" y2="0"><stop offset="0" stop-color="#c47fa0" /><stop offset="1" stop-color="#ffc9a3" /></linearGradient>
      <linearGradient id="logo-trail" gradientUnits="userSpaceOnUse" x1="200" y1="0" x2="-230" y2="0"><stop offset="0" stop-color="#c47fa0" stop-opacity="0" /><stop offset="1" stop-color="#c47fa0" /></linearGradient>
    {:else}
      <radialGradient id="logo-moon" cx="0.3" cy="0.7" r="0.85"><stop offset="0" stop-color="#fff0e4" /><stop offset="0.45" stop-color="#ffc9a3" /><stop offset="1" stop-color="#c47fa0" /></radialGradient>
      <linearGradient id="logo-ring" gradientUnits="userSpaceOnUse" x1="-230" y1="0" x2="250" y2="0"><stop offset="0" stop-color="#3a46a8" /><stop offset="1" stop-color="#7f8de0" /></linearGradient>
      <linearGradient id="logo-trail" gradientUnits="userSpaceOnUse" x1="200" y1="0" x2="-230" y2="0"><stop offset="0" stop-color="#3a46a8" stop-opacity="0" /><stop offset="1" stop-color="#3a46a8" /></linearGradient>
    {/if}
  </defs>
  <g transform="translate(256 256) rotate(-18)">
    <path class="trail" d="M199.2 -35 A230 70 0 0 0 -230 0" fill="none" stroke="url(#logo-trail)" stroke-width="32" stroke-linecap="round" />
  </g>
  <path class="moon" d="M241.2 106.7 A150 150 0 1 0 395.7 310.7 A128 128 0 0 1 241.2 106.7Z" fill="url(#logo-moon)" />
  <g transform="translate(256 256) rotate(-18)">
    <path class="ring" pathLength="1" d="M-230 0 A230 70 0 0 0 188.4 40.15" fill="none" stroke="url(#logo-ring)" stroke-width="32" stroke-linecap="round" />
    <path class="arrow" d="M237.9 18.7 L197 80 L165.2 6.6Z" fill={light ? '#ffc9a3' : '#7f8de0'} stroke={light ? '#ffc9a3' : '#7f8de0'} stroke-width="8" stroke-linejoin="round" />
  </g>
</svg>

<style>
  svg {
    overflow: visible;
  }
  .moon {
    transform-origin: 256px 256px;
    animation: moon 700ms cubic-bezier(0.2, 0.8, 0.2, 1) both;
  }
  .ring {
    stroke-dasharray: 1;
    animation: draw 650ms 120ms cubic-bezier(0.5, 0, 0.2, 1) both;
  }
  .trail {
    animation: fade 500ms 450ms ease-out both;
  }
  .arrow {
    transform-box: fill-box;
    transform-origin: center;
    animation: land 350ms 700ms cubic-bezier(0.3, 1.6, 0.5, 1) both;
  }
  @keyframes moon {
    from { transform: scale(0.85); opacity: 0.4; }
  }
  @keyframes draw {
    from { stroke-dashoffset: 1; }
    to { stroke-dashoffset: 0; }
  }
  @keyframes fade {
    from { opacity: 0; }
  }
  @keyframes land {
    from { transform: scale(0); }
  }
  @media (prefers-reduced-motion: reduce) {
    .moon, .ring, .trail, .arrow {
      animation: none;
    }
  }
</style>

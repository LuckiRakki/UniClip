<script>
  // A game's icon from its exe when UniClip has seen it running, else the mockup's letter badge.
  import { convertFileSrc } from '@tauri-apps/api/core';
  import { gameIcon, gameAbbr } from './games.js';
  import { icons } from './settings.svelte.js';

  let { game, size = 18 } = $props();
  let src = $derived(icons.map[game]);
</script>

{#if src}
  <img class="gicon" style:width="{size}px" style:height="{size}px" src={convertFileSrc(src)} alt="" aria-hidden="true" />
{:else}
  <span class="gicon" style="background: {gameIcon(game)}" style:width="{size}px" style:height="{size}px" style:font-size="{size / 2}px" style:border-radius="{size / 3.6}px" aria-hidden="true">{gameAbbr(game)}</span>
{/if}

<style>
  .gicon {
    flex: none;
    width: 18px;
    height: 18px;
    border-radius: 5px;
    font: 700 9px var(--font-ui);
    display: grid;
    place-items: center;
    color: #fff;
  }
  img.gicon {
    object-fit: contain;
  }
</style>

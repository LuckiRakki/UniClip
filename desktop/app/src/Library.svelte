<script>
  // Library (mockup: Library.dc.html). Carousel, stats, selection, sync badges and the other filter
  // chips arrive with their features.
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { formatSize, formatDuration, formatDate } from './format.js';
  import { gameIcon, gameAbbr } from './games.js';
  import MedalImport from './MedalImport.svelte';

  let { clips, status, saveKey, onrenamed } = $props();

  let importing = $state(false);
  let renaming = $state(null);
  let renameError = $state('');

  async function rename(e) {
    e.preventDefault();
    try {
      game = await invoke('rename_game', { old: game, new: renaming });
      renaming = null;
      renameError = '';
      onrenamed?.();
    } catch (err) {
      renameError = String(err);
    }
  }

  let query = $state('');
  let game = $state('');
  let filter = $state('all');
  let sort = $state(0);

  const sorts = [
    ['Newest first', (a, b) => b.modified - a.modified],
    ['Oldest first', (a, b) => a.modified - b.modified],
    ['Largest first', (a, b) => b.size - a.size],
    ['Game A to Z', (a, b) => a.game.localeCompare(b.game) || b.modified - a.modified],
  ];

  let games = $derived.by(() => {
    const counts = new Map();
    for (const c of clips) counts.set(c.game, (counts.get(c.game) ?? 0) + 1);
    return [...counts].sort((a, b) => a[0].localeCompare(b[0]));
  });
  const filters = [
    ['all', 'All', () => true],
    ['clips', 'Clips', (c) => c.kind === 'clip'],
    ['shots', 'Screenshots', (c) => c.kind === 'shot'],
    ['desktop', 'Desktop', (c) => c.game === 'Desktop'],
    ['medal', 'From Medal', (c) => c.source === 'medal'],
  ];
  let counts = $derived(Object.fromEntries(filters.map(([id, , test]) => [id, clips.filter(test).length])));
  let total = $derived(clips.reduce((n, c) => n + c.size, 0));

  let shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return clips
      .filter((c) => (!game || c.game === game) && filters.find((f) => f[0] === filter)[2](c))
      .filter((c) => !q || c.title.toLowerCase().includes(q) || c.game.toLowerCase().includes(q))
      .sort(sorts[sort][1]);
  });

  function onkey(e) {
    if (e.ctrlKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      document.getElementById('lib-search')?.focus();
    }
  }
</script>

<svelte:window onkeydown={onkey} />

<header class="bar">
  <label class="search" for="lib-search">
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
    <input id="lib-search" type="search" placeholder="Search clips and games" bind:value={query} />
    <kbd>Ctrl K</kbd>
  </label>
  <span class="grow"></span>
  <button class="ghost" onclick={() => (importing = !importing)} aria-expanded={importing}>Import</button>
  <button class="ghost" onclick={() => invoke('open_clips_folder')}>Open folder</button>
</header>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Library</h1>
      <span class="sub">{clips.length} {clips.length === 1 ? 'item' : 'items'} · {formatSize(total)}</span>
    </div>
    <select class="ghost" bind:value={game} aria-label="Game">
      <option value="">All games</option>
      {#each games as [name, count] (name)}
        <option value={name}>{name} ({count})</option>
      {/each}
    </select>
    {#if game && game !== 'Desktop' && renaming === null}
      <button class="ghost" onclick={() => (renaming = game)}>Rename game</button>
    {/if}
    <button class="ghost" onclick={() => (sort = (sort + 1) % sorts.length)} aria-label="Sort: {sorts[sort][0]}, click to change">{sorts[sort][0]}</button>
  </div>

  {#if importing}
    <MedalImport onimported={onrenamed} onclose={() => (importing = false)} />
  {/if}

  {#if renaming !== null}
    <form class="rename" onsubmit={rename}>
      <label for="rename-input">Name for {game}</label>
      <!-- svelte-ignore a11y_autofocus -->
      <input id="rename-input" bind:value={renaming} autofocus onkeydown={(e) => e.key === 'Escape' && (renaming = null)} />
      <button type="submit">Save</button>
      <button type="button" class="ghost" onclick={() => ((renaming = null), (renameError = ''))}>Cancel</button>
      <span class="hint">Moves its clips folder and names future clips this way too.</span>
      {#if renameError}<span class="error" role="alert">{renameError}</span>{/if}
    </form>
  {/if}

  <div class="chips" role="group" aria-label="Filter">
    {#each filters as [id, label] (id)}
      {#if id === 'all' || counts[id]}
        <button class:on={filter === id} aria-pressed={filter === id} onclick={() => (filter = id)}>{label} {counts[id]}</button>
      {/if}
    {/each}
  </div>

  {#if clips.length === 0}
    <div class="empty">
      <p class="big">Press {saveKey || 'your Save clip hotkey'} in a game to save your first clip</p>
      <p>
        {#if status?.running}The replay buffer is running on {status.source}.
        {:else if status?.paused}The replay buffer is paused.
        {:else}The replay buffer starts when a game opens.{/if}
      </p>
    </div>
  {:else if shown.length === 0}
    <div class="empty"><p>No clips match.</p></div>
  {:else}
    <ul class="grid">
      {#each shown as clip (clip.path)}
        <li class="card">
          <div class="thumb">
            {#if clip.thumb}<img src={convertFileSrc(clip.thumb)} alt="" loading="lazy" />{/if}
            <button class="open" onclick={() => invoke('open_clip', { path: clip.path })} aria-label="Play {clip.title}"></button>
            <button class="folder" onclick={() => invoke('show_clip', { path: clip.path })} aria-label="Show {clip.title} in folder" title="Show in folder">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M3 7h7l2 2h9v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z" /></svg>
            </button>
            {#if clip.duration}<span class="dur">{formatDuration(clip.duration)}</span>{/if}
          </div>
          <div class="meta">
            <span class="title" title={clip.title}>{clip.title}</span>
            <span class="sub">
              <span class="gicon" style="background: {gameIcon(clip.game)}" aria-hidden="true">{gameAbbr(clip.game)}</span>
              <span class="ellipsis">{clip.game} · {formatDate(clip.modified)} · {formatSize(clip.size)}</span>
            </span>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .bar {
    position: sticky;
    top: 0;
    z-index: 2;
    height: 64px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 28px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.05);
    background: rgba(5, 7, 13, 0.85);
    backdrop-filter: blur(8px);
  }
  .grow {
    flex: 1;
  }
  .search {
    flex: 1;
    max-width: 520px;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 14px;
    border-radius: 10px;
    background: var(--field);
    border: 1px solid var(--field-line);
    color: var(--text-dim);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    padding: 0;
    border: 0;
    outline: 0;
    background: transparent;
    font-size: 15px;
  }
  .search kbd {
    font: 12px var(--font-ui);
  }
  .bar .ghost {
    height: 40px;
    padding: 0 14px;
    border-radius: 10px;
    font-weight: 500;
  }
  .page-head .ghost {
    font-weight: 500;
  }
  select.ghost {
    height: 36px;
  }
  .rename {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .rename input {
    height: 36px;
    min-width: 240px;
    border-radius: 9px;
    background: var(--field);
    border-color: var(--field-line);
  }
  .rename button {
    height: 36px;
  }
  .rename .hint {
    flex-basis: 100%;
    font-size: 13px;
    color: var(--text-muted);
  }
  .rename .error {
    flex-basis: 100%;
    color: var(--accent);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .chips button {
    height: 34px;
    padding: 0 14px;
    border-radius: 17px;
    font-size: 14px;
    font-weight: 500;
    border: 1px solid var(--line-2);
    background: transparent;
    color: var(--text-soft);
  }
  .chips button.on {
    border-color: var(--text);
    background: var(--text);
    color: #05070d;
  }
  .grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 24px 20px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    transition: transform 180ms ease;
  }
  .card:hover {
    transform: translateY(-3px);
  }
  .thumb {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: 10px;
    overflow: hidden;
    background: linear-gradient(150deg, #262d47, #0e1220);
    transition: box-shadow 180ms ease;
  }
  .card:hover .thumb {
    box-shadow: 0 0 0 1px rgba(255, 201, 163, 0.35), 0 14px 34px rgba(196, 127, 160, 0.28);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .open {
    position: absolute;
    inset: 0;
    padding: 0;
    border-radius: 0;
    background: none;
  }
  .open:focus-visible {
    outline-offset: -3px;
  }
  .dur {
    position: absolute;
    right: 8px;
    bottom: 8px;
    height: 22px;
    padding: 0 7px;
    border-radius: 6px;
    background: rgba(5, 7, 13, 0.85);
    font-size: 12px;
    font-weight: 600;
    display: flex;
    align-items: center;
    pointer-events: none;
  }
  .folder {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 28px;
    height: 28px;
    padding: 0;
    border-radius: 7px;
    display: grid;
    place-items: center;
    color: var(--text);
    background: rgba(5, 7, 13, 0.78);
    opacity: 0;
    transition: opacity 150ms ease;
  }
  .card:hover .folder,
  .folder:focus-visible {
    opacity: 1;
  }
  .meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .title {
    font-size: 15px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta .sub {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    color: var(--text-muted);
    min-width: 0;
  }
  .ellipsis {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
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
  .empty {
    padding: 80px 0;
    text-align: center;
    color: var(--text-muted);
  }
  .big {
    font: 600 18px var(--font-title);
    color: var(--text);
  }
</style>

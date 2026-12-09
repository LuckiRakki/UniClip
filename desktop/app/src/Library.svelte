<script>
  import Carousel from './Carousel.svelte';
  import StatsStrip from './StatsStrip.svelte';
  import { settings } from './settings.svelte.js';
  import { hoverSound, wheelVolume, toggleMute } from './hoverSound.svelte.js';
  // Library (mockup: Library.dc.html). Carousel, stats, selection, sync badges and the other filter
  // chips arrive with their features.
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { formatSize, formatDuration, formatDate } from './format.js';
  import GameIcon from './GameIcon.svelte';
  import Spinner from './Spinner.svelte';
  import MedalImport from './MedalImport.svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { onMount } from 'svelte';

  // view: 'library', 'favorites' or 'collections'.
  let { clips, loaded = true, status, saveKey, onrenamed, onopen, view = 'library', initialGame = '' } = $props();

  let collections = $state([]);
  let collection = $state('');
  const loadCollections = () => invoke('list_collections').then((c) => (collections = c));
  onMount(loadCollections);
  let newCollection = $state(null);
  async function addCollection(e) {
    e.preventDefault();
    try {
      await invoke('new_collection', { name: newCollection });
      collection = newCollection.trim();
      newCollection = null;
      loadCollections();
    } catch (err) {
      bulkError = String(err);
    }
  }
  async function removeCollection() {
    if (!confirm(`Delete the collection "${collection}"? Its clips stay in your library.`)) return;
    await invoke('delete_collection', { name: collection });
    collection = '';
    loadCollections();
    onrenamed?.();
  }

  // Multi-select and the selection bar.
  const selected = new SvelteSet();
  let bulkError = $state('');
  let bulkTag = $state(null);
  let bulkGame = $state(null);
  let bulkMb = $state(20);
  let job = $state(null);
  onMount(() => {
    const un = listen('export', ({ payload }) => job && (job = { ...job, ...payload }));
    return () => un.then((f) => f());
  });
  const paths = () => [...selected];
  async function bulk(fn) {
    bulkError = '';
    try {
      await fn();
      onrenamed?.();
    } catch (err) {
      bulkError = String(err);
    }
  }
  const change = (c) => bulk(() => invoke('set_meta', { paths: paths(), change: c }));
  const allFav = $derived(selected.size > 0 && clips.filter((c) => selected.has(c.path)).every((c) => c.fav));
  function toggleFav(clip, e) {
    e.stopPropagation();
    bulk(() => invoke('set_meta', { paths: [clip.path], change: { fav: !clip.fav } }));
  }
  async function del() {
    const n = selected.size;
    if (!confirm(`Move ${n} ${n === 1 ? 'item' : 'items'} to the Recycle Bin?`)) return;
    await bulk(() => invoke('delete_clips', { paths: paths() }));
    if (!bulkError) selected.clear();
  }
  function compress() {
    const p = clips.filter((c) => selected.has(c.path) && c.kind === 'clip').map((c) => c.path);
    if (!p.length) return (bulkError = 'Pick at least one clip (screenshots are not compressed).');
    job = { progress: 0 };
    invoke('compress_clips', { paths: p, targetMb: bulkMb }).catch((e) => (job = { error: String(e) }));
  }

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
  let game = $state(initialGame);
  let filter = $state('all');
  let sort = $state(0);

  const sorts = [
    ['Newest First', (a, b) => b.modified - a.modified],
    ['Oldest First', (a, b) => a.modified - b.modified],
    ['Largest First', (a, b) => b.size - a.size],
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
    const inView = (c) => (view === 'favorites' ? c.fav : view === 'collections' ? (collection ? c.collections?.includes(collection) : c.collections?.length) : true);
    return clips
      .filter(inView)
      .filter((c) => (!game || c.game === game) && filters.find((f) => f[0] === filter)[2](c))
      .filter((c) => !q || c.title.toLowerCase().includes(q) || c.game.toLowerCase().includes(q) || c.tags?.some((t) => t.includes(q)))
      .sort(sorts[sort][1]);
  });

  function onkey(e) {
    if (e.ctrlKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      document.getElementById('lib-search')?.focus();
    }
  }

  // Hover previews: resting on a clip plays it from the start (sound: hoverSound.svelte.js).
  // Only one plays at a time; a short delay keeps a quick sweep across the grid from loading
  // every clip.
  let playing = $state(null);
  let progress = $state(0);
  let hoverTimer;
  function hoverStart(clip) {
    clearTimeout(hoverTimer);
    if (clip.kind !== 'clip') return;
    hoverTimer = setTimeout(() => {
      playing = clip.path;
      progress = 0;
    }, 180);
  }
  function hoverEnd() {
    clearTimeout(hoverTimer);
    playing = null;
  }
</script>

<svelte:window onkeydown={onkey} />

<header class="bar">
  <label class="search" for="lib-search">
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
    <input id="lib-search" type="search" placeholder="Search Clips, Games and Tags" bind:value={query} />
    <kbd>Ctrl K</kbd>
  </label>
  <span class="grow"></span>
  <button class="ghost" onclick={() => (importing = !importing)} aria-expanded={importing}>Import</button>
  <button class="ghost" onclick={() => invoke('open_clips_folder')}>Open Folder</button>
</header>

<div class="page">
  <div class="page-head">
    <div>
      <h1>{view === 'favorites' ? 'Favorites' : view === 'collections' ? 'Collections' : 'Library'}</h1>
      <span class="sub">{view === 'library' ? clips.length : shown.length} {(view === 'library' ? clips.length : shown.length) === 1 ? 'item' : 'items'} · {formatSize(view === 'library' ? total : shown.reduce((n, c) => n + c.size, 0))}</span>
    </div>
    <select class="ghost" bind:value={game} aria-label="Game">
      <option value="">All Games</option>
      {#each games as [name, count] (name)}
        <option value={name}>{name} ({count})</option>
      {/each}
    </select>
    {#if game && game !== 'Desktop' && renaming === null}
      <button class="ghost" onclick={() => (renaming = game)}>Rename Game</button>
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

  {#if view === 'library' && !query && !game && loaded && clips.length}
    {#if settings.value?.carousel !== false}<Carousel {clips} onopen={(c) => onopen?.(c)} />{/if}
    <StatsStrip {clips} />
  {/if}

  {#if view === 'collections'}
    <div class="chips" role="group" aria-label="Collection">
      <button class:on={!collection} aria-pressed={!collection} onclick={() => (collection = '')}>All Collections</button>
      {#each collections as name (name)}
        <button class:on={collection === name} aria-pressed={collection === name} onclick={() => (collection = name)}>{name} {clips.filter((c) => c.collections?.includes(name)).length}</button>
      {/each}
      {#if newCollection === null}
        <button onclick={() => (newCollection = '')}>+ New Collection</button>
      {:else}
        <form class="inline-form" onsubmit={addCollection}>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={newCollection} placeholder="Collection name" aria-label="Collection name" autofocus onkeydown={(e) => e.key === 'Escape' && (newCollection = null)} />
          <button type="submit">Create</button>
        </form>
      {/if}
      {#if collection}<button class="danger-link" onclick={removeCollection}>Delete Collection</button>{/if}
    </div>
  {/if}

  <div class="chips" role="group" aria-label="Filter">
    {#each filters as [id, label] (id)}
      {#if id === 'all' || counts[id]}
        <button class:on={filter === id} aria-pressed={filter === id} onclick={() => (filter = id)}>{label} {counts[id]}</button>
      {/if}
    {/each}
  </div>

  {#if view !== 'library' && loaded && shown.length === 0 && !query}
    <div class="empty">
      <p class="big">{view === 'favorites' ? 'No Favorites Yet' : collections.length ? 'No Clips in This Collection' : 'No Collections Yet'}</p>
      <p>{view === 'favorites' ? 'Click the star on a clip to keep it here.' : 'Select clips with the box in their corner, then choose Add to Collection.'}</p>
    </div>
  {:else if !loaded}
    <div class="empty"><Spinner size={140} label="Loading Clips" /></div>
  {:else if clips.length === 0}
    <div class="empty">
      <p class="big">Press {saveKey || 'your Save Clip hotkey'} in a game to save your first clip</p>
      <p>
        {#if status?.running}The replay buffer is running on {status.source}.
        {:else if status?.paused}The replay buffer is paused.
        {:else}The replay buffer starts when a game opens.{/if}
      </p>
    </div>
  {:else if shown.length === 0}
    <div class="empty"><p>No Clips Match</p></div>
  {:else}
    <ul class="grid">
      {#each shown as clip (clip.path)}
        <li class="card" class:picked={selected.has(clip.path)}>
          <div class="thumb" onpointerenter={() => hoverStart(clip)} onpointerleave={hoverEnd} onwheel={(e) => playing === clip.path && wheelVolume(e)}>
            {#if clip.thumb}<img src={convertFileSrc(clip.thumb)} alt="" loading="lazy" />{/if}
            {#if playing === clip.path}
              <video class="hover-video" src={convertFileSrc(clip.path)} autoplay loop playsinline muted={hoverSound.muted} bind:volume={hoverSound.volume} ontimeupdate={(e) => (progress = e.currentTarget.currentTime / (e.currentTarget.duration || 1))}></video>
              <div class="scrub-bar" style:width="{progress * 100}%"></div>
            {/if}
            <button class="open" onclick={() => (clip.kind === 'clip' && onopen ? onopen(clip) : invoke('open_clip', { path: clip.path }))} aria-label="Open {clip.title}"></button>
            <button class="folder" onclick={() => invoke('show_clip', { path: clip.path })} aria-label="Show {clip.title} in folder" title="Show in Folder">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M3 7h7l2 2h9v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z" /></svg>
            </button>
            {#if playing === clip.path}
              <button class="mute" onclick={toggleMute} aria-label={hoverSound.muted ? 'Turn sound on' : 'Mute'} title="Scroll over the clip to change the volume">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 9h4l5-4v14l-5-4H4z" /><path d={hoverSound.muted ? 'M16 9l5 6M21 9l-5 6' : 'M16 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12'} /></svg>
                <span class="level" class:show={hoverSound.level && !hoverSound.muted}>{Math.round(hoverSound.volume * 100)}%</span>
              </button>
            {/if}
            {#if clip.duration}<span class="dur">{formatDuration(clip.duration)}</span>{/if}
            <button class="pick" class:show={selected.size > 0} role="checkbox" aria-checked={selected.has(clip.path)} aria-label="Select {clip.title}" onclick={() => (selected.has(clip.path) ? selected.delete(clip.path) : selected.add(clip.path))}>
              {#if selected.has(clip.path)}<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>{/if}
            </button>
            <button class="star" class:on={clip.fav} aria-pressed={!!clip.fav} aria-label="Favorite {clip.title}" title={clip.fav ? 'Remove From Favorites' : 'Add to Favorites'} onclick={(e) => toggleFav(clip, e)}>
              <svg width="15" height="15" viewBox="0 0 24 24" fill={clip.fav ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="m12 3 2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 16.8 6.6 19.7l1.1-6.1-4.5-4.2 6.1-.8z" /></svg>
            </button>
          </div>
          <div class="meta">
            <span class="title" title={clip.title}>{clip.title}</span>
            <span class="sub">
              <GameIcon game={clip.game} />
              <span class="ellipsis">{clip.game} · {formatDate(clip.modified)} · {formatSize(clip.size)}</span>
            </span>
            {#if clip.tags?.length}<span class="tags">{#each clip.tags as t (t)}<span class="tag">{t}</span>{/each}</span>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
{#if selected.size > 0}
    <div class="selbar" role="toolbar" aria-label="Selected clips">
      <span class="count"><b>{selected.size}</b> selected</span>
      <button class="ghost" onclick={() => change({ fav: !allFav })}>{allFav ? 'Unfavorite' : 'Favorite'}</button>
      {#if bulkTag === null}
        <button class="ghost" onclick={() => (bulkTag = '')}>Add Tag</button>
      {:else}
        <form class="inline-form" onsubmit={(e) => (e.preventDefault(), change({ add_tag: bulkTag }), (bulkTag = null))}>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={bulkTag} placeholder="Tag" aria-label="Tag" autofocus onkeydown={(e) => e.key === 'Escape' && (bulkTag = null)} />
          <button type="submit">Add</button>
        </form>
      {/if}
      <select class="ghost" aria-label="Add to collection" onchange={(e) => { const v = e.currentTarget.value; e.currentTarget.value = ''; const name = v === '+' ? prompt('Name for the new collection')?.trim() : v; if (name) change({ add_collection: name }).then(loadCollections); }}>
        <option value="">Add to Collection</option>
        {#each collections as c (c)}<option value={c}>{c}</option>{/each}
        <option value="+">New Collection…</option>
      </select>
      {#if view === 'collections' && collection}
        <button class="ghost" onclick={() => change({ remove_collection: collection })}>Remove From {collection}</button>
      {/if}
      {#if bulkGame === null}
        <button class="ghost" onclick={() => (bulkGame = '')}>Change Game</button>
      {:else}
        <form class="inline-form" onsubmit={(e) => (e.preventDefault(), bulk(() => invoke('set_clip_game', { paths: paths(), game: bulkGame })).then(() => (selected.clear(), (bulkGame = null))))}>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={bulkGame} list="lib-games" placeholder="Game" aria-label="Game" autofocus onkeydown={(e) => e.key === 'Escape' && (bulkGame = null)} />
          <datalist id="lib-games">{#each games as [g] (g)}<option value={g}></option>{/each}</datalist>
          <button type="submit">Move</button>
        </form>
      {/if}
      <span class="grow"></span>
      {#if job && !job.done && !job.error}
        <span class="muted">Compressing… {Math.round(job.progress * 100)}%</span>
        <button class="ghost" onclick={() => invoke('cancel_export')}>Cancel</button>
      {:else if job?.done}
        <span class="muted">Copied {job.count} {job.count === 1 ? 'file' : 'files'} ({formatSize(job.size)}). Paste into Discord with Ctrl+V.</span>
        <button class="ghost" onclick={() => (job = null)}>OK</button>
      {:else}
        <select class="ghost" bind:value={bulkMb} aria-label="Discord size limit">
          <option value={20}>20 MB</option><option value={50}>50 MB</option><option value={500}>500 MB</option>
        </select>
        <button onclick={compress}>Compress for Discord</button>
      {/if}
      <button class="ghost danger" onclick={del}>Delete</button>
      <button class="ghost" onclick={() => selected.clear()} aria-label="Clear selection">Clear</button>
      {#if bulkError || job?.error}<span class="error" role="alert">{bulkError || job.error}</span>{/if}
    </div>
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
    border-bottom: 1px solid var(--line-soft);
    background: var(--scrim);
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
    color: var(--bg);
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
    background: var(--placeholder);
    transition: box-shadow 180ms ease;
  }
  .card:hover .thumb {
    box-shadow: 0 0 0 1px rgba(255, 201, 163, 0.35), 0 14px 34px rgba(196, 127, 160, 0.28);
  }
  .mute .level {
    max-width: 0;
    overflow: hidden;
    opacity: 0;
    transition:
      opacity 0.6s ease,
      max-width 0.6s ease;
  }
  .mute .level.show {
    max-width: 40px;
    opacity: 1;
    transition: none;
  }
  .hover-video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
  }
  .mute {
    position: absolute;
    left: 8px;
    bottom: 8px;
    min-width: 26px;
    height: 26px;
    padding: 0 6px;
    border-radius: 7px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    font-size: 11px;
    font-weight: 600;
    background: rgba(5, 7, 13, 0.75);
    color: #fff;
  }
  .scrub-bar {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    background: var(--accent);
    pointer-events: none;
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
    color: #fff;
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
    color: #fff;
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
  .pick,
  .star {
    position: absolute;
    top: 10px;
    width: 26px;
    height: 26px;
    padding: 0;
    display: grid;
    place-items: center;
    border-radius: 7px;
    background: rgba(5, 7, 13, 0.6);
    border: 1.5px solid rgba(255, 255, 255, 0.55);
    color: #05070d;
    opacity: 0;
    transition: opacity 0.12s;
  }
  .pick {
    left: 10px;
  }
  .star {
    right: 10px;
    border: 0;
    color: #fff;
  }
  .star.on {
    color: var(--peach);
    opacity: 1;
  }
  .card:hover .pick,
  .card:hover .star,
  .pick.show,
  .pick:focus-visible,
  .star:focus-visible {
    opacity: 1;
  }
  .pick[aria-checked='true'] {
    background: var(--peach);
    border-color: var(--peach);
  }
  .card.picked .thumb {
    outline: 2px solid var(--peach);
    outline-offset: -2px;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 2px;
  }
  .tag {
    font-size: 11px;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--text-soft);
  }
  .selbar {
    position: sticky;
    bottom: 16px;
    z-index: 3;
    margin: 20px auto 0;
    max-width: 1100px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-radius: 14px;
    border: 1px solid var(--line-2);
    background: var(--glass);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.5);
  }
  .selbar .count {
    margin-right: 6px;
  }
  .inline-form {
    display: flex;
    gap: 6px;
  }
  .inline-form input {
    width: 140px;
  }
  .danger,
  .danger-link {
    color: var(--danger) !important;
  }
  .danger-link {
    background: none;
    font-weight: 500;
  }
  .muted {
    color: var(--text-muted);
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

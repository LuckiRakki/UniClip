<script>
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { formatSize, formatDuration, formatDate } from './format.js';

  let { clips, status } = $props();

  let query = $state('');
  let game = $state('');
  let sort = $state('newest');

  const sorts = {
    newest: (a, b) => b.modified - a.modified,
    oldest: (a, b) => a.modified - b.modified,
    largest: (a, b) => b.size - a.size,
    game: (a, b) => a.game.localeCompare(b.game) || b.modified - a.modified,
  };

  let games = $derived.by(() => {
    const counts = new Map();
    for (const c of clips) counts.set(c.game, (counts.get(c.game) ?? 0) + 1);
    return [...counts].sort((a, b) => a[0].localeCompare(b[0]));
  });

  let shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return clips
      .filter((c) => (!game || c.game === game) && (!q || c.title.toLowerCase().includes(q) || c.game.toLowerCase().includes(q)))
      .sort(sorts[sort]);
  });

  function onkey(e) {
    if (e.ctrlKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      document.getElementById('search')?.focus();
    }
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="page">
  <header>
    <h1>Library</h1>
    <div class="tools">
      <input id="search" type="search" placeholder="Search clips (Ctrl K)" bind:value={query} aria-label="Search clips" />
      <select bind:value={game} aria-label="Game">
        <option value="">All games ({clips.length})</option>
        {#each games as [name, count] (name)}
          <option value={name}>{name} ({count})</option>
        {/each}
      </select>
      <select bind:value={sort} aria-label="Sort">
        <option value="newest">Newest first</option>
        <option value="oldest">Oldest first</option>
        <option value="largest">Largest first</option>
        <option value="game">Game A to Z</option>
      </select>
    </div>
  </header>

  {#if clips.length === 0}
    <div class="empty">
      <p class="big">Press your Save clip hotkey in a game to save your first clip</p>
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
          <button class="open" onclick={() => invoke('open_clip', { path: clip.path })} title="Open {clip.title}">
            <div class="thumb">
              {#if clip.thumb}
                <img src={convertFileSrc(clip.thumb)} alt="" loading="lazy" />
              {/if}
              {#if clip.duration}<span class="badge">{formatDuration(clip.duration)}</span>{/if}
            </div>
            <div class="meta">
              <span class="title">{clip.title}</span>
              <span class="sub">{clip.game} · {formatDate(clip.modified)} · {formatSize(clip.size)}</span>
            </div>
          </button>
          <button class="folder" onclick={() => invoke('show_clip', { path: clip.path })} aria-label="Show {clip.title} in folder" title="Show in folder">
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M1.5 3.5h4l1.5 1.5h7.5v8h-13z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" /></svg>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .page {
    padding: 28px 32px 40px;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin-bottom: 24px;
  }
  h1 {
    margin: 0;
    font: 600 28px var(--font-title);
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  input[type='search'] {
    width: 220px;
  }
  .grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 20px;
  }
  .card {
    position: relative;
  }
  .open {
    display: block;
    width: 100%;
    padding: 0;
    text-align: left;
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 10px;
    overflow: hidden;
    transition: transform 180ms ease, border-color 180ms ease;
  }
  .open:hover {
    transform: translateY(-3px);
    border-color: var(--line-2);
  }
  .thumb {
    position: relative;
    aspect-ratio: 16 / 9;
    background: var(--surface-2);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .badge {
    position: absolute;
    right: 8px;
    bottom: 8px;
    padding: 1px 6px;
    font-size: 12px;
    border-radius: 6px;
    background: rgb(5 7 13 / 0.8);
  }
  .meta {
    display: flex;
    flex-direction: column;
    padding: 10px 12px 12px;
    min-width: 0;
  }
  .title {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub {
    font-size: 13px;
    color: var(--text-dim);
  }
  .folder {
    position: absolute;
    top: 8px;
    right: 8px;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    color: var(--text);
    background: rgb(5 7 13 / 0.75);
    border-radius: 8px;
    opacity: 0;
    transition: opacity 150ms ease;
  }
  .card:hover .folder,
  .folder:focus-visible {
    opacity: 1;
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

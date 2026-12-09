<script>
  // Games view (mockup: Games.dc.html): every game with clips, a details panel, pinning, rename,
  // merge, and a banner for look-alike names. Custom icons come later.
  import { invoke } from '@tauri-apps/api/core';
  import { formatSize, formatDate } from './format.js';
  import { settings, saveSettings } from './settings.svelte.js';
  import GameIcon from './GameIcon.svelte';

  let { clips, onshow, onchanged } = $props();

  let list = $state(false);
  let sort = $state(0);
  let picked = $state('');
  let renaming = $state(null);
  let merging = $state('');
  let error = $state('');

  const sorts = [
    ['Most Recent', (a, b) => b.last - a.last],
    ['Most Clips', (a, b) => b.count - a.count || b.last - a.last],
    ['A to Z', (a, b) => a.name.localeCompare(b.name)],
  ];
  let games = $derived.by(() => {
    const m = new Map();
    for (const c of clips) {
      const g = m.get(c.game) ?? { name: c.game, count: 0, size: 0, last: 0, medal: 0 };
      g.count++;
      g.size += c.size;
      g.last = Math.max(g.last, c.modified);
      if (c.source === 'medal') g.medal++;
      m.set(c.game, g);
    }
    return [...m.values()].sort(sorts[sort][1]);
  });
  let pinned = $derived(settings.value?.pinned_games ?? []);
  let game = $derived(games.find((g) => g.name === picked) ?? games[0]);

  // "VALORANT" and "Valorant": names that match once case, spaces and symbols are ignored.
  const norm = (n) => n.toLowerCase().replace(/[^a-z0-9]/g, '');
  let lookalike = $derived.by(() => {
    const skip = settings.value?.keep_separate ?? [];
    for (const a of games)
      for (const b of games)
        if (a !== b && norm(a.name) === norm(b.name) && a.count <= b.count && !skip.includes([a.name, b.name].sort().join('|'))) return [a, b];
    return null;
  });

  async function run(fn) {
    error = '';
    try {
      await fn();
      onchanged?.();
    } catch (e) {
      error = String(e);
    }
  }
  const merge = (from, into) => run(async () => (picked = await invoke('rename_game', { old: from, new: into })));
  function rename(e) {
    e.preventDefault();
    const from = game.name;
    run(async () => {
      picked = await invoke('rename_game', { old: from, new: renaming });
      renaming = null;
    });
  }
  function togglePin(name) {
    const next = pinned.includes(name) ? pinned.filter((p) => p !== name) : [...pinned, name];
    saveSettings({ pinned_games: next });
  }
  const keepSeparate = ([a, b]) => saveSettings({ keep_separate: [...(settings.value?.keep_separate ?? []), [a.name, b.name].sort().join('|')] });
  // Desktop, Other and Medal folders left in place aren't folders UniClip manages.
  const managed = (g) => g && g.name !== 'Desktop' && g.name !== 'Other' && g.medal < g.count;
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Games</h1>
      <span class="sub">{games.length} {games.length === 1 ? 'game' : 'games'} · clips are saved in a folder per game</span>
    </div>
    <span class="grow"></span>
    <button class="ghost" onclick={() => (list = !list)}>{list ? 'Grid View' : 'List View'}</button>
    <button class="ghost" onclick={() => (sort = (sort + 1) % sorts.length)} aria-label="Sort: {sorts[sort][0]}, click to change">{sorts[sort][0]}</button>
  </div>

  {#if lookalike}
    {@const [a, b] = lookalike}
    <div class="banner" role="status">
      <GameIcon game={a.name} size={28} />
      <span class="grow">"{a.name}" ({a.count} {a.count === 1 ? 'clip' : 'clips'}{a.medal ? ', from Medal' : ''}) and "{b.name}" ({b.count} {b.count === 1 ? 'clip' : 'clips'}) look like the same game.</span>
      <button class="ghost" onclick={() => keepSeparate(lookalike)}>Keep Separate</button>
      {#if managed(a)}<button onclick={() => merge(a.name, b.name)}>Merge Into {b.name}</button>{/if}
    </div>
  {/if}

  {#if games.length === 0}
    <div class="empty"><p class="big">No Games Yet</p><p>Each game you clip gets its own folder and shows up here.</p></div>
  {:else}
    <div class="layout">
      <ul class:list class="games">
        {#each games as g (g.name)}
          <li>
            <button class="game" class:on={game?.name === g.name} aria-pressed={game?.name === g.name} onclick={() => ((picked = g.name), (renaming = null))} ondblclick={() => onshow(g.name)}>
              <GameIcon game={g.name} size={list ? 32 : 48} />
              <span class="info">
                <b class="ellipsis">{g.name}</b>
                <span>{g.count} {g.count === 1 ? 'clip' : 'clips'} · {formatSize(g.size)}</span>
                <span class="dim">Last clip {formatDate(g.last)}</span>
              </span>
              {#if pinned.includes(g.name)}<span class="badge pin">★ Pinned</span>{:else if g.medal === g.count}<span class="badge">From Medal</span>{/if}
            </button>
          </li>
        {/each}
      </ul>

      {#if game}
        <aside class="detail">
          <div class="head">
            <GameIcon game={game.name} size={64} />
            <div>
              <h2>{game.name}</h2>
              <span class="sub">{game.count} {game.count === 1 ? 'clip' : 'clips'} · {formatSize(game.size)} · last clip {formatDate(game.last)}</span>
            </div>
          </div>
          <button class="wide" onclick={() => onshow(game.name)}>Show {game.count} {game.count === 1 ? 'Clip' : 'Clips'}</button>
          {#if managed(game)}
            <div class="panel">
              <span class="field-label">Folder</span>
              <code>{settings.value?.clips_dir}\{game.name}\</code>
              <span class="dim">Each clip is saved as "{game.name} - date time.mp4". Screenshots go in the same folder.</span>
            </div>
          {/if}
          <div class="actions">
            <button class="action" onclick={() => togglePin(game.name)}>{pinned.includes(game.name) ? 'Unpin From Sidebar' : 'Pin to Sidebar'}</button>
            {#if managed(game)}
              {#if renaming === null}
                <button class="action" onclick={() => (renaming = game.name)}>Rename Game</button>
              {:else}
                <form class="inline" onsubmit={rename}>
                  <!-- svelte-ignore a11y_autofocus -->
                  <input bind:value={renaming} aria-label="New name for {game.name}" autofocus onkeydown={(e) => e.key === 'Escape' && (renaming = null)} />
                  <button type="submit">Save</button>
                </form>
              {/if}
              <label class="inline">
                <span class="action-label">Merge Into</span>
                <select bind:value={merging} aria-label="Merge {game.name} into another game">
                  <option value="">Pick a Game…</option>
                  {#each games.filter((g) => g.name !== game.name) as g (g.name)}<option value={g.name}>{g.name}</option>{/each}
                </select>
                <button disabled={!merging} onclick={() => merge(game.name, merging).then(() => (merging = ''))}>Merge</button>
              </label>
              <button class="action" onclick={() => run(() => invoke('open_game_folder', { game: game.name }))}>Open Folder</button>
            {/if}
          </div>
          {#if error}<p class="error" role="alert">{error}</p>{/if}
          <p class="dim">Icons come from the game's .exe; nothing is looked up online. To move a single clip to another game, select it in the Library and use Change Game.</p>
        </aside>
      {/if}
    </div>
  {/if}
</div>

<style>
  .page {
    padding: 24px 28px;
    min-height: 100%;
    background: var(--space);
    box-sizing: border-box;
  }
  .page-head {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 18px;
  }
  h1 {
    margin: 0;
    font: 600 32px/1.2 var(--font-title);
  }
  h2 {
    margin: 0;
    font: 600 22px/1.2 var(--font-title);
  }
  .sub,
  .dim {
    color: var(--text-muted);
    font-size: 13px;
  }
  .dim {
    color: var(--text-dim);
  }
  .grow {
    flex: 1;
  }
  .ghost {
    background: none;
    color: var(--text);
    border: 1px solid var(--line-2);
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    margin-bottom: 18px;
    border-radius: 12px;
    border: 1px solid var(--line-2);
    background: rgba(19, 24, 42, 0.7);
  }
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 320px;
    gap: 24px;
    align-items: start;
  }
  .games {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 14px;
  }
  .games.list {
    grid-template-columns: 1fr;
    gap: 6px;
  }
  .game {
    position: relative;
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
    padding: 16px;
    text-align: left;
    color: var(--text);
    font-weight: 400;
    background: rgba(11, 15, 26, 0.85);
    border: 1px solid var(--line);
    border-radius: 14px;
  }
  .list .game {
    flex-direction: row;
    align-items: center;
    padding: 10px 14px;
  }
  .game.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent) inset;
  }
  .info {
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: 13px;
    color: var(--text-muted);
  }
  .info b {
    color: var(--text);
    font-size: 15px;
    font-weight: 600;
  }
  .ellipsis {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .badge {
    position: absolute;
    top: 12px;
    right: 14px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .badge.pin {
    color: var(--peach);
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 14px;
    position: sticky;
    top: 24px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .wide {
    width: 100%;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: 12px;
  }
  code {
    font-size: 12px;
    word-break: break-all;
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .action {
    background: none;
    color: var(--text);
    font-weight: 500;
    text-align: left;
    padding: 8px 6px;
  }
  .action-label {
    font-weight: 500;
    padding-left: 6px;
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .inline input,
  .inline select {
    flex: 1;
    min-width: 0;
  }
  .error {
    color: #f0a0a0;
  }
  .empty {
    text-align: center;
    padding: 80px 0;
    color: var(--text-muted);
  }
  .big {
    font-size: 18px;
    color: var(--text);
  }
  button:disabled {
    opacity: 0.5;
  }
</style>

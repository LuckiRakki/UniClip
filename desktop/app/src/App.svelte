<script>
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import Library from './Library.svelte';
  import Clip from './Clip.svelte';
  import Games from './Games.svelte';
  import Orbit from './Orbit.svelte';
  import Settings from './Settings.svelte';
  import Capture from './Capture.svelte';
  import MedalImport from './MedalImport.svelte';
  import GameIcon from './GameIcon.svelte';
  import Logo from './Logo.svelte';
  import Toast from './Toast.svelte';
  import { formatSize } from './format.js';
  import { settings, loadSettings, saveSettings, loadIcons } from './settings.svelte.js';

  let status = $state(null);
  // Orbit is the start screen unless Settings says Library.
  let page = $state(settings.value?.start_page === 'library' ? 'library' : 'orbit');
  // The clip open in the viewer, over the Library.
  let open = $state(null);
  const libraryPages = ['library', 'favorites', 'collections'];
  // A game picked from the sidebar or the Games page filters the Library.
  let gameFilter = $state('');
  function showGame(name) {
    gameFilter = name;
    page = 'library';
    open = null;
  }
  let clips = $state([]);
  // False until the first list arrives, so the Library shows the spinner instead of "no clips".
  let loaded = $state(false);
  let saveKey = $state('');
  // Bumped on every saved clip to replay the logo animation.
  let saves = $state(0);
  // Offered during first-run setup when a Medal folder is on this PC.
  let medal = $state(null);
  // The clip-saved toast, when the window is on screen.
  let toast = $state(null);

  // Opens a clip by path (from the toast), after reloading the list if it's new.
  async function openPath(path) {
    toast = null;
    if (!clips.some((c) => c.path === path)) await loadClips();
    const c = clips.find((c) => c.path === path);
    if (c) {
      page = 'library';
      open = c;
    }
  }

  async function loadKeys() {
    const rows = await invoke('get_hotkeys');
    saveKey = rows.find((r) => r.action === 'save_clip')?.label ?? '';
  }

  async function loadClips() {
    clips = await invoke('list_clips');
    loaded = true;
    loadIcons();
  }

  $effect(() => {
    let lastClip;
    invoke('get_status').then((s) => ((status = s), (lastClip ??= s.last_clip)));
    loadClips();
    loadKeys();
    loadSettings().then(() => {
      if (!settings.value.first_run_done) invoke('medal_find').then((f) => (medal = f));
    });
    const offStatus = listen('status', (e) => {
      status = e.payload;
      if (status.last_clip && status.last_clip !== lastClip) {
        if (lastClip !== undefined) saves++;
        lastClip = status.last_clip;
        loadClips();
      }
    });
    // Thumbnails arrive one by one as the background worker makes them.
    const offClip = listen('clip', (e) => {
      clips = clips.map((c) => (c.path === e.payload.path ? e.payload : c));
    });
    const offToast = listen('toast', (e) => (toast = e.payload));
    const offOpen = listen('open-clip', (e) => {
      invoke('take_pending_open');
      openPath(e.payload);
    });
    invoke('take_pending_open').then((p) => p && openPath(p));
    return () => {
      offToast.then((f) => f());
      offOpen.then((f) => f());
      offStatus.then((f) => f());
      offClip.then((f) => f());
    };
  });

  // Ticks once a second while a recording runs, for its timer.
  let now = $state(Date.now() / 1000);
  $effect(() => {
    if (!status?.recording) return;
    const t = setInterval(() => (now = Date.now() / 1000), 1000);
    return () => clearInterval(t);
  });
  let recTime = $derived.by(() => {
    const s = Math.max(0, Math.round(now - (status?.recording_since ?? now)));
    const h = Math.floor(s / 3600);
    const mm = String(Math.floor((s % 3600) / 60)).padStart(h ? 2 : 1, '0');
    return `${h ? h + ':' : ''}${mm}:${String(s % 60).padStart(2, '0')}`;
  });

  let kept = $derived.by(() => {
    const secs = settings.value?.clip_secs ?? 0;
    return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;
  });
  let cap = $derived(settings.value?.storage_cap_gb ?? 0);
  let used = $derived(clips.reduce((n, c) => n + c.size, 0));
  // Pinned games, or the top games by clip count until something is pinned.
  let topGames = $derived.by(() => {
    const counts = new Map();
    for (const c of clips) counts.set(c.game, (counts.get(c.game) ?? 0) + 1);
    const pinned = (settings.value?.pinned_games ?? []).filter((g) => counts.has(g));
    if (pinned.length) return pinned.map((g) => [g, counts.get(g)]);
    return [...counts].sort((a, b) => b[1] - a[1]).slice(0, 4);
  });

  const icons = {
    orbit: '<circle cx="12" cy="12" r="3"/><ellipse cx="12" cy="12" rx="10" ry="4" transform="rotate(-20 12 12)"/>',
    library: '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
    games: '<rect x="2.5" y="7" width="19" height="11" rx="5.5"/><path d="M7 11v3M5.5 12.5h3"/><circle cx="16" cy="11.5" r="1"/><circle cx="17.5" cy="14" r="1"/>',
    favorites: '<path d="m12 3 2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 16.8 6.6 19.7l1.1-6.1-4.5-4.2 6.1-.8z"/>',
    collections: '<path d="M3 7h7l2 2h9v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/>',
    capture: '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="3.5"/>',
    settings: '<circle cx="12" cy="12" r="3"/><path d="M12 2.5v3M12 18.5v3M4.2 6.5l2.6 1.5M17.2 16l2.6 1.5M4.2 17.5l2.6-1.5M17.2 8l2.6-1.5"/>',
  };
</script>

{#snippet navlink(id, label, count)}
  <button class="navlink" class:active={page === id} aria-current={page === id ? 'page' : undefined} onclick={() => ((page = id), (open = null), (gameFilter = ''))}>
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">{@html icons[id]}</svg>
    <span class="grow">{label}</span>
    {#if count !== undefined}<span class="count">{count}</span>{/if}
  </button>
{/snippet}

<div class="app">
  <aside>
    <div class="brand">
      {#key saves}<Logo />{/key}
      <span>UniClip</span>
    </div>

    {#if status}
      <div class="status" class:on={status.running} title={status.detail ?? ''}>
        <span class="line"><span class="dot" aria-hidden="true"></span>{status.running ? 'Clipping' : status.paused ? 'Paused' : 'Waiting For a Game'}</span>
        <span class="muted">{status.running ? `Last ${kept} Kept · ${status.source}` : status.paused ? 'Resume From the Tray' : 'Starts When a Game Opens'}</span>
        {#if status.mic_muted}<span class="muted">Mic Muted in Clips</span>{/if}
        {#if status.private}<span class="muted">Private App in Front: Recording Black</span>{/if}
        {#if status.running}
          <button class="save" onclick={() => invoke('save_clip')}>Save Clip {#if saveKey}<kbd>{saveKey}</kbd>{/if}</button>
        {/if}
        {#if status.recording}
          <span class="rec-line"><span class="rec-dot" aria-hidden="true"></span>Recording {recTime}</span>
        {/if}
        {#if status.running || status.recording}
          <button class="save" onclick={() => invoke('toggle_recording')}>{status.recording ? 'Stop Recording' : 'Start Recording'}</button>
        {/if}
      </div>
    {/if}

    <nav aria-label="Main">
      {@render navlink('orbit', 'Orbit')}
      {@render navlink('library', 'Library', clips.length)}
      {@render navlink('games', 'Games', new Set(clips.map((c) => c.game)).size)}
      {@render navlink('favorites', 'Favorites', clips.filter((c) => c.fav).length)}
      {@render navlink('collections', 'Collections', clips.filter((c) => c.collections?.length).length)}
    </nav>

    {#if topGames.length}
      <div class="group">
        <span class="heading">{settings.value?.pinned_games?.length ? 'Pinned Games' : 'Top Games'}</span>
        {#each topGames as [name, n] (name)}
          <button class="gamelink" class:active={page === 'library' && gameFilter === name} onclick={() => showGame(name)}>
            <GameIcon game={name} />
            <span class="grow ellipsis">{name}</span><span class="count">{n}</span>
          </button>
        {/each}
      </div>
    {/if}

    <nav class="group" aria-label="Setup">
      <span class="heading">Setup</span>
      {@render navlink('capture', 'Capture & Hotkeys')}
      {@render navlink('settings', 'Settings')}
    </nav>

    <footer>
      <div class="between"><span class="muted">This PC</span><span>{formatSize(used)}{#if cap} / {cap} GB{/if}</span></div>
      {#if cap}
        <div class="bar" role="progressbar" aria-label="Clip storage used" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(Math.min(1, used / (cap * 1e9)) * 100)}>
          <div style="width: {Math.min(100, (used / (cap * 1e9)) * 100)}%" class:over={used > cap * 1e9}></div>
        </div>
      {/if}
      {#if status?.storage_warning}<span class="warn" role="alert">{status.storage_warning}</span>{/if}
      <button class="link" onclick={() => invoke('open_clips_folder')}>Open Clips Folder</button>
    </footer>
  </aside>

  <main>
    {#if settings.value && !settings.value.first_run_done}
      <Capture {status} onchanged={() => (loadKeys(), loadClips())} title="Welcome to UniClip" sub="Check these defaults. Everything here can be changed later in Capture & Hotkeys." />
      {#if medal}
        <div class="setup-medal"><MedalImport found={medal} onimported={loadClips} onclose={() => (medal = null)} /></div>
      {/if}
      <div class="finish">
        <span class="muted">UniClip starts clipping as soon as you open a game.</span>
        <button onclick={() => saveSettings({ first_run_done: true })}>Start Clipping</button>
      </div>
    {:else if libraryPages.includes(page) && open}
      {#key open.path}<Clip clip={open} onclose={() => (open = null)} onsaved={loadClips} />{/key}
    {:else if libraryPages.includes(page)}
      {#key page + gameFilter}<Library view={page} initialGame={page === 'library' ? gameFilter : ''} {clips} {loaded} {status} {saveKey} onrenamed={loadClips} onopen={(c) => (open = c)} />{/key}
    {:else if page === 'orbit'}
      <Orbit {clips} onopen={(c) => ((page = 'library'), (open = c))} onlibrary={() => (page = 'library')} />
    {:else if page === 'games'}
      <Games {clips} onshow={showGame} onchanged={loadClips} />
    {:else if page === 'capture'}
      <Capture {status} onchanged={() => (loadKeys(), loadClips())} />
    {:else}
      <Settings />
    {/if}
  </main>
  {#if toast}
    {#key toast.path}<div class="toast-slot"><Toast data={toast} onopen={openPath} onclose={() => (toast = null)} /></div>{/key}
  {/if}
</div>

<style>
  .toast-slot {
    position: fixed;
    top: 18px;
    right: 22px;
    z-index: 50;
  }
  .app {
    display: grid;
    grid-template-columns: 232px 1fr;
    height: 100vh;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 18px 12px;
    overflow-y: auto;
    border-right: 1px solid var(--line);
    background:
      radial-gradient(1px 1px at 30px 120px, rgba(255, 255, 255, 0.5), transparent),
      radial-gradient(1px 1px at 180px 300px, rgba(255, 255, 255, 0.35), transparent),
      radial-gradient(1.5px 1.5px at 90px 520px, rgba(214, 217, 255, 0.5), transparent),
      radial-gradient(1px 1px at 200px 700px, rgba(255, 255, 255, 0.3), transparent),
      radial-gradient(ellipse 120% 40% at 0% 100%, rgba(127, 141, 224, 0.12), transparent 70%),
      var(--sidebar);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 8px;
    font: 600 19px var(--font-title);
    letter-spacing: -0.01em;
  }
  .brand :global(svg) {
    margin: -4px;
  }
  .status {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
    border-radius: 12px;
    border: 1px solid transparent;
    background:
      linear-gradient(var(--panel), var(--panel)) padding-box,
      linear-gradient(135deg, rgba(196, 127, 160, 0.7), rgba(127, 141, 224, 0.5)) border-box;
    font-size: 13px;
  }
  .status:not(.on) {
    background: var(--surface);
    border-color: var(--line);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }
  .muted {
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-dim);
  }
  .on .dot {
    background: var(--peach);
    animation: pulse 2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      box-shadow: 0 0 0 5px rgba(255, 201, 163, 0.15);
    }
  }
  .save {
    align-self: flex-start;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    font-size: 13px;
    font-weight: 400;
    color: var(--text-muted);
    background: none;
  }
  .save:hover {
    color: var(--text);
  }
  .save kbd {
    font: 12px var(--font-ui);
    padding: 2px 6px;
    border-radius: 5px;
    background: var(--line);
    border: 1px solid var(--switch-off);
    color: var(--text);
  }
  nav,
  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .heading {
    font-size: 12px;
    color: var(--text-dim);
    padding: 0 10px 6px;
  }
  .rec-line {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--danger);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .rec-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #e5484d;
    animation: rec 1.2s ease-in-out infinite;
  }
  @keyframes rec {
    50% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .rec-dot {
      animation: none;
    }
  }
  .navlink,
  .gamelink {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 38px;
    padding: 0 10px;
    border-radius: 8px;
    font-size: 14px;
    font-weight: 500;
    text-align: left;
    color: var(--text-muted);
    background: transparent;
  }
  .gamelink {
    width: 100%;
    height: 34px;
    font-weight: 400;
    color: var(--text-soft);
  }
  .navlink:hover,
  .gamelink:hover {
    background: var(--hover);
    color: var(--text);
  }
  .navlink.active,
  .gamelink.active {
    color: var(--text);
    background: linear-gradient(90deg, rgba(196, 127, 160, 0.22), rgba(127, 141, 224, 0.08));
  }
  .grow {
    flex: 1;
  }
  .ellipsis {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 12px;
    color: var(--text-dim);
  }
  footer {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 12px;
    border-top: 1px solid var(--line);
    font-size: 13px;
  }
  .setup-medal {
    padding: 0 32px 24px;
  }
  .finish {
    position: sticky;
    bottom: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 16px;
    padding: 16px 32px;
    border-top: 1px solid var(--line);
    background: var(--scrim);
    backdrop-filter: blur(8px);
  }
  .finish button {
    padding: 10px 22px;
  }
  .bar {
    align-self: stretch;
    height: 6px;
    border-radius: 3px;
    background: var(--line);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--text);
  }
  .bar div.over {
    background: var(--peach);
  }
  .warn {
    font-size: 12px;
    color: var(--peach);
  }
  .between {
    align-self: stretch;
    display: flex;
    justify-content: space-between;
  }
  main {
    overflow-y: auto;
    background: var(--space);
  }
</style>

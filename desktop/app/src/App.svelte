<script>
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import Library from './Library.svelte';
  import Settings from './Settings.svelte';
  import Hotkeys from './Hotkeys.svelte';
  import { formatSize } from './format.js';

  let status = $state(null);
  let page = $state('library');
  let clips = $state([]);
  let saveKey = $state('');

  async function loadKeys() {
    const rows = await invoke('get_hotkeys');
    saveKey = rows.find((r) => r.action === 'save_clip')?.label ?? '';
  }

  async function loadClips() {
    clips = await invoke('list_clips');
  }

  $effect(() => {
    invoke('get_status').then((s) => (status = s));
    loadClips();
    loadKeys();
    let lastClip = null;
    const offStatus = listen('status', (e) => {
      status = e.payload;
      if (status.last_clip && status.last_clip !== lastClip) {
        lastClip = status.last_clip;
        loadClips();
      }
    });
    // Thumbnails arrive one by one as the background worker makes them.
    const offClip = listen('clip', (e) => {
      clips = clips.map((c) => (c.path === e.payload.path ? e.payload : c));
    });
    return () => {
      offStatus.then((f) => f());
      offClip.then((f) => f());
    };
  });

  let used = $derived(clips.reduce((n, c) => n + c.size, 0));
</script>

<div class="app">
  <aside>
    <div class="brand">
      <img src="/icon.svg" alt="" width="28" height="28" />
      <span>UniClip</span>
    </div>

    {#if status}
      <button class="status" class:on={status.running} onclick={() => (page = 'settings')} title={status.detail ?? ''}>
        <span class="dot" aria-hidden="true"></span>
        <span class="status-text">
          {#if status.running}
            <strong>Clipping</strong>
            <span>{status.source}</span>
          {:else if status.paused}
            <strong>Paused</strong>
            <span>Resume from the tray</span>
          {:else}
            <strong>Waiting</strong>
            <span>Starts when a game opens</span>
          {/if}
        </span>
      </button>
      {#if status.running}
        <button class="save" onclick={() => invoke('save_clip')}>Save clip {#if saveKey}<kbd>{saveKey}</kbd>{/if}</button>
      {/if}
    {/if}

    <nav>
      <button class:active={page === 'library'} aria-current={page === 'library' ? 'page' : undefined} onclick={() => (page = 'library')}>Library</button>
      <button class:active={page === 'hotkeys'} aria-current={page === 'hotkeys' ? 'page' : undefined} onclick={() => (page = 'hotkeys')}>Hotkeys</button>
      <button class:active={page === 'settings'} aria-current={page === 'settings' ? 'page' : undefined} onclick={() => (page = 'settings')}>Settings</button>
    </nav>

    <footer>
      <span>{clips.length} {clips.length === 1 ? 'clip' : 'clips'} · {formatSize(used)}</span>
      <button class="link" onclick={() => invoke('open_clips_folder')}>Open folder</button>
    </footer>
  </aside>

  <main>
    {#if page === 'library'}
      <Library {clips} {status} />
    {:else if page === 'hotkeys'}
      <Hotkeys onchanged={loadKeys} />
    {:else}
      <Settings onsaved={loadClips} />
    {/if}
  </main>
</div>

<style>
  .app {
    display: grid;
    grid-template-columns: 220px 1fr;
    height: 100vh;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px 14px;
    background: var(--sidebar);
    border-right: 1px solid var(--line);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 6px 8px;
    font: 600 18px var(--font-title);
  }
  .status {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    text-align: left;
    padding: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 10px;
    color: var(--text);
  }
  .status-text {
    display: flex;
    flex-direction: column;
    font-size: 13px;
    color: var(--text-muted);
  }
  .status-text strong {
    color: var(--text);
    font-weight: 600;
    font-size: 14px;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    margin-top: 7px;
    border-radius: 50%;
    background: var(--text-dim);
  }
  .status.on .dot {
    background: var(--accent);
    animation: pulse 2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      box-shadow: 0 0 0 5px rgb(226 180 166 / 0.15);
    }
  }
  .save kbd {
    font: 12px var(--font-ui);
    opacity: 0.7;
    margin-left: 4px;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: 8px;
  }
  nav button {
    text-align: left;
    background: none;
    color: var(--text-muted);
    padding: 8px 10px;
  }
  nav button:hover {
    color: var(--text);
    background: var(--surface);
  }
  nav button.active {
    color: var(--text);
    background: var(--surface-2);
  }
  footer {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 0 6px;
    font-size: 12px;
    color: var(--text-dim);
  }
  main {
    overflow-y: auto;
    background:
      radial-gradient(ellipse 60% 220px at 50% -60px, rgb(196 127 160 / 0.12), transparent),
      var(--bg);
  }
</style>

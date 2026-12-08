<script>
  import { invoke } from '@tauri-apps/api/core';

  let { onchanged } = $props();

  const names = {
    save_clip: ['Save clip', 'Saves the last part of the replay buffer.'],
    open_app: ['Open UniClip', 'Opens this window from anywhere.'],
    pause: ['Pause or resume buffer', 'Stops capture until you press it again.'],
    desktop_clipping: ['Desktop clipping on or off', 'Records the desktop when no game is running.'],
  };
  const modifiers = new Set(['Control', 'Shift', 'Alt', 'Meta', 'AltGraph']);

  let rows = $state([]);
  let recording = $state(null);
  let error = $state('');

  async function load() {
    rows = await invoke('get_hotkeys');
  }

  $effect(() => {
    load();
    // Leaving the page mid-recording must turn the hotkeys back on.
    return () => {
      if (recording) invoke('suspend_hotkeys', { suspend: false });
    };
  });

  async function startRecording(action) {
    error = '';
    recording = action;
    await invoke('suspend_hotkeys', { suspend: true });
  }

  async function finish(action, combo) {
    recording = null;
    try {
      if (combo !== null) await invoke('set_hotkey', { action, combo });
      else await invoke('suspend_hotkeys', { suspend: false });
    } catch (e) {
      error = String(e);
      await invoke('suspend_hotkeys', { suspend: false });
    }
    await load();
    onchanged?.();
  }

  function onkeydown(e) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    // Any key works, alone or with modifiers (Numpad *, - and + on their own are fine).
    if (modifiers.has(e.key)) return;
    const combo = [e.ctrlKey && 'ctrl', e.altKey && 'alt', e.shiftKey && 'shift', e.metaKey && 'super', e.code].filter(Boolean).join('+');
    finish(recording, combo);
  }
</script>

<svelte:window {onkeydown} />

<div class="page">
  <h1>Hotkeys</h1>
  <p class="intro">Click a hotkey, then press any key or combo. They work in games and on the desktop.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  <section>
    {#each rows as row (row.action)}
      <div class="row">
        <div class="what">
          <span class="name">{names[row.action][0]}</span>
          <span class="hint">{names[row.action][1]}</span>
          {#if !row.ok}<span class="warn">Another app is using {row.label}. Pick a different combo.</span>{/if}
        </div>
        <div class="actions">
        {#if recording === row.action}
          <button class="small" onclick={() => finish(row.action, null)}>Cancel</button>
        {:else if row.combo}
          <button class="small" onclick={() => finish(row.action, '')} aria-label="Clear hotkey for {names[row.action][0]}">Clear</button>
        {/if}
        <button class="bind" class:recording={recording === row.action} class:unset={!row.combo} onclick={() => startRecording(row.action)} aria-label="Change hotkey for {names[row.action][0]}, now {row.label || 'not set'}">
          {#if recording === row.action}Press keys…{:else if row.combo}{row.label}{:else}Not set{/if}
        </button>
        </div>
      </div>
    {/each}
  </section>
  <p class="hint more">Screenshot, recording, markers and mic mute hotkeys arrive with those features.</p>
</div>

<style>
  .page {
    padding: 28px 32px 40px;
    max-width: 640px;
  }
  h1 {
    margin: 0;
    font: 600 28px var(--font-title);
  }
  .intro {
    margin: 8px 0 0;
    color: var(--text-muted);
  }
  section {
    margin-top: 16px;
    padding: 8px 20px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 14px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 10px 0;
  }
  .row + .row {
    border-top: 1px solid var(--line);
  }
  .what {
    display: flex;
    flex-direction: column;
  }
  .name {
    font-weight: 600;
  }
  .hint {
    font-size: 13px;
    color: var(--text-dim);
  }
  .more {
    margin-top: 12px;
  }
  .warn {
    font-size: 13px;
    color: var(--accent);
  }
  .error {
    color: var(--accent);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .small {
    padding: 4px 10px;
    font-size: 13px;
    color: var(--text-muted);
    background: none;
  }
  .small:hover {
    color: var(--text);
  }
  .bind {
    flex: none;
    min-width: 120px;
    color: var(--text);
    background: var(--surface-2);
    border: 1px solid var(--line-2);
    font-variant-numeric: tabular-nums;
  }
  .bind.unset {
    color: var(--text-dim);
  }
  .bind.recording {
    border-color: var(--accent);
    color: var(--accent);
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      box-shadow: 0 0 0 4px rgb(226 180 166 / 0.18);
    }
  }
</style>

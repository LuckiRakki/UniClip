<script>
  import { invoke } from '@tauri-apps/api/core';

  let { onchanged } = $props();

  const names = {
    save_clip: ['Save Clip', 'Saves the last part of the replay buffer.'],
    screenshot: ['Screenshot', 'Full-size PNG of what UniClip is capturing.'],
    record: ['Start or Stop Recording', 'Records everything until you press it again, straight to disk.'],
    marker: ['Drop a Marker', 'Marks this moment. Saved clips show it on the trim timeline.'],
    open_app: ['Open UniClip', 'Opens this window from anywhere.'],
    pause: ['Pause or Resume Buffer', 'Stops capture until you press it again.'],
    desktop_clipping: ['Desktop Clipping On or Off', 'Records the desktop when no game is running.'],
    mute_mic: ['Mute Mic in Clips', 'Silences your mic track. Does not affect voice chat.'],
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

<section class="panel" aria-labelledby="hk-title">
  <div class="head">
    <h2 id="hk-title">Hotkeys</h2>
    <span class="hint">Click one, then press any key or combo</span>
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div>
    {#each rows as row (row.action)}
      <div class="row">
        <div class="what">
          <span>{names[row.action][0]}</span>
          <small>{names[row.action][1]}</small>
          {#if !row.ok}<small class="warn">Another app is using {row.label}. Pick a different combo.</small>{/if}
        </div>
        {#if recording === row.action}
          <button class="small" onclick={() => finish(row.action, null)}>Cancel</button>
        {:else if row.combo}
          <button class="small" onclick={() => finish(row.action, '')} aria-label="Clear hotkey for {names[row.action][0]}">Clear</button>
        {/if}
        <button class="bind" class:recording={recording === row.action} class:unset={!row.combo} onclick={() => startRecording(row.action)} aria-label="Change hotkey for {names[row.action][0]}, now {row.label || 'not set'}">
          {#if recording === row.action}Press Keys…{:else if row.combo}{row.label}{:else}Not Set{/if}
        </button>
      </div>
    {/each}
  </div>
  <span class="hint">Recording and marker hotkeys arrive with those features.</span>
</section>

<style>
  .head {
    display: flex;
    align-items: baseline;
    gap: 12px;
  }
  .head h2 {
    flex: 1;
  }
  .row {
    min-height: 52px;
  }
  .warn {
    color: var(--accent) !important;
  }
  .error {
    margin: 0;
    color: var(--accent);
  }
  .small {
    padding: 4px 8px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-muted);
    background: none;
  }
  .small:hover {
    color: var(--text);
  }
  .bind {
    flex: none;
    min-width: 128px;
    height: 36px;
    padding: 0 12px;
    border-radius: 9px;
    border: 1px solid var(--line-2);
    background: var(--surface-2);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }
  .bind.unset {
    color: var(--text-dim);
    font-weight: 500;
  }
  .bind.recording {
    border-color: var(--accent);
    color: var(--accent);
    animation: listen 1s ease-in-out infinite;
  }
  @keyframes listen {
    50% {
      border-color: var(--line-2);
    }
  }
</style>

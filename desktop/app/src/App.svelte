<script>
  // Placeholder status screen for the app shell; the Library and Settings UI come in a later PR.
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';

  let status = $state(null);

  async function refresh() {
    status = await invoke('get_status');
  }

  $effect(() => {
    refresh();
    const un = listen('status', (e) => (status = e.payload));
    return () => un.then((f) => f());
  });
</script>

<main>
  <h1>UniClip</h1>
  {#if status}
    <p class="state" class:running={status.running}>
      {status.running ? `Capturing ${status.source}` : status.paused ? 'Replay buffer paused' : 'Waiting for a game'}
    </p>
    {#if status.detail}<p class="muted">{status.detail}</p>{/if}
    {#if status.last_clip}<p class="muted">Last clip: {status.last_clip}</p>{/if}
    <div class="actions">
      <button onclick={() => invoke('save_clip')} disabled={!status.running}>Save clip (Alt+F10)</button>
      <button class="secondary" onclick={() => invoke('open_clips_folder')}>Open clips folder</button>
    </div>
  {/if}
</main>

<style>
  main {
    padding: 32px;
  }
  h1 {
    margin: 0 0 16px;
    font-size: 20px;
    font-weight: 600;
  }
  .state {
    color: var(--text-muted);
    margin: 0 0 4px;
  }
  .state.running {
    color: var(--accent);
  }
  .muted {
    color: var(--text-dim);
    margin: 0 0 4px;
    word-break: break-all;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 20px;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>

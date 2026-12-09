<script>
  // Import from Medal (mockup: MedalImport.dc.html). Used from the Library's Import button and
  // as an optional first-run step when a Medal folder is found.
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { formatSize } from './format.js';
  import Spinner from './Spinner.svelte';

  let { found = $bindable(null), onimported, onclose } = $props();

  let mode = $state('copy');
  let progress = $state(null);
  let finished = $state(false);

  const modes = [
    ['copy', 'Copy', 'Safest. Medal keeps its files too.'],
    ['move', 'Move', 'Frees space. Files move into your UniClip folder.'],
    ['leave', 'Leave in Place', 'UniClip indexes them where they are.'],
  ];
  const verbs = { copy: 'Copy', move: 'Move', leave: 'Index' };

  $effect(() => {
    if (found === null) invoke('medal_find').then((f) => (found = f ?? undefined));
    const off = listen('medal', (e) => {
      progress = e.payload.progress;
      if (e.payload.finished) {
        finished = true;
        onimported?.();
      }
    });
    return () => off.then((f) => f());
  });

  async function pick() {
    const f = await invoke('medal_pick');
    if (f) found = f;
  }

  function start() {
    progress = { done: 0, total: found.count, imported: 0, duplicates: 0, failed: 0, current: '', titles: 0, favorites: 0 };
    invoke('medal_import', { dir: found.dir, mode });
  }

  let pct = $derived(progress?.total ? Math.round((progress.done / progress.total) * 100) : 0);
</script>

<section class="panel" aria-labelledby="medal-title">
  {#if !progress}
    <div>
      <h2 id="medal-title">Bring Your Medal Clips Along?</h2>
      <span class="hint">
        {found ? 'We found a Medal clips folder on this PC. UniClip can import it so your whole history is in one library.' : 'Pick the folder Medal saves clips to (Medal > Settings > PC Storage).'}
      </span>
    </div>
    <div class="folder">
      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M3 7h7l2 2h9v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z" /></svg>
      <div class="what">
        {#if found === null}
          <span class="looking"><Spinner size={28} label="Looking for Medal clips" /> Looking For Medal Clips…</span>
        {:else if found}
          <span class="path" title={found.dir}>{found.dir}</span>
          <small>{found.count} clips · {found.games} games · {formatSize(found.size)}</small>
        {:else}
          <span>No Medal Folder Found</span>
        {/if}
      </div>
      <button class="ghost" onclick={pick}>{found ? 'Choose Another Folder' : 'Choose Folder'}</button>
    </div>
    {#if found?.count}
      <div class="modes" role="radiogroup" aria-label="How to import">
        {#each modes as [id, label, desc] (id)}
          <button role="radio" aria-checked={mode === id} onclick={() => (mode = id)}>
            <span class="radio" aria-hidden="true"></span>
            <span class="what"><span>{label}</span><small>{desc}</small></span>
            <small>{id === 'copy' ? `+${formatSize(found.size)}` : '0 GB extra'}</small>
          </button>
        {/each}
      </div>
    {:else if found}
      <p class="hint">That folder has no clips UniClip can read.</p>
    {/if}
    <span class="hint">Game and date come from Medal's folders and file times. Clips that only live in Medal's cloud can't be imported; download them from Medal first.</span>
    <div class="actions">
      <button class="ghost" onclick={onclose}>Skip for Now</button>
      <span class="grow"></span>
      <button disabled={!found?.count} onclick={start}>{verbs[mode]} {found?.count ?? 0} Clips</button>
    </div>
  {:else}
    <div>
      <h2 id="medal-title">{finished ? 'Your Medal Clips Are In' : 'Importing From Medal…'}</h2>
      <span class="hint">Runs in the background. You can keep using UniClip.</span>
    </div>
    <div class="between"><span>{finished ? `${progress.imported} clips added, tagged Medal` : `${progress.done} of ${progress.total} clips`}</span><span>{finished ? 100 : pct}%</span></div>
    <div class="bar" role="progressbar" aria-label="Import progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow={finished ? 100 : pct}>
      <div style="width: {finished ? 100 : pct}%"></div>
    </div>
    <span class="hint">{finished ? 'Find them under the From Medal filter in your Library.' : progress.current ? `Now: ${progress.current}` : ''}</span>
    <div class="note">
      <span>Imported {progress.imported} · already in library {progress.duplicates}{progress.failed ? ` · failed ${progress.failed}` : ''}{progress.titles ? ` · ${progress.titles} Medal titles kept` : ''}{progress.favorites ? ` · ${progress.favorites} favorites` : ''}</span><b>{verbs[mode]}</b>
    </div>
    {#if finished}
      <div class="actions"><span class="grow"></span><button onclick={onclose}>Done</button></div>
    {/if}
  {/if}
</section>

<style>
  .folder {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--surface-2);
    color: var(--text-muted);
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--text);
    text-align: left;
  }
  .what small,
  .modes small {
    font-size: 12px;
    color: var(--text-muted);
  }
  .looking {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .modes {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .modes button {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 16px;
    border-radius: 12px;
    border: 1px solid var(--line-2);
    background: transparent;
    color: var(--text);
    font-weight: 400;
  }
  .modes button[aria-checked='true'] {
    border-color: var(--accent);
    background: rgba(226, 180, 166, 0.08);
  }
  .radio {
    flex: none;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 2px solid var(--line-2);
  }
  [aria-checked='true'] .radio {
    border-color: var(--accent);
    background: radial-gradient(var(--accent) 45%, transparent 50%);
  }
  .actions,
  .between {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .between {
    justify-content: space-between;
    font-size: 14px;
  }
  .grow {
    flex: 1;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .bar {
    height: 8px;
    border-radius: 4px;
    background: var(--line);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--primary);
    transition: width 350ms ease;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar div {
      transition: none;
    }
  }
</style>

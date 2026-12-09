<script>
  import { invoke } from '@tauri-apps/api/core';

  let { onsaved } = $props();

  let s = $state(null);
  let autostart = $state(false);
  let error = $state('');
  let saved = $state(false);

  const presets = {
    light: { label: 'Light', fps: 30, mbps: 10 },
    balanced: { label: 'Balanced', fps: 60, mbps: 20 },
    high: { label: 'High', fps: 60, mbps: 40 },
  };
  const lengths = [15, 30, 60, 120, 300];

  $effect(() => {
    invoke('get_settings').then((v) => (s = v));
    invoke('get_autostart').then((v) => (autostart = v));
  });

  let preset = $derived(s ? (Object.entries(presets).find(([, p]) => p.fps === s.fps && p.mbps === s.mbps)?.[0] ?? 'custom') : 'balanced');
  // bitrate x length / 8, plus 10% container overhead (ROADMAP 1a).
  let bufferMb = $derived(s ? Math.round(((s.mbps * s.clip_secs) / 8) * 1.1) : 0);

  async function save(change) {
    const next = { ...s, ...change };
    try {
      await invoke('set_settings', { settings: next });
      s = next;
      error = '';
      saved = true;
      setTimeout(() => (saved = false), 1500);
      if ('clips_dir' in change) onsaved?.();
    } catch (e) {
      error = String(e);
    }
  }

  async function changeFolder() {
    const dir = await invoke('pick_folder');
    if (dir) save({ clips_dir: dir });
  }

  async function toggleAutostart() {
    autostart = await invoke('set_autostart', { on: !autostart });
  }

  function fmtLen(secs) {
    return secs < 60 ? `${secs} s` : `${secs / 60} min`;
  }
</script>

<div class="page">
  <header>
    <h1>Settings</h1>
    <span class="saved" class:show={saved} aria-live="polite">{saved ? 'Saved' : ''}</span>
  </header>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if s}
    <section>
      <h2>Replay buffer</h2>
      <div class="row">
        <label for="len">Clip length</label>
        <select id="len" value={s.clip_secs} onchange={(e) => save({ clip_secs: +e.currentTarget.value })}>
          {#each lengths as l (l)}<option value={l}>{fmtLen(l)}</option>{/each}
          {#if !lengths.includes(s.clip_secs)}<option value={s.clip_secs}>{fmtLen(s.clip_secs)}</option>{/if}
        </select>
      </div>
      <div class="row">
        <span id="mode-label">Keep the buffer in</span>
        <div class="segmented" role="radiogroup" aria-labelledby="mode-label">
          {#each [['disk', 'Disk'], ['ram', 'RAM']] as [v, label] (v)}
            <button role="radio" aria-checked={s.buffer_mode === v} class:on={s.buffer_mode === v} onclick={() => save({ buffer_mode: v })}>{label}</button>
          {/each}
        </div>
      </div>
      <p class="hint">
        {#if s.buffer_mode === 'disk'}
          About 2 second pieces in a temp folder, oldest deleted as new ones arrive. Uses about {bufferMb} MB of disk and little RAM.
        {:else}
          Keeps the buffer in memory, about {bufferMb} MB, with no disk writes until you save. Good for slow hard drives.
        {/if}
      </p>
    </section>

    <section>
      <h2>Video</h2>
      <div class="row">
        <span id="q-label">Quality</span>
        <div class="segmented" role="radiogroup" aria-labelledby="q-label">
          {#each Object.entries(presets) as [k, p] (k)}
            <button role="radio" aria-checked={preset === k} class:on={preset === k} onclick={() => save({ fps: p.fps, mbps: p.mbps })}>{p.label}</button>
          {/each}
        </div>
      </div>
      <p class="hint">{s.fps} fps at {s.mbps} Mbps, at the game's own resolution. A {fmtLen(s.clip_secs)} clip is about {bufferMb} MB.</p>
      <div class="row">
        <label for="enc">Encoder</label>
        <select id="enc" value={s.encoder} onchange={(e) => save({ encoder: e.currentTarget.value })}>
          <option value="auto">Automatic</option>
          <option value="h264_amf">AMD (AMF)</option>
          <option value="h264_nvenc">NVIDIA (NVENC)</option>
        </select>
      </div>
    </section>

    <section>
      <h2>Audio</h2>
      <p class="hint">Clips get one track with everything mixed (what video players play), plus each source on its own track for editors.</p>
      {@render toggle('Game and system sound', s.system_audio, () => save({ system_audio: !s.system_audio }))}
      {@render toggle('Microphone', s.mic, () => save({ mic: !s.mic }))}
    </section>

    <section>
      <h2>Notifications</h2>
      {@render toggle('Play a sound when a clip is saved', s.save_sound, () => save({ save_sound: !s.save_sound }))}
    </section>

    <section>
      <h2>Desktop clipping</h2>
      {@render toggle('Clip the desktop when no game is running', s.desktop_clipping, () => save({ desktop_clipping: !s.desktop_clipping }))}
      <p class="hint">
        Records your main monitor whenever no game is open, so anything on screen can end up in a clip.
        {#if s.buffer_mode === 'disk'}In Disk mode that writes about {Math.round((s.mbps * 3600) / 8 / 1000)} GB an hour to your drive.{/if}
      </p>
    </section>

    <section>
      <h2>Storage</h2>
      <div class="row">
        <span class="path" title={s.clips_dir}>{s.clips_dir}</span>
        <button class="secondary" onclick={changeFolder}>Change</button>
      </div>
      <p class="hint">Clips are saved in one folder per game.</p>
    </section>

    <section>
      <h2>General</h2>
      {@render toggle('Start with Windows', autostart, toggleAutostart)}
    </section>
  {/if}
</div>

{#snippet toggle(label, on, onclick)}
  <div class="row">
    <span>{label}</span>
    <button class="switch" role="switch" aria-checked={on} aria-label={label} class:on {onclick}><span></span></button>
  </div>
{/snippet}

<style>
  .page {
    padding: 28px 32px 40px;
    max-width: 640px;
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 16px;
    margin-bottom: 8px;
  }
  h1 {
    margin: 0;
    font: 600 28px var(--font-title);
  }
  .saved {
    font-size: 13px;
    color: var(--ok);
    opacity: 0;
    transition: opacity 150ms ease;
  }
  .saved.show {
    opacity: 1;
  }
  section {
    margin-top: 16px;
    padding: 16px 20px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 14px;
  }
  h2 {
    margin: 0 0 8px;
    font: 600 16px var(--font-title);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 40px;
  }
  .hint {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--text-dim);
  }
  .error {
    color: var(--accent);
  }
  .path {
    font-size: 13px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .segmented {
    display: flex;
    padding: 3px;
    gap: 2px;
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .segmented button {
    padding: 4px 14px;
    color: var(--text-muted);
    background: none;
    border-radius: 6px;
  }
  .segmented button.on {
    color: #1a1020;
    background: var(--primary);
  }
  .switch {
    position: relative;
    flex: none;
    width: 40px;
    height: 22px;
    padding: 0;
    border-radius: 11px;
    background: var(--surface-2);
    border: 1px solid var(--line-2);
  }
  .switch span {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--text-muted);
    transition: transform 150ms ease;
  }
  .switch.on {
    background: var(--primary);
    border-color: transparent;
  }
  .switch.on span {
    transform: translateX(18px);
    background: #1a1020;
  }
</style>

<script>
  // Capture & Hotkeys (mockup: Capture.dc.html): buffer, quality, audio and desktop clipping on the
  // left, hotkeys and storage on the right.
  import { invoke } from '@tauri-apps/api/core';
  import Hotkeys from './Hotkeys.svelte';
  import { settings, loadSettings, saveSettings } from './settings.svelte.js';

  let { status, onchanged, title = 'Capture & Hotkeys', sub = 'Changes apply right away. The buffer restarts when capture settings change.' } = $props();

  const presets = [
    // As in the mockup: each preset sets resolution, frame rate and bitrate.
    { id: 'light', label: 'Light', sub: '1080p30 · 10 Mbps', max_height: 1080, fps: 30, mbps: 10 },
    { id: 'balanced', label: 'Balanced', sub: '1080p60 · 20 Mbps', max_height: 1080, fps: 60, mbps: 20 },
    { id: 'high', label: 'High', sub: '1440p60 · 40 Mbps', max_height: 1440, fps: 60, mbps: 40 },
  ];
  const lengths = [15, 30, 60, 120, 300];
  const audioSources = [
    { on: 'system_audio', vol: 'system_volume', label: 'Game and System Sound', hint: 'Default output' },
    { on: 'discord_audio', vol: 'discord_volume', label: 'Discord', hint: 'Voice chat on its own track when Discord is open' },
    { on: 'mic', vol: 'mic_volume', label: 'Microphone', hint: 'Default input' },
  ];

  $effect(() => {
    loadSettings();
  });

  let s = $derived(settings.value);
  // bitrate x length / 8, plus 10% container overhead (ROADMAP 1a).
  let clipMb = $derived(s ? Math.round(((s.mbps * s.clip_secs) / 8) * 1.1) : 0);

  function fmtLen(secs) {
    return secs < 60 ? `${secs} s` : `${secs / 60} min`;
  }

  async function changeFolder() {
    const dir = await invoke('pick_folder');
    if (dir && (await saveSettings({ clips_dir: dir }))) onchanged?.();
  }

  // Private apps: typed as a program name; ".exe" is added when left out.
  let privateApp = $state('');
  function addPrivate(e) {
    e.preventDefault();
    let a = privateApp.trim().split(/[\\/]/).pop();
    if (!a) return;
    if (!/\.exe$/i.test(a)) a += '.exe';
    const list = settings.value.privacy_apps ?? [];
    if (!list.some((x) => x.toLowerCase() === a.toLowerCase())) saveSettings({ privacy_apps: [...list, a] });
    privateApp = '';
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>{title}</h1>
      <span class="sub">{sub}</span>
    </div>
    {#if status}
      <div class="pill">
        <span class="dot" class:on={status.running}></span>
        {status.running ? `Clipping ${status.source}` : status.paused ? 'Paused' : 'Waiting For a Game'}
      </div>
    {/if}
  </div>
  {#if settings.error}<p class="error" role="alert">{settings.error}</p>{/if}

  {#if s}
    <div class="cols">
      <div class="col">
        <section class="panel">
          <div>
            <h2>Replay Buffer</h2>
            <span class="hint">Always keeps the last moments so a hotkey can save them.</span>
          </div>
          <div class="group">
            <span class="field-label" id="len-label">Length</span>
            <div class="options" style="--n: {lengths.length}" role="radiogroup" aria-labelledby="len-label">
              {#each lengths as l (l)}
                <button role="radio" aria-checked={s.clip_secs === l} onclick={() => saveSettings({ clip_secs: l })}>{fmtLen(l)}</button>
              {/each}
            </div>
          </div>
          <div class="group">
            <span class="field-label" id="mode-label">Keep the Buffer In</span>
            <div class="options" style="--n: 2" role="radiogroup" aria-labelledby="mode-label">
              <button class="tall" role="radio" aria-checked={s.buffer_mode === 'disk'} onclick={() => saveSettings({ buffer_mode: 'disk' })}>
                <b>Disk</b><small>Low RAM · Recommended</small>
              </button>
              <button class="tall" role="radio" aria-checked={s.buffer_mode === 'ram'} onclick={() => saveSettings({ buffer_mode: 'ram' })}>
                <b>RAM</b><small>No Disk Writes · For Slow Drives</small>
              </button>
            </div>
            <div class="note">
              <span>{s.buffer_mode === 'disk' ? 'About 2 s pieces in a temp folder, oldest deleted first' : 'Held in memory until you save'}</span>
              <b>{s.buffer_mode === 'disk' ? `${clipMb} MB on disk` : `${clipMb} MB of RAM`}</b>
            </div>
          </div>
        </section>

        <section class="panel">
          <h2>Video Quality</h2>
          <div class="options" style="--n: 3" role="radiogroup" aria-label="Quality preset">
            {#each presets as p (p.id)}
              <button class="tall" role="radio" aria-checked={s.max_height === p.max_height && s.fps === p.fps && s.mbps === p.mbps} onclick={() => saveSettings({ max_height: p.max_height, fps: p.fps, mbps: p.mbps })}>
                <b>{p.label}</b><small>{p.sub}</small>
              </button>
            {/each}
          </div>
          <div class="selects">
            <label class="group">
              <span class="field-label">Resolution</span>
              <select value={s.max_height} onchange={(e) => saveSettings({ max_height: +e.currentTarget.value })}>
                <option value={0}>Native</option>
                {#each [1440, 1080, 720] as h (h)}<option value={h}>{h}p</option>{/each}
              </select>
            </label>
            <label class="group">
              <span class="field-label">Frame Rate</span>
              <select value={s.fps} onchange={(e) => saveSettings({ fps: +e.currentTarget.value })}>
                {#each [30, 60, 120] as f (f)}<option value={f}>{f} fps</option>{/each}
              </select>
            </label>
            <label class="group">
              <span class="field-label">Bitrate</span>
              <select value={s.mbps} onchange={(e) => saveSettings({ mbps: +e.currentTarget.value })}>
                {#each [6, 10, 15, 20, 30, 40, 60, 80] as m (m)}<option value={m}>{m} Mbps</option>{/each}
              </select>
            </label>
          <label class="group">
            <span class="field-label">Encoder</span>
            <select value={s.encoder} onchange={(e) => saveSettings({ encoder: e.currentTarget.value })}>
              <option value="auto">Automatic (GPU)</option>
              <option value="h264_amf">AMF (AMD GPU)</option>
              <option value="h264_nvenc">NVENC (NVIDIA GPU)</option>
            </select>
          </label>
          </div>
          <div class="note"><span>Each saved clip of this length{s.max_height ? `, at up to ${s.max_height}p` : `, at the game's own resolution`}</span><b>{clipMb} MB</b></div>
        </section>

        <section class="panel">
          <div>
            <h2>Audio</h2>
            <span class="hint">Track 1 mixes everything so any player hears it; each source also gets its own track.</span>
          </div>
          <div>
            {#each audioSources as a (a.on)}
              <div class="source">
                <div class="row">
                  <div class="what"><span>{a.label}</span><small>{a.hint}</small></div>
                  <button class="switch" role="switch" aria-label={a.label} aria-checked={s[a.on]} onclick={() => saveSettings({ [a.on]: !s[a.on] })}></button>
                </div>
                {#if s[a.on]}
                  <label class="volume">
                    <span class="field-label">Volume</span>
                    <input type="range" min="0" max="200" step="5" value={s[a.vol]} aria-label="{a.label} volume"
                      oninput={(e) => (settings.value[a.vol] = +e.currentTarget.value)}
                      onchange={(e) => saveSettings({ [a.vol]: +e.currentTarget.value })} />
                    <b>{s[a.vol]}%</b>
                  </label>
                {/if}
              </div>
            {/each}
            {#if status?.mic_muted && s.mic}<p class="field-label">Mic is muted by the hotkey.</p>{/if}
          </div>
        </section>
      </div>

      <div class="col">
        <Hotkeys {onchanged} />

        <section class="panel">
          <div>
            <h2>Desktop Clipping</h2>
            <span class="hint">Records a monitor when no game is running, so anything on screen can end up in a clip.</span>
          </div>
          <div class="row">
            <div class="what">
              <span>Clip the Desktop</span>
              {#if s.buffer_mode === 'disk'}<small>Writes about {Math.round((s.mbps * 3600) / 8 / 1000)} GB an hour in Disk mode</small>{/if}
            </div>
            <button class="switch" role="switch" aria-label="Clip the Desktop" aria-checked={s.desktop_clipping} onclick={() => saveSettings({ desktop_clipping: !s.desktop_clipping })}></button>
          </div>
          <label class="group">
            <span class="field-label">Monitor</span>
            <select value={s.desktop_monitor} onchange={(e) => saveSettings({ desktop_monitor: e.currentTarget.value })}>
              <option value="main">Main Monitor</option>
              <option value="mouse">Monitor Under the Mouse</option>
            </select>
          </label>
          <div class="group">
            <span class="field-label">Private Apps</span>
            <small class="hint">While one of these is in front, desktop clips record black (sound keeps going). Games are never affected.</small>
            <div class="apps">
              {#each s.privacy_apps ?? [] as app (app)}
                <button class="app-chip" onclick={() => saveSettings({ privacy_apps: s.privacy_apps.filter((a) => a !== app) })} title="Remove {app}" aria-label="Remove {app}">{app} ×</button>
              {/each}
              <form onsubmit={addPrivate}>
                <input class="app-input" bind:value={privateApp} placeholder="Add a program, e.g. Signal.exe" aria-label="Add a private program" />
              </form>
            </div>
          </div>
        </section>

        <section class="panel">
          <h2>Storage</h2>
          <div class="row">
            <div class="what"><span class="path" title={s.clips_dir}>{s.clips_dir}</span><small>One Folder Per Game</small></div>
            <button class="ghost" onclick={changeFolder}>Change</button>
          </div>
          <label class="row">
            <span class="what"><span>Size Limit</span><small>Warns when clips go over it. Nothing is deleted.</small></span>
            <select value={s.storage_cap_gb} onchange={(e) => saveSettings({ storage_cap_gb: +e.currentTarget.value })}>
              {#each [0, 50, 100, 250, 500, 1000, 2000] as gb (gb)}
                <option value={gb}>{gb === 0 ? 'No Limit' : gb < 1000 ? `${gb} GB` : `${gb / 1000} TB`}</option>
              {/each}
            </select>
          </label>
          {#if status?.storage_warning}<p class="warn" role="alert">{status.storage_warning}</p>{/if}
        </section>
      </div>
    </div>
  {/if}
</div>

<style>
  .cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
    gap: 20px;
    align-items: start;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pill {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
    font-size: 14px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-dim);
  }
  .dot.on {
    background: var(--peach);
  }
  .source + .source {
    border-top: 1px solid var(--line-soft);
  }
  .volume {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 0 12px;
  }
  .volume input {
    flex: 1;
    accent-color: var(--accent);
    padding: 0;
    border: 0;
    background: none;
  }
  .volume b {
    width: 44px;
    text-align: right;
    font-size: 13px;
    font-weight: 600;
  }
  .warn {
    margin: 0;
    font-size: 13px;
    color: var(--peach);
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .error {
    margin: 0;
    color: var(--accent);
  }
  .selects {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .apps {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .app-chip {
    background: var(--surface-2);
    color: var(--text-soft);
    font-weight: 500;
    font-size: 12px;
    padding: 4px 10px;
    border-radius: 7px;
  }
  .app-input {
    font-size: 12px;
    width: 210px;
  }
</style>

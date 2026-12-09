<script>
  // Settings (mockup: Settings.dc.html): how UniClip runs on this PC. Capture settings live on the
  // Capture & hotkeys page.
  import { invoke } from '@tauri-apps/api/core';
  import { settings, loadSettings, saveSettings } from './settings.svelte.js';

  let autostart = $state(false);

  $effect(() => {
    loadSettings();
    invoke('get_autostart').then((v) => (autostart = v));
  });

  let s = $derived(settings.value);
  // Preview colors from the Settings board: page, sidebar, a card and its line.
  const themes = [
    ['midnight', 'Midnight', 'Default', '#05070d', '#080b14', '#1a2032'],
    ['galaxy', 'Galaxy', 'Lighter Indigo', '#0b111c', '#0e1626', '#24304a'],
    ['light', 'Light', 'For Bright Rooms', '#f3f5f9', '#e7eaf2', '#d5dae6'],
  ];
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Settings</h1>
      <span class="sub">How UniClip runs on this PC.</span>
    </div>
  </div>
  {#if settings.error}<p class="error" role="alert">{settings.error}</p>{/if}

  {#if s}
    <div class="col">
      <section class="panel">
        <h2>Appearance</h2>
        <div class="themes" role="radiogroup" aria-label="Theme">
          {#each themes as [id, name, note, bg, side, card] (id)}
            <button class="theme" role="radio" aria-checked={s.theme === id} onclick={() => saveSettings({ theme: id })}>
              <span class="preview" style:background={bg}>
                <span class="side" style:background={side}></span>
                <span class="cards"><i style:background={card}></i><i style:background={card}></i><i style:background={card}></i></span>
              </span>
              <b>{name}</b><small>{note}</small>
            </button>
          {/each}
        </div>
        <div class="row">
          <div class="what"><span>Clip Carousel</span><small>Featured clips playing at the top of the Library</small></div>
          <button class="switch" role="switch" aria-label="Show Clip Carousel" aria-checked={s.carousel} onclick={() => saveSettings({ carousel: !s.carousel })}></button>
        </div>
      </section>
      <section class="panel">
        <h2>Orbit</h2>
        <div>
          <div class="row">
            <div class="what"><span>Animate Orbit</span><small>Slow drift and glow. Off keeps a still Orbit, for low-powered PCs.</small></div>
            <button class="switch" role="switch" aria-label="Animate Orbit" aria-checked={s.orbit_animate} onclick={() => saveSettings({ orbit_animate: !s.orbit_animate })}></button>
          </div>
          <div class="row">
            <div class="what"><span>Pause on Battery</span><small>Orbit always stops while a game or another app is in front</small></div>
            <button class="switch" role="switch" aria-label="Pause Orbit on battery" aria-checked={s.orbit_pause_battery} onclick={() => saveSettings({ orbit_pause_battery: !s.orbit_pause_battery })}></button>
          </div>
          <label class="row">
            <span class="what"><span>Open UniClip To</span><small>The first page you see when the window opens</small></span>
            <select value={s.start_page} onchange={(e) => saveSettings({ start_page: e.currentTarget.value })}>
              <option value="orbit">Orbit</option>
              <option value="library">Library</option>
            </select>
          </label>
        </div>
      </section>
      <section class="panel">
        <h2>App</h2>
        <div>
          <div class="row">
            <div class="what"><span>Start With Windows</span><small>Starts in the tray, with no window open</small></div>
            <button class="switch" role="switch" aria-label="Start with Windows" aria-checked={autostart} onclick={async () => (autostart = await invoke('set_autostart', { on: !autostart }))}></button>
          </div>
        </div>
      </section>

      <section class="panel">
        <h2>Notifications</h2>
        <div>
          <div class="row">
            <div class="what"><span>Sound When a Clip Is Saved</span><small>A short chime, also while you're in a game</small></div>
            <button class="switch" role="switch" aria-label="Sound when a clip is saved" aria-checked={s.save_sound} onclick={() => saveSettings({ save_sound: !s.save_sound })}></button>
          </div>
          <div class="row">
            <div class="what"><span>"Clipping Is On" When a Game Starts</span><small>A small card over the game for a few seconds. Exclusive fullscreen games get a notification instead.</small></div>
            <button class="switch" role="switch" aria-label="Show Clipping is on when a game starts" aria-checked={s.game_overlay} onclick={() => saveSettings({ game_overlay: !s.game_overlay })}></button>
          </div>
        </div>
      </section>
    </div>
  {/if}
</div>

<style>
  .col {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 1020px;
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 12px;
  }
  .theme {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 10px;
    text-align: left;
    color: var(--text);
    font-weight: 400;
    background: var(--surface);
    border: 1.5px solid var(--line);
    border-radius: 12px;
  }
  .theme[aria-checked='true'] {
    border-color: var(--accent);
  }
  .theme small {
    color: var(--text-dim);
  }
  .preview {
    display: flex;
    width: 100%;
    height: 84px;
    margin-bottom: 8px;
    border-radius: 8px;
    overflow: hidden;
    border: 1px solid var(--line);
  }
  .side {
    width: 22%;
  }
  .cards {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
    padding: 12px 10px;
  }
  .cards i {
    border-radius: 4px;
  }
  .error {
    margin: 0;
    color: var(--accent);
  }
</style>

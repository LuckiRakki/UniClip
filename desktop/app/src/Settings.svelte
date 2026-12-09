<script>
  // Settings (mockup: Settings.dc.html): how UniClip runs on this PC. Capture settings live on the
  // Capture & hotkeys page. Theme, Orbit and Library sections arrive with those features.
  import { invoke } from '@tauri-apps/api/core';
  import { settings, loadSettings, saveSettings } from './settings.svelte.js';

  let autostart = $state(false);

  $effect(() => {
    loadSettings();
    invoke('get_autostart').then((v) => (autostart = v));
  });

  let s = $derived(settings.value);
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
        <h2>App</h2>
        <div>
          <div class="row">
            <div class="what"><span>Start with Windows</span><small>Starts in the tray, with no window open</small></div>
            <button class="switch" role="switch" aria-label="Start with Windows" aria-checked={autostart} onclick={async () => (autostart = await invoke('set_autostart', { on: !autostart }))}></button>
          </div>
        </div>
      </section>

      <section class="panel">
        <h2>Notifications</h2>
        <div>
          <div class="row">
            <div class="what"><span>Sound when a clip is saved</span><small>A short chime, also while you're in a game</small></div>
            <button class="switch" role="switch" aria-label="Sound when a clip is saved" aria-checked={s.save_sound} onclick={() => saveSettings({ save_sound: !s.save_sound })}></button>
          </div>
          <div class="row">
            <div class="what"><span>"Clipping is on" when a game starts</span><small>A small card over the game for a few seconds. Exclusive fullscreen games get a notification instead.</small></div>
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
  .error {
    margin: 0;
    color: var(--accent);
  }
</style>

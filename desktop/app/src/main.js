import { mount } from 'svelte';
// Fonts ship inside the app (OFL), so nothing is fetched from the web.
import '@fontsource-variable/inter/wght.css';
import '@fontsource-variable/space-grotesk/wght.css';
import './theme.css';
import App from './App.svelte';
import { settings, loadSettings } from './settings.svelte.js';
import Overlay from './Overlay.svelte';
import ToastWindow from './ToastWindow.svelte';
import TrayMenu from './TrayMenu.svelte';

const routes = { '#overlay': Overlay, '#toast': ToastWindow, '#traymenu': TrayMenu };
const page = routes[location.hash.split('?')[0]] ?? App;
// The theme is set before the first paint in the main window and the toast; the game overlay stays dark.
(page === Overlay ? Promise.resolve() : loadSettings())
  .catch(() => {})
  .finally(() => {
    if (page !== Overlay) document.documentElement.dataset.theme = settings.value?.theme ?? 'midnight';
    mount(page, { target: document.getElementById('app') });
  });

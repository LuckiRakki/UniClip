import { mount } from 'svelte';
// Fonts ship inside the app (OFL), so nothing is fetched from the web.
import '@fontsource-variable/inter/wght.css';
import '@fontsource-variable/space-grotesk/wght.css';
import './theme.css';
import App from './App.svelte';
import Overlay from './Overlay.svelte';

const overlay = location.hash.startsWith('#overlay');
mount(overlay ? Overlay : App, { target: document.getElementById('app') });

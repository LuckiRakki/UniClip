import { mount } from 'svelte';
// Fonts ship inside the app (OFL), so nothing is fetched from the web.
import '@fontsource-variable/inter/wght.css';
import '@fontsource-variable/space-grotesk/wght.css';
import './theme.css';
import App from './App.svelte';
import Overlay from './Overlay.svelte';
import ToastWindow from './ToastWindow.svelte';

const page = location.hash.startsWith('#overlay') ? Overlay : location.hash.startsWith('#toast') ? ToastWindow : App;
mount(page, { target: document.getElementById('app') });

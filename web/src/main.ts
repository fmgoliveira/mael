import { mount } from 'svelte';
import './styles/tokens.css';
import './styles/base.css';
import App from './App.svelte';
import { theme } from './lib/theme.svelte';

theme.apply();

export default mount(App, { target: document.getElementById('app')! });

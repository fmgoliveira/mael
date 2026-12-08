import { mount } from 'svelte';
import './styles/tokens.css';
import './styles/base.css';
import App from './App.svelte';
import { desktop } from './lib/platform/desktop.svelte';
import { interceptLinks, isDesktop } from './lib/platform';
import { installScrollbars } from './lib/scrollbars';
import { shellMenu } from './lib/platform/shellmenu.svelte';
import { theme } from './lib/theme.svelte';

theme.apply();
if (isDesktop()) {
  document.documentElement.dataset.shell = 'desktop';
  document.addEventListener('click', interceptLinks);
  document.addEventListener('contextmenu', (e) => shellMenu.handle(e));
}
installScrollbars();
void desktop.init();

export default mount(App, { target: document.getElementById('app')! });

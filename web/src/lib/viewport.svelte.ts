export type Layout = 'wide' | 'medium' | 'narrow';

/** Breakpoints of docs/DESIGN_SYSTEM.md › Layout: ≥1100 three panes, 720–1099 rail, <720 one pane. */
class Viewport {
  layout = $state<Layout>('wide');

  constructor() {
    const wide = matchMedia('(min-width: 1100px)');
    const medium = matchMedia('(min-width: 720px)');
    const update = () => {
      this.layout = wide.matches ? 'wide' : medium.matches ? 'medium' : 'narrow';
    };
    update();
    wide.addEventListener('change', update);
    medium.addEventListener('change', update);
  }
}

export const viewport = new Viewport();

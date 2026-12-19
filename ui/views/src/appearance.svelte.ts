// Light or dark: what the user chose, or what the system says. One source
// for every page, also before a NAS is connected.

export type Theme = 'auto' | 'light' | 'dark';

const KEY = 'ncm-theme';
const QUERY = '(prefers-color-scheme: dark)';

function stored(): Theme {
  const v = localStorage.getItem(KEY);
  return v === 'light' || v === 'dark' ? v : 'auto';
}

/** The desktop app asks the system itself where the web view does not. */
function told(): boolean | undefined {
  const v = (window as { __NCM_DARK__?: unknown }).__NCM_DARK__;
  return typeof v === 'boolean' ? v : undefined;
}

class Appearance {
  choice = $state<Theme>(stored());
  #system = $state(told() ?? window.matchMedia?.(QUERY).matches ?? false);

  constructor() {
    // A change while the page is open; the app sends its own.
    window.matchMedia?.(QUERY).addEventListener?.('change', (e) => {
      if (told() === undefined) this.#system = e.matches;
    });
  }

  get dark(): boolean {
    return this.choice === 'auto' ? this.#system : this.choice === 'dark';
  }

  /** The value of `data-theme`. */
  get theme(): 'light' | 'dark' {
    return this.dark ? 'dark' : 'light';
  }

  choose(theme: Theme) {
    this.choice = theme;
    localStorage.setItem(KEY, theme);
  }

  /** The system changed (told by the desktop app). */
  systemIs(dark: boolean) {
    (window as { __NCM_DARK__?: unknown }).__NCM_DARK__ = dark;
    this.#system = dark;
  }
}

export const appearance = new Appearance();

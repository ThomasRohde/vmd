export interface ManualChapter {
  slug: string;
  href: string;
  title: string;
  navLabel: string;
  summary: string;
}

export const SITE_BASE = '/vmd';
export const RELEASE_VERSION = '1.11.1';
export const RELEASE_URL = 'https://github.com/ThomasRohde/vmd/releases/latest';
export const INSTALLER_URL =
  'https://github.com/ThomasRohde/vmd/releases/download/v1.11.1/VMD-Setup-1.11.1-x64.exe';
export const REPO_URL = 'https://github.com/ThomasRohde/vmd';

export const MANUAL_CHAPTERS: ManualChapter[] = [
  {
    slug: 'getting-started',
    href: `${SITE_BASE}/getting-started/`,
    title: 'Getting Started',
    navLabel: 'Getting Started',
    summary:
      'Install on Windows 11 with the native Explorer menu, launch in under a second, and keep VMD updated automatically.',
  },
  {
    slug: 'editor-and-pkm',
    href: `${SITE_BASE}/editor-and-pkm/`,
    title: 'Reading, Editing, and Vault PKM',
    navLabel: 'Editor & PKM',
    summary:
      'Work across View, Split, Edit, Dual-Pane Comparison, Zen, Slide Deck, and Rich Git Diff modes with Follow Agent per-block Accept/Revert, offline spell/grammar checks, HTML/PDF export, link-safe refactoring, and Backlinks.',
  },
  {
    slug: 'dialects',
    href: `${SITE_BASE}/dialects/`,
    title: 'Pure-Rust Multi-Dialect Engine',
    navLabel: 'Dialects',
    summary:
      'Render Mermaid diagrams, STIX Two LaTeX math, Graphviz DOT across eight engines, Obsidian wikilinks and callouts, plus external CLI plugins.',
  },
  {
    slug: 'okf',
    href: `${SITE_BASE}/okf/`,
    title: 'Open Knowledge Format (OKF)',
    navLabel: 'OKF',
    summary:
      'Auto-detect OKF v0.1 and v0.2 bundles, navigate root-relative links, embed live vmd-query / okf-query tables, repair issues in the Health Dashboard, and explore the typed GPU vault graph.',
  },
  {
    slug: 'cli-and-mcp',
    href: `${SITE_BASE}/cli-and-mcp/`,
    title: 'CLI, Sidecar IPC, and MCP Server',
    navLabel: 'CLI & MCP',
    summary:
      'Drive VMD from terminals and AI coding agents using headless JSON subcommands, standalone HTML/PDF export, localhost IPC presentation, and 17 built-in MCP tools.',
  },
  {
    slug: 'shortcuts-and-settings',
    href: `${SITE_BASE}/shortcuts-and-settings/`,
    title: 'Shortcuts and Settings',
    navLabel: 'Shortcuts',
    summary:
      'Search every keyboard shortcut, open the built-in shortcuts help modal, pick from 11 app themes, and browse every live setting category.',
  },
];

export interface ShowcaseSlide {
  id: string;
  label: string;
  title: string;
  caption: string;
  src: string;
  alt: string;
}

export const SHOWCASE_SLIDES: ShowcaseSlide[] = [
  {
    id: 'okf-graph',
    label: 'GPU Vault Graph',
    title: 'Typed GPU Vault Graph View',
    caption:
      'Deterministic Fruchterman-Reingold force layout rendered on GPU with OKF concept type colors, live filtering, local 1-hop and 2-hop scopes, and an index hub toggle.',
    src: `${SITE_BASE}/screenshots/okf-graph-dark.png`,
    alt: 'VMD interactive GPU Vault Graph View displaying color-coded OKF concept nodes connected by crisp edges',
  },
  {
    id: 'okf-concept',
    label: 'OKF Concept Card',
    title: 'Native OKF v0.1 and v0.2 Reading View',
    caption:
      'Automatic bundle detection surfaces the Explorer quick-jump bar and renders concept type, ID, human verification tier, tags, resource link, and provenance sources.',
    src: `${SITE_BASE}/screenshots/okf-concept-dark.png`,
    alt: 'VMD rendering an OKF v0.2 concept document with concept header card, human-reviewed badge, sources, and OKF Explorer sidebar',
  },
  {
    id: 'dialects',
    label: 'Math & Graphviz',
    title: 'Pure-Rust LaTeX Math, Graphviz DOT, and Obsidian',
    caption:
      'STIX Two Math typography, eight Graphviz layout engines, clickable wikilinks, tags, and foldable callouts compile natively with zero external runtimes.',
    src: `${SITE_BASE}/screenshots/dialects-dark.png`,
    alt: 'VMD rendering inline and display LaTeX math, a Graphviz DOT diagram, Obsidian wikilinks, tags, and foldable callouts',
  },
  {
    id: 'mermaid',
    label: 'Mermaid HiDPI',
    title: 'Native Mermaid Diagrams with Lightbox and Export',
    caption:
      'Six Dark+ and Light+ Mermaid presets render asynchronously at 2x or 3x HiDPI with zoom lightbox, SVG copy, PNG export, and inline review anchoring.',
    src: `${SITE_BASE}/screenshots/mermaid-diagrams.png`,
    alt: 'VMD displaying crisp HiDPI Mermaid flowcharts and sequence diagrams in Dark+ mode',
  },
  {
    id: 'split',
    label: 'Split Editor',
    title: 'Synchronized Split Editing and Vault Explorer',
    caption:
      'Tree-sitter Markdown editing with native wikilink, OKF path, and tag autocomplete paired with scroll-locked preview and instant file management.',
    src: `${SITE_BASE}/screenshots/split-explorer.png`,
    alt: 'VMD Split mode showing Explorer sidebar, Tree-sitter Markdown editor, and synchronized rendered preview',
  },
  {
    id: 'theme-picker',
    label: 'Theme Picker',
    title: 'Status Bar App Theme & Color Picker (11 Themes)',
    caption:
      'Switch live across 7 Dark and 4 Light built-in themes (Dark+, Tokyo Night, Catppuccin Mocha/Latte, Nord, One Dark Pro, Gruvbox Dark, Dracula, Light+, GitHub Light, Solarized Light) directly from the bottom status bar or Ctrl+Alt+T.',
    src: `${SITE_BASE}/screenshots/theme-picker-dark.png`,
    alt: 'VMD floating bottom-right App Theme and Colors popover showing Dark and Light color swatches over an OKF concept card',
  },
  {
    id: 'shortcuts-help',
    label: 'Shortcuts Help',
    title: 'Pop-Up Keyboard Shortcuts Help Modal',
    caption:
      'Press Ctrl+/ or ? in View mode (or click ? Keys on the status bar) for an instant categorized cheat sheet covering Back/Forward arrow keys, reader zoom, OKF, Vault PKM, and your active Global Open hotkey.',
    src: `${SITE_BASE}/screenshots/shortcuts-help-dark.png`,
    alt: 'VMD centered Keyboard Shortcuts help modal listing categorized navigation, reading, vault, editing, and sidecar hotkeys',
  },
  {
    id: 'light',
    label: 'Light+ Theme',
    title: 'High-Contrast Light+ Reading Surface',
    caption:
      'Switch cleanly between Dark and Light themes with automatic diagram re-theming for Mermaid, Graphviz DOT, and LaTeX equations.',
    src: `${SITE_BASE}/screenshots/view-light.png`,
    alt: 'VMD rendering a Markdown document in Light+ theme with crisp typography and callouts',
  },
  {
    id: 'settings',
    label: 'Live Settings',
    title: 'VS Code-Style Settings, Global Hotkey, Auto-Updater, and MCP Config',
    caption:
      'Search live settings including 11 app themes, Zen Mode, Floating TOC, offline Harper/LanguageTool spell & grammar checks, a configurable Windows Global Shortcut, one-click MCP configs, and SHA-256 verified updates.',
    src: `${SITE_BASE}/screenshots/settings-dark.png`,
    alt: 'VMD Settings overlay showing searchable live preferences, dialects, auto-updater, and MCP configuration',
  },
];

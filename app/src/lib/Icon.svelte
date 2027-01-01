<script>
  // One stroke icon set (Lucide-style geometry, 24-unit grid) so every toolbar glyph has the same
  // size and weight regardless of the UI font.
  const PATHS = {
    winMinimize: "M6 12h12",
    winMaximize: "M6 6h12v12H6z",
    winRestore: "M8 9h10v10H8zM6 15V6h9",
    command: "M9 6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3z",
    monitor: "M3 4h18v12H3zM8 21h8M12 16v5",
    files: "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7zM14 2v5h6",
    search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM21 21l-4.35-4.35",
    agents: "M12 8V4H8M4 12a4 4 0 0 1 4-4h8a4 4 0 0 1 4 4v4a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4zM9 13v2M15 13v2",
    plus: "M12 5v14M5 12h14",
    collapse: "M5 9h14M5 15h14M9 4l3 3 3-3M9 20l3-3 3 3",
    eye: "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    eyeOff: "M3 3l18 18M10.6 5.1A10.4 10.4 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-2.6 3.4M6.6 6.6C3.9 8.4 2 12 2 12s3.5 7 10 7a9.7 9.7 0 0 0 5.4-1.6M9.9 9.9a3 3 0 0 0 4.2 4.2",
    branch: "M6 3v12M18 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM18 9a9 9 0 0 1-9 9",
    pull: "M12 4v12M6 11l6 6 6-6M5 21h14",
    push: "M12 20V8M6 13l6-6 6 6M5 3h14",
    refresh: "M21 12a9 9 0 1 1-2.6-6.4M21 4v5h-5",
    external: "M15 3h6v6M10 14 21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
    close: "M6 6l12 12M18 6 6 18",
    qr: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM6 6h1v1H6zM17 6h1v1h-1zM6 17h1v1H6zM14 14h3v3h-3zM20 14v.01M14 20v.01M17 20h4v-3M20 17v.01",
    pencil: "M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z",
    eraser: "M20 20H8l-4.6-4.6a2 2 0 0 1 0-2.8L13.2 2.8a2 2 0 0 1 2.8 0l5.2 5.2a2 2 0 0 1 0 2.8L11 20M6 10.6l7.4 7.4",
    trash: "M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14M10 11v6M14 11v6",
    undo: "M9 14 4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3",
    redo: "M15 14l5-5-5-5M20 9H9a5 5 0 0 0 0 10h3",
    blocks: "M3 13h8v8H3zM13 13h8v8h-8zM8 3h8v8H8z",
    select: "M4 8V4h4M12 4h0M16 4h4v4M20 12v0M20 16v4h-4M12 20h0M8 20H4v-4M4 12v0",
    float: "M3 5h18v14H3zM12 12h7v5h-7z",
    dock: "M3 5h18v14H3zM3 12h18",
    more: "M5 12h.01M12 12h.01M19 12h.01",
    chat: "M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z",
    paperclip: "M21 11l-8.5 8.5a5 5 0 0 1-7-7L14 4a3.5 3.5 0 0 1 5 5l-8.5 8.5a2 2 0 0 1-3-3L15 7",
    history: "M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2",
    share: "M12 3v12M7 8l5-5 5 5M5 14v5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-5",
    save: "M5 3h11l5 5v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM7 3v5h8M7 21v-7h10v7",
    stage: "M12 5v14M5 12h14",
    unstage: "M5 12h14",
    discard: "M3 7v6h6M3 13a9 9 0 1 0 3-7.7L3 7",
    chevronDown: "M6 9l6 6 6-6",
    panel: "M3 4h18v16H3zM9 4v16",
    settings: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z",
    editor: "M4 4h16v16H4zM9 4v16M12 9h5M12 13h5",
    splitDown: "M3 4h18v16H3zM3 12h18",
    maximize: "M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7",
    minimize: "M4 14h6v6M20 10h-6V4M14 10l7-7M3 21l7-7",
    wrap: "M3 6h18M3 12h15a3 3 0 0 1 0 6h-4M16 16l-2 2 2 2M3 18h7",
    terminal: "M4 17l6-5-6-5M12 19h8",
    server: "M4 4h16v6H4zM4 14h16v6H4zM8 7h.01M8 17h.01",
    user: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0",
    home: "M3 11l9-8 9 8M5 10v10h14V10M10 20v-6h4v6",
    chevronLeft: "M15 6l-6 6 6 6",
    chevronRight: "M9 6l6 6-6 6",
    up: "M6 15l6-6 6 6",
    down: "M6 9l6 6 6-6",
    split: "M3 4h18v16H3zM12 4v16",
    lines: "M4 6h16M4 12h16M4 18h16",
    code: "M8 7l-5 5 5 5M16 7l5 5-5 5",
    globe: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c2.5 2.7 3.8 5.7 3.8 9s-1.3 6.3-3.8 9c-2.5-2.7-3.8-5.7-3.8-9S9.5 5.7 12 3z",
    folder: "M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2z",
    sparkles: "M12 3l1.9 5.8L20 11l-6.1 2.2L12 19l-1.9-5.8L4 11l6.1-2.2zM5 3v4M3 5h4M19 17v4M17 19h4",
    archive: "M2 4h20v5H2zM4 9v10a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9M10 13h4",
    archiveRestore: "M2 4h20v5H2zM4 9v10a2 2 0 0 0 2 2h2M20 9v10a2 2 0 0 1-2 2h-2M12 13v8M9 16l3-3 3 3",
    swap: "M7 16V4m0 0L3 8m4-4l4 4M17 8v12m0 0l4-4m-4 4l-4-4",
    compare: "M18 18a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 6a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM13 6h3a2 2 0 0 1 2 2v4M11 18H8a2 2 0 0 1-2-2v-4",
  };

  let { name, size = 16, title = undefined } = $props();
</script>

<svg class="icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden={title ? undefined : "true"} role={title ? "img" : undefined}>
  {#if title}<title>{title}</title>{/if}
  <path d={PATHS[name] ?? ""} />
</svg>

<style>
  .icon { display: block; flex-shrink: 0; }
</style>

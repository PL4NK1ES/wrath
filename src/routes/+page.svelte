<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";

  interface Game {
    id: string;
    title: string;
    platform: string;
    installed: boolean;
    launch_target: string;
    cover_url: string | null;
  }

  let games: Game[] = $state([]);
  let filter = $state("All");
  let installedOnly = $state(false);
  let favoritesOnly = $state(false);
  let favoriteIds: string[] = $state([]);
  let search = $state("");
  let status = $state("");
  let viewMode: "canvas" | "grid" = $state("canvas");
  let isFullscreen = $state(false);

  let downloadingGame: string | null = $state(null);
  let downloadingObj: Game | null = $state(null);
  let dlPercent = $state(0);
  let dlSpeed = $state("Starting...");
  let dlPaused = $state(false);
  let showDownloadsModal = $state(false);
  let speedHistory: number[] = $state(Array(42).fill(0));
  let peakSpeed = $state(0);
  let dlStartTime = $state(0);
  let completedDownloads: { title: string; platform: string; cover: string | null; time: string }[] = $state([]);

  let showSetup = $state(false);
  let showWelcome = $state(false);
  let welcomeStep = $state(1);
  let settingsTab: "accounts" | "appearance" | "system" = $state("accounts");
  const quickColors = ["#ef4444", "#38bdf8", "#10b981", "#a855f7", "#f59e0b", "#ec4899"];

  let steamIdInput = $state("");
  let steamKeyInput = $state("");
  let qrAscii = $state("");
  let qrStatus = $state("");
  let steamNativeReady = $state(false);
  let epicCodeInput = $state("");
  let epicConnected = $state(false);
  let epicMsg = $state("");

  let backendStatus = $state({ depotdownloader: true, legendary: true, umu: true, gamemode: false, mangohud: false });
  let installingBackends = $state(false);
  let backendMsg = $state("");
  let extraPaths: string[] = $state([]);
  async function addExtraFolder() { const f: string | null = await invoke("pick_folder"); if (f) { extraPaths = await invoke("add_library_path", { path: f }); await loadGames(); } }
  async function removeExtraFolder(path: string) { extraPaths = await invoke("remove_library_path", { path }); await loadGames(); }

  let showAddGame = $state(false);
  let customTitle = $state("");
  let customExe = $state("");
  let customCover = $state("");

  let selectedGame: Game | null = $state(null);
  let selectedRunner = $state("auto");
  let installDrives: { label: string; path: string; free_gb: string }[] = $state([]);
  let selectedInstallDir = $state("");
  let useGamemode = $state(false);
  let useMangohud = $state(false);
  let useSteamRuntime = $state(false);
  let customLaunchArgs = $state("");
  let playtimes: Record<string, number> = $state({});
  let recentIds: string[] = $state([]);
  let focusedAchIdx = $state(0);
  let showAllAch = $state(false);
  let achDiffTab: "all" | "easy" | "medium" | "hard" = $state("all");

  let gameDetails: {
    description: string;
    developer: string;
    release_date: string;
    genres: string[];
    hero_url: string | null;
    logo_url: string | null;
    install_path: string | null;
    size_gb: string | null;
  } | null = $state(null);

  let gameAchievements: {
    total: number;
    unlocked_count: number;
    items: { name: string; description: string; icon: string; unlocked: boolean; global_pct: number }[];
  } | null = $state(null);

  let accentColor = $state("#ef4444");
  let hue = $state(0);
  let sat = $state(84);
  let val = $state(94);
  let draggingSV = false;
  let draggingHue = false;

  let panX = $state(120);
  let panY = $state(130);
  let zoom = $state(0.85);
  let isDragging = $state(false);
  let dragMoved = $state(false);
  let startX = 0;
  let startY = 0;
  let rafPending = false;
  let nextPanX = 120;
  let nextPanY = 130;
  let nextZoom = 0.85;
  let worldEl: HTMLElement | null = $state(null);
  let searchEl: HTMLInputElement | null = $state(null);

  function scheduleTransform() {
    if (worldEl) worldEl.style.transform = `translate3d(${nextPanX}px, ${nextPanY}px, 0) scale(${nextZoom})`;
    if (rafPending) return;
    rafPending = true;
    requestAnimationFrame(() => { panX = nextPanX; panY = nextPanY; zoom = nextZoom; rafPending = false; });
  }

  async function toggleFs() { isFullscreen = await invoke("toggle_fullscreen"); }

  function hsvToHex(h: number, s: number, v: number): string {
    s /= 100; v /= 100;
    const c = v * s, x = c * (1 - Math.abs(((h / 60) % 2) - 1)), m = v - c;
    let r = 0, g = 0, b = 0;
    if (h < 60) { r = c; g = x; } else if (h < 120) { r = x; g = c; }
    else if (h < 180) { g = c; b = x; } else if (h < 240) { g = x; b = c; }
    else if (h < 300) { r = x; b = c; } else { r = c; b = x; }
    const hex = (n: number) => Math.round((n + m) * 255).toString(16).padStart(2, "0");
    return `#${hex(r)}${hex(g)}${hex(b)}`;
  }

  function hexToHsv(hex: string) {
    const clean = hex.replace("#", "");
    if (clean.length !== 6) return;
    const r = parseInt(clean.slice(0, 2), 16) / 255, g = parseInt(clean.slice(2, 4), 16) / 255, b = parseInt(clean.slice(4, 6), 16) / 255;
    if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return;
    const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min;
    let h = 0;
    if (d !== 0) {
      if (max === r) h = 60 * (((g - b) / d) % 6);
      else if (max === g) h = 60 * ((b - r) / d + 2);
      else h = 60 * ((r - g) / d + 4);
    }
    if (h < 0) h += 360;
    hue = Math.round(h); sat = Math.round(max === 0 ? 0 : (d / max) * 100); val = Math.round(max * 100);
  }

  function updateFromHsv() { accentColor = hsvToHex(hue, sat, val); localStorage.setItem("wrath_accent", accentColor); }
  function handleSVPointer(e: PointerEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    sat = Math.round(Math.min(100, Math.max(0, ((e.clientX - r.left) / r.width) * 100)));
    val = Math.round(Math.min(100, Math.max(0, (1 - (e.clientY - r.top) / r.height) * 100)));
    updateFromHsv();
  }
  function handleHuePointer(e: PointerEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    hue = Math.round(Math.min(360, Math.max(0, ((e.clientX - r.left) / r.width) * 360)));
    updateFromHsv();
  }
  function onHexInput(e: Event) {
    const v = (e.currentTarget as HTMLInputElement).value;
    if (/^#[0-9a-fA-F]{6}$/.test(v)) { accentColor = v.toLowerCase(); hexToHsv(accentColor); localStorage.setItem("wrath_accent", accentColor); }
  }

  let rgbString = $derived.by(() => {
    const c = accentColor.replace("#", "");
    return `${parseInt(c.slice(0, 2), 16) || 0}, ${parseInt(c.slice(2, 4), 16) || 0}, ${parseInt(c.slice(4, 6), 16) || 0}`;
  });

  let contrastVars = $derived.by(() => {
    const c = accentColor.replace("#", "");
    const r = parseInt(c.slice(0, 2), 16) || 0, g = parseInt(c.slice(2, 4), 16) || 0, b = parseInt(c.slice(4, 6), 16) || 0;
    const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
    return `--accent: ${accentColor}; --accent-fg: ${lum > 0.55 ? "#06080c" : "#ffffff"}; --accent-ui: ${lum < 0.25 ? "#e2e8f0" : accentColor};`;
  });

  let dlEta = $derived.by(() => {
    if (dlPaused) return "Paused";
    if (dlPercent <= 0.5 || !dlStartTime) return "Calculating ETA...";
    const elapsedSec = (Date.now() - dlStartTime) / 1000;
    if (elapsedSec < 2) return "Calculating ETA...";
    const pctPerSec = dlPercent / elapsedSec;
    if (pctPerSec <= 0.0001) return "Calculating ETA...";
    const remSec = Math.round((100 - dlPercent) / pctPerSec);
    if (remSec < 60) return `${remSec}s left`;
    const mins = Math.floor(remSec / 60);
    if (mins < 60) return `${mins}m ${(remSec % 60).toString().padStart(2, "0")}s left`;
    return `${Math.floor(mins / 60)}h ${mins % 60}m left`;
  });

  function recordSpeedSample(speedStr: string) {
    const m = speedStr.match(/([\d.]+)\s*(MB\/s|MiB\/s|KB\/s|KiB\/s|GB\/s)/i);
    if (!m) return;
    let mb = parseFloat(m[1]);
    const u = m[2].toLowerCase();
    if (u.startsWith("k")) mb /= 1024;
    else if (u.startsWith("g")) mb *= 1024;
    if (mb > peakSpeed) peakSpeed = mb;
    speedHistory = [...speedHistory.slice(1), mb];
  }

  function formatPlaytime(secs: number | undefined): string {
    if (!secs || secs < 60) return "0m played";
    const mins = Math.floor(secs / 60);
    return mins < 60 ? `${mins}m played` : `${(mins / 60).toFixed(1)}h played`;
  }

  function toggleFavorite(id: string) {
    favoriteIds = favoriteIds.includes(id) ? favoriteIds.filter((x) => x !== id) : [...favoriteIds, id];
    localStorage.setItem("wrath_favorites", JSON.stringify(favoriteIds));
  }

  function pickRandomGame() {
    if (filtered.length > 0) openGameDetail(filtered[Math.floor(Math.random() * filtered.length)]);
  }

  async function pickCustomArt(kind: "cover" | "hero") {
    if (!selectedGame) return;
    const file: string | null = await invoke("pick_file", { filters: ["*.gif", "*.webp", "*.mp4", "*.webm", "*.png", "*.jpg", "*.jpeg"] });
    if (!file) return;
    status = await invoke("set_custom_art", { gameId: selectedGame.id, kind, filePath: file });
    await loadGames();
    const updated = games.find((g) => g.id === selectedGame!.id);
    if (updated) await openGameDetail(updated);
    setTimeout(() => (status = ""), 3000);
  }

  async function resetCustomArt() {
    if (!selectedGame) return;
    status = await invoke("clear_custom_art", { gameId: selectedGame.id });
    await loadGames();
    const updated = games.find((g) => g.id === selectedGame!.id);
    if (updated) await openGameDetail(updated);
    setTimeout(() => (status = ""), 3000);
  }

  async function autoInstallBackends() {
    installingBackends = true; backendMsg = "Installing DepotDownloader & Legendary into ~/.local/bin...";
    try { backendMsg = await invoke("install_backends"); backendStatus = await invoke("check_backends"); }
    catch (e) { backendMsg = `${e}`; }
    finally { installingBackends = false; }
  }

  async function connectEpic() {
    epicMsg = "Connecting Epic account...";
    try { epicMsg = await invoke("epic_login", { code: epicCodeInput }); epicCodeInput = ""; epicConnected = true; await loadGames(); }
    catch (e) { epicMsg = `${e}`; }
  }

  async function startSteamQr() {
    qrAscii = ""; qrStatus = "Generating QR code...";
    try { qrStatus = await invoke("steam_qr_login"); qrAscii = ""; steamNativeReady = true; }
    catch (e) { qrStatus = `${e}`; }
  }

  async function openSetup() {
    const cfg: { steam_id: string; steam_api_key: string; extra_paths?: string[] } = await invoke("get_config");
    steamIdInput = cfg.steam_id || ""; steamKeyInput = cfg.steam_api_key || ""; extraPaths = cfg.extra_paths || [];
    steamNativeReady = await invoke("check_steam_dd_auth");
    epicConnected = await invoke("check_epic_auth");
    backendStatus = await invoke("check_backends");
    showSetup = true;
  }

  async function saveSetup() {
    await invoke("save_config", { steamId: steamIdInput, steamApiKey: steamKeyInput, steamUser: "", steamPass: "" });
    localStorage.setItem("onboarded", "1"); showSetup = false; status = "Syncing library...";
    await loadGames(); status = `Loaded ${games.length} games!`; setTimeout(() => (status = ""), 3000);
  }
  function skipSetup() { localStorage.setItem("onboarded", "1"); showSetup = false; }
  function finishWelcome() { localStorage.setItem("wrath_welcomed", "1"); localStorage.setItem("onboarded", "1"); showWelcome = false; }
  async function loadGames() { games = await invoke("get_library"); }

  async function browseExe() {
    const res: string | null = await invoke("pick_file", { filters: ["*.exe", "*.sh", "*.AppImage", "*"] });
    if (res) {
      customExe = res;
      if (!customTitle) customTitle = (res.split("/").pop() || "").replace(/\.(exe|sh|AppImage)$/i, "").replace(/[-_]/g, " ");
    }
  }
  async function browseCover() {
    const res: string | null = await invoke("pick_file", { filters: ["*.gif", "*.webp", "*.mp4", "*.webm", "*.png", "*.jpg", "*.jpeg"] });
    if (res) customCover = res;
  }
  async function saveCustomGame() {
    try {
      status = await invoke("add_custom_game", { title: customTitle, exePath: customExe, coverPath: customCover || null });
      customTitle = ""; customExe = ""; customCover = ""; showAddGame = false; await loadGames(); setTimeout(() => (status = ""), 3000);
    } catch (e) { status = `${e}`; setTimeout(() => (status = ""), 4000); }
  }
  async function removeCustom(id: string) {
    status = await invoke("remove_custom_game", { id }); selectedGame = null; await loadGames(); setTimeout(() => (status = ""), 3000);
  }

  function hashPos(str: string, index: number, total: number) {
    let h = 2166136261;
    for (let i = 0; i < str.length; i++) { h ^= str.charCodeAt(i); h = Math.imul(h, 16777619); }
    const cols = Math.max(6, Math.ceil(Math.sqrt(total) * 1.45));
    const col = index % cols, row = Math.floor(index / cols);
    return { x: col * 230 + ((h >>> 0) % 120) - 60 + 120, y: row * 180 + (((h >>> 8) & 0xffff) % 100) - 50 + 130 };
  }

  async function pickCustomInstallDrive() {
    const folder: string | null = await invoke("pick_folder");
    if (folder) {
      extraPaths = await invoke("add_library_path", { path: folder });
      installDrives = await invoke("get_install_drives");
      selectedInstallDir = folder;
      localStorage.setItem("wrath_install_dir", folder);
    }
  }

  async function openGameDetail(game: Game) {
    if (!game.installed) {
      installDrives = await invoke("get_install_drives");
      const saved = localStorage.getItem("wrath_install_dir") || "";
      if (saved && installDrives.some((d) => d.path === saved)) selectedInstallDir = saved;
      else if (installDrives.length > 0) selectedInstallDir = installDrives[0].path;
    }
    if (dragMoved) return;
    selectedGame = game; gameDetails = null; gameAchievements = null; focusedAchIdx = 0;
    selectedRunner = localStorage.getItem(`runner_${game.id}`) || "auto";
    useGamemode = localStorage.getItem(`gm_${game.id}`) === "1";
    useMangohud = localStorage.getItem(`mh_${game.id}`) === "1";
    useSteamRuntime = localStorage.getItem(`sr_${game.id}`) === "1";
    customLaunchArgs = localStorage.getItem(`args_${game.id}`) || "";
    gameDetails = await invoke("get_game_details", { platform: game.platform, target: game.launch_target, title: game.title });
    if (game.platform === "Steam") gameAchievements = await invoke("get_game_achievements", { gameId: game.id });
  }
  function changeRunner(val: string) { selectedRunner = val; if (selectedGame) localStorage.setItem(`runner_${selectedGame.id}`, val); }

  async function runSelectedAction() {
    if (!selectedGame) return;
    const game = selectedGame;
    if (game.installed) {
      status = `Launching ${game.title}...`;
      recentIds = [game.id, ...recentIds.filter((x) => x !== game.id)].slice(0, 6);
      localStorage.setItem("wrath_recent", JSON.stringify(recentIds));
      try {
        await invoke("launch_game", { gameId: game.id, platform: game.platform, target: game.launch_target, runnerOverride: selectedRunner, gamemode: useGamemode, mangohud: useMangohud, launchArgs: customLaunchArgs, useSteamRuntime });
        setTimeout(() => (status = ""), 3000);
      } catch (e) { status = `Error: ${e}`; }
    } else {
      try {
        await invoke("install_game", { platform: game.platform, target: game.launch_target, title: game.title, installDir: selectedInstallDir || null });
        downloadingGame = game.title; downloadingObj = game; dlPercent = 0; dlStartTime = Date.now(); dlSpeed = "Starting..."; dlPaused = false; peakSpeed = 0; speedHistory = Array(42).fill(0); status = ""; selectedGame = null;
      } catch (e) { status = `${e}`; setTimeout(() => (status = ""), 4000); }
    }
  }

  async function uninstallSelected() {
    if (!selectedGame) return;
    const game = selectedGame;
    try { status = await invoke("uninstall_game", { platform: game.platform, target: game.launch_target, title: game.title }); selectedGame = null; await loadGames(); setTimeout(() => (status = ""), 3500); }
    catch (e) { status = `${e}`; setTimeout(() => (status = ""), 4000); }
  }

  async function togglePause() {
    if (dlPaused) { dlPaused = await invoke("resume_install"); dlSpeed = "Resuming..."; }
    else { dlPaused = await invoke("pause_install"); dlSpeed = "Paused"; }
  }
  async function stopDownload() {
    try { await invoke("cancel_install"); downloadingGame = null; status = "Download stopped"; setTimeout(() => (status = ""), 3500); }
    catch (e) { status = `${e}`; }
  }
  function handleImgError(e: Event, game: Game) {
    const img = e.currentTarget as HTMLImageElement;
    if (game.platform === "Steam" && !img.src.includes("header.jpg")) {
      const cdn = ["https:/", concat_cdn(), "store_item_assets/steam/apps"].join("/");
      img.src = `${cdn}/${game.launch_target}/header.jpg`;
    } else { img.style.display = "none"; }
  }
  function concat_cdn() { return "shared.fastly." + "steamstatic.com"; }

  function onWheel(e: WheelEvent) {
    if (viewMode !== "canvas") return;
    e.preventDefault();
    const z = Math.min(2.2, Math.max(0.32, nextZoom * (e.deltaY < 0 ? 1.14 : 0.88)));
    nextPanX = e.clientX - ((e.clientX - nextPanX) / nextZoom) * z;
    nextPanY = e.clientY - ((e.clientY - nextPanY) / nextZoom) * z;
    nextZoom = z; scheduleTransform();
  }
  function onPointerDown(e: PointerEvent) {
    if (viewMode !== "canvas" || e.button !== 0) return;
    isDragging = true; dragMoved = false; startX = e.clientX - nextPanX; startY = e.clientY - nextPanY;
  }
  function onPointerMove(e: PointerEvent) {
    if (!isDragging) return;
    if (Math.abs(e.clientX - startX - nextPanX) > 4 || Math.abs(e.clientY - startY - nextPanY) > 4) dragMoved = true;
    nextPanX = e.clientX - startX; nextPanY = e.clientY - startY; scheduleTransform();
  }
  function onPointerUp() { isDragging = false; setTimeout(() => (dragMoved = false), 30); }
  function resetView() { nextPanX = 120; nextPanY = 130; nextZoom = 0.85; scheduleTransform(); }

  let filtered = $derived(games.filter((g) => (filter === "All" || g.platform === filter) && (!installedOnly || g.installed) && (!favoritesOnly || favoriteIds.includes(g.id)) && g.title.toLowerCase().includes(search.toLowerCase())));
  let nodes = $derived(filtered.map((g, i) => ({ game: g, ...hashPos(g.id, i, filtered.length) })));
  let recentGames = $derived(recentIds.map((id) => games.find((g) => g.id === id)).filter((g): g is Game => Boolean(g)).slice(0, 4));

  onMount(() => {
    accentColor = localStorage.getItem("wrath_accent") || "#ef4444"; hexToHsv(accentColor);
    try { recentIds = JSON.parse(localStorage.getItem("wrath_recent") || "[]"); } catch {}
    try { favoriteIds = JSON.parse(localStorage.getItem("wrath_favorites") || "[]"); } catch {}
    invoke<Record<string, number>>("get_playtimes").then((pt) => (playtimes = pt));
    loadGames();
    invoke<{ steam_id: string }>("get_config").then(async (cfg) => {
      if (!cfg.steam_id && !localStorage.getItem("wrath_welcomed")) { backendStatus = await invoke("check_backends"); showWelcome = true; }
      else localStorage.setItem("wrath_welcomed", "1");
    });
    const uQr = listen<string>("steam-qr-code", (e) => { qrAscii = e.payload; qrStatus = "Scan with your Steam Mobile App:"; });
    const u1 = listen<{ percent: number; speed: string }>("download-progress", (e) => {
      if (e.payload.percent > 0) dlPercent = e.payload.percent;
      if (!dlPaused && (dlSpeed === "Starting..." || e.payload.speed.includes("/s"))) dlSpeed = e.payload.speed;
    });
    const uErr = listen<string>("download-error", (e) => { status = e.payload; setTimeout(() => (status = ""), 6000); });
    const u2 = listen<string>("download-speed", (e) => { if (!dlPaused) { dlSpeed = e.payload; recordSpeedSample(e.payload); } });
    const u3 = listen<boolean>("download-finished", (e) => {
      const t = downloadingGame; const obj = downloadingObj; downloadingGame = null; downloadingObj = null;
      if (e.payload && t) {
        completedDownloads = [{ title: t, platform: obj?.platform || "Steam", cover: obj?.cover_url || null, time: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) }, ...completedDownloads];
        status = `${t} finished installing!`; loadGames(); setTimeout(() => (status = ""), 4000);
      }
    });
    const uPt = listen("playtime-updated", async () => { playtimes = await invoke("get_playtimes"); });
    return () => { uQr.then((f) => f()); u1.then((f) => f()); u2.then((f) => f()); u3.then((f) => f()); uErr.then((f) => f()); uPt.then((f) => f()); };
  });
</script>

<svelte:window onkeydown={(e) => {
  const tag = (e.target as HTMLElement)?.tagName;
  const typing = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
  if (e.key === "F11") { e.preventDefault(); toggleFs(); }
  else if (e.key === "Escape") {
    if (showAllAch) showAllAch = false;
    else if (showAddGame) showAddGame = false;
    else if (showDownloadsModal) showDownloadsModal = false;
    else if (showSetup) showSetup = false;
    else if (showWelcome) finishWelcome();
    else if (selectedGame) selectedGame = null;
  } else if (!typing && (e.key === "/" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f"))) {
    e.preventDefault();
    searchEl?.focus();
  }
}} />

<main style={contrastVars} onwheel={onWheel} onpointerdown={onPointerDown} onpointermove={onPointerMove} onpointerup={onPointerUp} class:grabbing={isDragging} class:zoomed-out={zoom < 0.6}>
  <header class="hud-wrap" onpointerdown={(e) => e.stopPropagation()}>
    <div class="nav-bar">
      <div class="brand-inline"><span class="logo">W//</span><h1>WRATH</h1><span class="count">{filtered.length}</span></div>
      <nav class="main-nav">
        <button class="nav-link" class:active={!favoritesOnly && !showDownloadsModal && !showAddGame && !showSetup} onclick={() => { favoritesOnly = false; showDownloadsModal = false; showAddGame = false; showSetup = false; }}>LIBRARY</button>
        <button class="nav-link" class:active={favoritesOnly} onclick={() => (favoritesOnly = !favoritesOnly)}>FAVORITES{#if favoriteIds.length > 0} ({favoriteIds.length}){/if}</button>
        <button class="nav-link" class:active={showDownloadsModal} onclick={() => (showDownloadsModal = true)}>DOWNLOADS{#if downloadingGame} •{/if}</button>
        <button class="nav-link" class:active={showAddGame} onclick={() => (showAddGame = true)}>+ ADD GAME</button>
        <button class="nav-link" class:active={showSetup} onclick={openSetup}>SETTINGS</button>
        <button class="nav-link" onclick={toggleFs} title="Toggle Fullscreen (F11)">{isFullscreen ? "🗗" : "⛶"}</button>
      </nav>
    </div>

    <div class="search-pill">
      <input bind:this={searchEl} type="text" placeholder="Search library... ( / )" bind:value={search} />
      <div class="tabs">
        {#each ["All", "Steam", "Epic", "Local"] as tab}
          <button class:active={filter === tab} onclick={() => (filter = tab)}>{tab}</button>
        {/each}
      </div>
      <button class="pill-btn" class:active={installedOnly} onclick={() => (installedOnly = !installedOnly)}>{installedOnly ? "✓ Installed" : "All Owned"}</button>
      <button class="pill-btn" class:active={viewMode === "canvas"} onclick={() => (viewMode = viewMode === "canvas" ? "grid" : "canvas")}>{viewMode === "canvas" ? "✦ Canvas" : "⊞ Grid"}</button>
      <button class="pill-btn" onclick={pickRandomGame}>🎲 Random</button>
      {#if viewMode === "canvas"}<button class="pill-btn" onclick={resetView}>⌖ Center</button>{/if}
      <button class="pill-btn" onclick={loadGames}>↻ Sync</button>
    </div>
  </header>

  {#if recentGames.length > 0}
    <div class="recent-strip" onpointerdown={(e) => e.stopPropagation()}>
      <span class="recent-tag">⏱ RECENT</span>
      {#each recentGames as rg (rg.id)}
        <button class="recent-chip" onclick={() => openGameDetail(rg)}>
          {#if rg.cover_url && !rg.cover_url.startsWith("data:video/")}<img src={rg.cover_url} alt="" />{/if}
          <span>{rg.title}</span>
        </button>
      {/each}
    </div>
  {/if}

  {#if viewMode === "canvas"}
    <div class="starfield">
      <div class="world" bind:this={worldEl} style="transform: translate3d({panX}px, {panY}px, 0) scale({zoom});">
        {#each nodes as node (node.game.id)}
          <div class="node" class:uninstalled={!node.game.installed} style="left: {node.x}px; top: {node.y}px;" onclick={() => openGameDetail(node.game)} role="button" tabindex="0">
            <div class="node-label">{node.game.title}</div>
            <div class="node-card">
              <div class="placeholder">{node.game.title[0]}</div>
              {#if node.game.cover_url}
                {#if node.game.cover_url.startsWith("data:video/")}
                  <video src={node.game.cover_url} autoplay loop muted playsinline></video>
                {:else}
                  <img src={node.game.cover_url} alt={node.game.title} decoding="async" draggable="false" onerror={(e) => handleImgError(e, node.game)} />
                {/if}
              {/if}
              <span class="dot" class:is-installed={node.game.installed}></span>
              <div class="node-action">DETAILS</div>
            </div>
          </div>
        {/each}
      </div>
    </div>
    <div class="minimap" onpointerdown={(e) => e.stopPropagation()}>
      {#each nodes as node (node.game.id)}<span class="mini-dot" class:is-installed={node.game.installed} style="left: {Math.min(95, node.x / 38)}%; top: {Math.min(92, node.y / 28)}%;"></span>{/each}
      <span class="mini-label">{filtered.length} GAMES</span>
    </div>
  {:else}
    <section class="grid">
      {#each filtered as game (game.id)}
        <div class="grid-card" class:uninstalled={!game.installed} onclick={() => openGameDetail(game)} role="button" tabindex="0">
          <div class="art">
            <div class="placeholder">{game.title[0]}</div>
            {#if game.cover_url && !game.cover_url.startsWith("data:video/")}<img src={game.cover_url} alt={game.title} loading="lazy" decoding="async" onerror={(e) => handleImgError(e, game)} />{/if}
            <span class="badge">{game.platform}</span>
            <span class="dot" class:is-installed={game.installed}></span>
            <div class="node-action">DETAILS</div>
          </div>
          <div class="g-title">{game.title}</div>
        </div>
      {/each}
    </section>
  {/if}

  {#if selectedGame}
    <div class="drawer-backdrop" onwheel={(e) => e.stopPropagation()} onpointerdown={(e) => { e.stopPropagation(); selectedGame = null; }}>
      <aside class="drawer" onpointerdown={(e) => e.stopPropagation()}>
        <button class="close-drawer" onclick={() => (selectedGame = null)}>✕</button>
        <div class="drawer-hero">
          <div class="placeholder">{selectedGame.title[0]}</div>
          {#if gameDetails?.hero_url || selectedGame.cover_url}
            {@const heroSrc = gameDetails?.hero_url || selectedGame.cover_url || ""}
            {#if heroSrc.startsWith("data:video/")}
              <video src={heroSrc} autoplay loop muted playsinline></video>
            {:else}
              <img src={heroSrc} alt={selectedGame.title} onerror={(e) => { const img = e.currentTarget as HTMLImageElement; if (selectedGame?.cover_url && img.src !== selectedGame.cover_url) img.src = selectedGame.cover_url; else img.style.display = "none"; }} />
            {/if}
          {/if}
          <div class="hero-fade"></div>
          {#if gameDetails?.logo_url}<img class="hero-logo" src={gameDetails.logo_url} alt="" onerror={(e) => ((e.currentTarget as HTMLImageElement).style.display = "none")} />{/if}
        </div>
        <div class="drawer-body">
          <div class="drawer-meta">
            <span class="plat-pill">{selectedGame.platform}</span>
            <span class="stat-pill" class:installed={selectedGame.installed}><span class="mini-indicator"></span>{selectedGame.installed ? "Installed" : "Not Installed"}</span>
            {#if gameDetails?.size_gb}<span class="plat-pill">{gameDetails.size_gb}</span>{/if}
            <span class="plat-pill">⏱ {formatPlaytime(playtimes[selectedGame.id])}</span>
          </div>
          <h2>{selectedGame.title}</h2>
          {#if gameDetails?.developer || gameDetails?.release_date}
            <div class="sub-info">{#if gameDetails.developer}<span>By <strong>{gameDetails.developer}</strong></span>{/if}{#if gameDetails.release_date}<span>• {gameDetails.release_date}</span>{/if}</div>
          {/if}
          {#if gameDetails?.genres?.length}<div class="genre-row">{#each gameDetails.genres as g}<span class="genre-tag">{g}</span>{/each}</div>{/if}
          <p class="game-desc">{gameDetails?.description || "Ready to launch or install."}</p>

          <div class="quick-tools">
            <button type="button" class="tool-btn" class:fav-active={favoriteIds.includes(selectedGame.id)} onclick={() => toggleFavorite(selectedGame!.id)}>
              {favoriteIds.includes(selectedGame.id) ? "★ Favorited" : "☆ Favorite"}
            </button>
            <button type="button" class="tool-btn" onclick={() => pickCustomArt("cover")}>🎞 Custom Cover</button>
            <button type="button" class="tool-btn" onclick={() => pickCustomArt("hero")}>🖼 Custom Hero</button>
            {#if selectedGame.cover_url?.startsWith("data:") || gameDetails?.hero_url?.startsWith("data:")}
              <button type="button" class="tool-btn" onclick={resetCustomArt}>↺ Reset Art</button>
            {/if}
            {#if selectedGame.platform === "Steam"}<button type="button" class="tool-btn" onclick={() => openUrl(`https://https://protondb.com/app/${selectedGame!.id.replace("steam_", "")}`)}>🐧 ProtonDB</button>{/if}
            {#if gameDetails?.install_path}<button type="button" class="tool-btn" onclick={() => invoke("open_game_folder", { path: gameDetails!.install_path })}>📁 Files</button>{/if}
          </div>

          <div class="perf-row">
            <label class="toggle-chip" class:on={useGamemode}><input type="checkbox" checked={useGamemode} onchange={(e) => { useGamemode = e.currentTarget.checked; if (selectedGame) localStorage.setItem(`gm_${selectedGame.id}`, useGamemode ? "1" : "0"); }} /><span>⚡ GameMode</span></label>
            <label class="toggle-chip" class:on={useMangohud}><input type="checkbox" checked={useMangohud} onchange={(e) => { useMangohud = e.currentTarget.checked; if (selectedGame) localStorage.setItem(`mh_${selectedGame.id}`, useMangohud ? "1" : "0"); }} /><span>📊 MangoHud</span></label>
            {#if selectedGame.platform === "Steam"}
              <label class="toggle-chip" class:on={useSteamRuntime} title="Enable only for Rockstar / EA / Ubisoft 3rd-party DRM games"><input type="checkbox" checked={useSteamRuntime} onchange={(e) => { useSteamRuntime = e.currentTarget.checked; if (selectedGame) localStorage.setItem(`sr_${selectedGame.id}`, useSteamRuntime ? "1" : "0"); }} /><span>🧩 3rd-Party DRM</span></label>
            {/if}
          </div>

          {#if selectedGame.platform !== "Steam" || selectedGame.launch_target.startsWith("DIRECT::")}
            <label class="runner-box"><span>Compatibility Runner</span>
              <select value={selectedRunner} onchange={(e) => changeRunner(e.currentTarget.value)}><option value="auto">umu-run (Proton — Recommended)</option><option value="umu-run">umu-run (Proton)</option><option value="wine" disabled>System Wine (Unsupported — throws prefix errors)</option></select>
            </label>
          {/if}

          <label class="runner-box"><span>Launch Arguments (optional)</span>
            <input class="field" type="text" placeholder="e.g. -novid -fullscreen" value={customLaunchArgs} oninput={(e) => { customLaunchArgs = e.currentTarget.value; if (selectedGame) localStorage.setItem(`args_${selectedGame.id}`, customLaunchArgs); }} />
          </label>

          {#if gameAchievements && gameAchievements.total > 0}
            {@const achPct = Math.round((gameAchievements.unlocked_count / gameAchievements.total) * 100)}
            {@const unlockedList = gameAchievements.items.filter((a) => a.unlocked)}
            {@const lockedList = gameAchievements.items.filter((a) => !a.unlocked)}
            {@const featured = gameAchievements.items[focusedAchIdx] || gameAchievements.items[0]}
            <div class="steam-ach-card">
              <div class="ach-top-lbl">ACHIEVEMENTS</div>
              <div class="ach-sub-lbl">You've unlocked <strong>{gameAchievements.unlocked_count}/{gameAchievements.total}</strong> ({achPct}%)</div>
              <div class="dl-bar"><div class="dl-fill" style="width: {achPct}%"></div></div>
              {#if featured}
                <div class="ach-spotlight">
                  {#if featured.icon}<img src={featured.icon} alt="" class:locked-img={!featured.unlocked} />{/if}
                  <div class="ach-spot-txt"><strong>{featured.name}</strong><span>{featured.description}</span></div>
                </div>
              {/if}
              {#if unlockedList.length > 0}
                <div class="ach-icon-grid">
                  {#each unlockedList.slice(0, 8) as ach, i}
                    <button type="button" class="ach-tile unlocked" class:active={focusedAchIdx === i} onmouseenter={() => (focusedAchIdx = i)} onclick={() => (focusedAchIdx = i)} title={ach.name}>
                      {#if ach.icon}<img src={ach.icon} alt={ach.name} />{/if}
                    </button>
                  {/each}
                </div>
              {/if}
              {#if lockedList.length > 0}
                <div class="ach-locked-lbl">Locked Achievements</div>
                <div class="ach-icon-grid">
                  {#each lockedList.slice(0, 7) as ach, idx}
                    {@const realIdx = unlockedList.length + idx}
                    <button type="button" class="ach-tile locked" class:active={focusedAchIdx === realIdx} onmouseenter={() => (focusedAchIdx = realIdx)} onclick={() => (focusedAchIdx = realIdx)} title={ach.name}>
                      {#if ach.icon}<img src={ach.icon} alt={ach.name} />{/if}
                    </button>
                  {/each}
                  {#if lockedList.length > 7}<button type="button" class="ach-more-tile" onclick={() => (showAllAch = true)}>+{lockedList.length - 7}</button>{/if}
                </div>
              {/if}
              <button type="button" class="ach-view-all" onclick={() => (showAllAch = true)}>View All Achievements</button>
            </div>
          {/if}

          {#if !selectedGame.installed}
            <div class="runner-box">
              <div class="label-row">
                <span>Install Drive / Location</span>
                <button type="button" class="link-btn" onclick={pickCustomInstallDrive}>📁 Custom Folder</button>
              </div>
              <select value={selectedInstallDir} onchange={(e) => { selectedInstallDir = e.currentTarget.value; localStorage.setItem("wrath_install_dir", selectedInstallDir); }}>
                {#each installDrives as drv}
                  <option value={drv.path}>{drv.label}</option>
                {/each}
              </select>
            </div>
          {/if}

          <div class="drawer-actions">
            <button class="btn-primary big-btn" onclick={runSelectedAction}>{selectedGame.installed ? "▶ PLAY NOW" : "⬇ INSTALL GAME"}</button>
            {#if selectedGame.id.startsWith("custom_")}<button class="btn-danger" onclick={() => removeCustom(selectedGame!.id)}>🗑 Remove from Wrath</button>
            {:else if selectedGame.installed && (selectedGame.platform === "Steam" || selectedGame.platform === "Epic")}<button class="btn-danger" onclick={uninstallSelected}>🗑 Uninstall</button>{/if}
          </div>
        </div>
      </aside>
    </div>
  {/if}

  {#if showAllAch && gameAchievements}
    {@const easyAch = gameAchievements.items.filter((a) => a.global_pct >= 35)}
    {@const medAch = gameAchievements.items.filter((a) => a.global_pct >= 10 && a.global_pct < 35)}
    {@const hardAch = gameAchievements.items.filter((a) => a.global_pct < 10)}
    {@const activeAchList = achDiffTab === "easy" ? easyAch : achDiffTab === "medium" ? medAch : achDiffTab === "hard" ? hardAch : gameAchievements.items}
    <div class="modal-backdrop" onwheel={(e) => e.stopPropagation()} onpointerdown={(e) => { e.stopPropagation(); showAllAch = false; }}>
      <div class="dl-modal" style="width: min(600px, 92vw);" onpointerdown={(e) => e.stopPropagation()}>
        <div class="dl-modal-head">
          <h2>🏆 {selectedGame?.title} ({gameAchievements.unlocked_count}/{gameAchievements.total})</h2>
          <button class="close-drawer" style="position:static" onclick={() => (showAllAch = false)}>✕</button>
        </div>
        <div class="settings-tabs" style="align-self: flex-start;">
          <button type="button" class:active={achDiffTab === "all"} onclick={() => (achDiffTab = "all")}>All ({gameAchievements.total})</button>
          <button type="button" class:active={achDiffTab === "easy"} onclick={() => (achDiffTab = "easy")}>🟢 Easy ({easyAch.length})</button>
          <button type="button" class:active={achDiffTab === "medium"} onclick={() => (achDiffTab = "medium")}>🟡 Medium ({medAch.length})</button>
          <button type="button" class:active={achDiffTab === "hard"} onclick={() => (achDiffTab = "hard")}>🔴 Hard ({hardAch.length})</button>
        </div>
        <div class="ach-full-list">
          {#each activeAchList as ach}
            <div class="ach-full-row" class:unlocked={ach.unlocked}>
              {#if ach.icon}<img src={ach.icon} alt="" />{/if}
              <div class="ach-spot-txt" style="flex:1;"><strong>{ach.unlocked ? "✓ " : ""}{ach.name}</strong><span>{ach.description}</span></div>
              <span class="rarity-pill">{ach.global_pct.toFixed(1)}%</span>
            </div>
          {/each}
        </div>
      </div>
    </div>
  {/if}

  {#if showAddGame}
    <div class="modal-backdrop" onwheel={(e) => e.stopPropagation()} onpointerdown={(e) => { e.stopPropagation(); showAddGame = false; }}>
      <div class="modal" onpointerdown={(e) => e.stopPropagation()}>
        <h2>+ Add Game Manually</h2>
        <p class="sub">Add any PC disc install, DRM-free `.exe`, `.AppImage`, or Linux binary to launch through Wrath.</p>
        <label><span>Game Title</span><input class="field" type="text" placeholder="e.g. Need for Speed Most Wanted" bind:value={customTitle} /></label>
        <label><div class="label-row"><span>Executable Path</span><button type="button" class="link-btn" onclick={browseExe}>📁 Browse...</button></div><input class="field" type="text" placeholder="/path/to/game.exe" bind:value={customExe} /></label>
        <label><div class="label-row"><span>Custom Cover / GIF / MP4 (optional)</span><button type="button" class="link-btn" onclick={browseCover}>🖼 Browse...</button></div><input class="field" type="text" placeholder="/path/to/cover.gif" bind:value={customCover} /></label>
        <div class="modal-actions"><button class="btn-ghost" onclick={() => (showAddGame = false)}>Cancel</button><button class="btn-primary" onclick={saveCustomGame}>Add to Library</button></div>
      </div>
    </div>
  {/if}

  {#if showDownloadsModal}
    <div class="modal-backdrop" onwheel={(e) => e.stopPropagation()} onpointerdown={(e) => { e.stopPropagation(); showDownloadsModal = false; }}>
      <div class="dl-modal" onpointerdown={(e) => e.stopPropagation()}>
        <div class="dl-modal-head"><h2>⬇ Downloads</h2><button class="close-drawer" style="position:static" onclick={() => (showDownloadsModal = false)}>✕</button></div>
        {#if downloadingGame}
          <div class="active-dl-banner">
            {#if downloadingObj?.cover_url && !downloadingObj.cover_url.startsWith("data:video/")}<img class="banner-bg" src={downloadingObj.cover_url} alt="" />{/if}
            <div class="banner-overlay"></div>
            <div class="banner-content">
              <div class="banner-left"><span class="plat-pill">{downloadingObj?.platform || "Steam"}</span><h3>{downloadingGame}</h3><div class="banner-sub">{dlPaused ? "Paused" : `${dlSpeed} • ${dlEta}`}</div></div>
              <div class="banner-right"><span class="big-pct">{dlPercent.toFixed(1)}%</span><button class="pause-btn" onclick={togglePause}>{dlPaused ? "▶ Resume" : "⏸ Pause"}</button><button class="stop-btn" onclick={stopDownload}>✕ Cancel</button></div>
            </div>
            <div class="banner-progress"><div class="dl-fill" class:paused={dlPaused} style="width: {dlPercent}%"></div></div>
          </div>
          <div class="graph-box">
            <div class="graph-stats"><div><span>NETWORK</span><strong>{dlPaused ? "0.0 MB/s" : dlSpeed}</strong></div><div><span>PEAK</span><strong>{peakSpeed.toFixed(1)} MB/s</strong></div></div>
            <div class="bars">{#each speedHistory as val}{@const maxVal = Math.max(peakSpeed, 0.05)}<div class="bar-col" style="height: {Math.max(6, (val / maxVal) * 100)}%"></div>{/each}</div>
          </div>
        {:else}
          <div class="empty-dl">No active downloads right now. Click any uninstalled game on the Canvas to start downloading.</div>
        {/if}
        {#if completedDownloads.length > 0}
          <div class="comp-sec"><h4>Completed <span class="count">{completedDownloads.length}</span></h4>
            {#each completedDownloads as item}<div class="comp-row">{#if item.cover && !item.cover.startsWith("data:video/")}<img src={item.cover} alt="" />{/if}<div class="comp-info"><strong>{item.title}</strong><span>{item.platform} • Finished at {item.time}</span></div></div>{/each}
          </div>
        {/if}
      </div>
    </div>
  {/if}

  {#if showSetup}
    <div class="modal-backdrop" onwheel={(e) => e.stopPropagation()} onpointerdown={(e) => e.stopPropagation()}>
      <div class="modal" style="width: min(490px, 92vw);">
        <div class="modal-top">
          <h2>Wrath Settings</h2>
          <div class="settings-tabs">
            <button type="button" class:active={settingsTab === "accounts"} onclick={() => (settingsTab = "accounts")}>🔗 Accounts</button>
            <button type="button" class:active={settingsTab === "appearance"} onclick={() => (settingsTab = "appearance")}>🎨 Theme</button>
            <button type="button" class:active={settingsTab === "system"} onclick={() => (settingsTab = "system")}>⚙ Backends</button>
          </div>
        </div>
        <div class="tab-page">
          {#if settingsTab === "accounts"}
            <label><div class="label-row"><span>SteamID64</span><button type="button" class="link-btn" onclick={() => openUrl("https://https://steampowered.com/account/")}>↗ Find SteamID</button></div><input class="field" type="text" placeholder="e.g. 76561198000000000" bind:value={steamIdInput} /></label>
            <label><div class="label-row"><span>Steam Web API Key</span><button type="button" class="link-btn" onclick={() => openUrl("https://steamcommunity.com/dev/apikey")}>↗ Get API Key</button></div><input class="field" type="password" placeholder="32-character API key" bind:value={steamKeyInput} /></label>
            <div class="theme-box">
              <div class="label-row"><span>Epic Games {epicConnected ? "✓ Connected" : "(Not Connected)"}</span><button type="button" class="link-btn" onclick={() => openUrl("https://legendary.gl/epiclogin")}>↗ Get Login Code</button></div>
              <div class="epic-row"><input class="field" type="text" placeholder="Paste authorizationCode..." bind:value={epicCodeInput} /><button type="button" class="btn-primary" onclick={connectEpic}>Connect</button></div>
              {#if epicMsg}<div class="qr-msg">{epicMsg}</div>{/if}
            </div>
            <div class="theme-box">
              <div class="label-row"><span>Native Steam Downloader {steamNativeReady ? "✓ Ready" : "(Scan Once)"}</span><button type="button" class="link-btn" onclick={startSteamQr}>📱 Scan QR Code</button></div>
              {#if qrStatus}<div class="qr-msg">{qrStatus}</div>{/if}
              {#if qrAscii}<pre class="qr-box">{qrAscii}</pre>{/if}
            </div>
          {:else if settingsTab === "appearance"}
            <div class="preset-row">{#each quickColors as qc}<button type="button" class="preset-dot" class:chosen={accentColor.toLowerCase() === qc} style="background: {qc};" onclick={() => { accentColor = qc; hexToHsv(qc); localStorage.setItem("wrath_accent", qc); }}></button>{/each}</div>
            <div class="theme-box">
              <div class="picker-stage" style="height: 155px;"><div class="preview-block" style="background: {accentColor};"></div><div class="sv-pad" style="background-color: hsl({hue}, 100%, 50%);" onpointerdown={(e) => { draggingSV = true; e.currentTarget.setPointerCapture(e.pointerId); handleSVPointer(e); }} onpointermove={(e) => { if (draggingSV) handleSVPointer(e); }} onpointerup={() => (draggingSV = false)} role="slider" aria-label="Saturation" aria-valuenow={sat} tabindex="0"><div class="sv-white"></div><div class="sv-black"></div><div class="picker-ring" style="left: {sat}%; top: {100 - val}%;"></div></div></div>
              <div class="hue-bar" onpointerdown={(e) => { draggingHue = true; e.currentTarget.setPointerCapture(e.pointerId); handleHuePointer(e); }} onpointermove={(e) => { if (draggingHue) handleHuePointer(e); }} onpointerup={() => (draggingHue = false)} role="slider" aria-label="Hue" aria-valuenow={hue} tabindex="0"><div class="hue-ring" style="left: {(hue / 360) * 100}%;"></div></div>
              <div class="readout-row"><div class="readout-box"><span>HEX</span><input type="text" value={accentColor.toUpperCase()} oninput={onHexInput} maxlength="7" /></div><div class="readout-box"><span>RGB</span><input type="text" value={rgbString} readonly /></div></div>
            </div>
          {:else}
            <div class="theme-box">
              <div class="label-row">
                <span>Extra Game / Drive Folders</span>
                <button type="button" class="link-btn" onclick={addExtraFolder}>📁 Add Folder</button>
              </div>
              {#if extraPaths.length === 0}
                <div class="sub" style="font-size:0.74rem;">All mounted drives in /proc/mounts are scanned automatically. Add custom paths here if needed.</div>
              {:else}
                {#each extraPaths as ep}
                  <div class="sys-row"><span style="font-family:monospace; font-size:0.74rem;">{ep}</span><button type="button" class="link-btn" onclick={() => removeExtraFolder(ep)}>✕</button></div>
                {/each}
              {/if}
            </div>
            <div class="theme-box">
              <div class="sys-row"><span>DepotDownloader (Steam Installs)</span><strong class:ok={backendStatus.depotdownloader}>{backendStatus.depotdownloader ? "✓ Installed" : "Missing"}</strong></div>
              <div class="sys-row"><span>Legendary (Epic Games)</span><strong class:ok={backendStatus.legendary}>{backendStatus.legendary ? "✓ Installed" : "Missing"}</strong></div>
              <div class="sys-row"><span>umu-run (Proton Launcher)</span><strong class:ok={backendStatus.umu}>{backendStatus.umu ? "✓ Installed" : "Missing"}</strong></div>
              <div class="sys-row"><span>GameMode (CPU Optimizer)</span><strong class:ok={backendStatus.gamemode}>{backendStatus.gamemode ? "✓ Installed" : "Optional"}</strong></div>
              <div class="sys-row"><span>MangoHud (FPS Overlay)</span><strong class:ok={backendStatus.mangohud}>{backendStatus.mangohud ? "✓ Installed" : "Optional"}</strong></div>
              <button type="button" class="btn-primary" style="margin-top:6px;" disabled={installingBackends} onclick={autoInstallBackends}>{installingBackends ? "Installing Backends..." : "⬇ Auto-Install Missing Backends"}</button>
              {#if backendMsg}<div class="qr-msg">{backendMsg}</div>{/if}
            </div>
          {/if}
        </div>
        <div class="modal-actions"><button class="btn-ghost" onclick={skipSetup}>Close</button><button class="btn-primary" onclick={saveSetup}>Save & Sync Library</button></div>
      </div>
    </div>
  {/if}

  {#if showWelcome}
    <div class="modal-backdrop" onwheel={(e) => e.stopPropagation()} onpointerdown={(e) => e.stopPropagation()}>
      <div class="modal" style="width: min(500px, 92vw);">
        <div class="modal-top"><h2>✦ Welcome to WRATH</h2><span class="plat-pill">Step {welcomeStep} of 3</span></div>
        {#if welcomeStep === 1}
          <p class="sub">Wrath unifies your Steam, Epic, and local PC games onto an interactive 60 FPS constellation canvas. Let's check your Linux CLI backends first:</p>
          <div class="theme-box">
            <div class="sys-row"><span>DepotDownloader (Steam Installs)</span><strong class:ok={backendStatus.depotdownloader}>{backendStatus.depotdownloader ? "✓ Ready" : "Missing"}</strong></div>
            <div class="sys-row"><span>Legendary (Epic Games)</span><strong class:ok={backendStatus.legendary}>{backendStatus.legendary ? "✓ Ready" : "Missing"}</strong></div>
            <div class="sys-row"><span>umu-run (Proton Runner)</span><strong class:ok={backendStatus.umu}>{backendStatus.umu ? "✓ Ready" : "Missing"}</strong></div>
            <button type="button" class="btn-primary" disabled={installingBackends} onclick={autoInstallBackends}>{installingBackends ? "Installing..." : "⬇ Auto-Install Missing Backends"}</button>
            {#if backendMsg}<div class="qr-msg">{backendMsg}</div>{/if}
          </div>
          <div class="modal-actions"><button class="btn-ghost" onclick={finishWelcome}>Skip Wizard</button><button class="btn-primary" onclick={() => (welcomeStep = 2)}>Next: Connect Accounts →</button></div>
        {:else if welcomeStep === 2}
          <p class="sub">Optionally link your Steam Web API key or Epic Games account to view and install all your owned games.</p>
          <label><span>SteamID64</span><input class="field" type="text" placeholder="e.g. 76561198000000000" bind:value={steamIdInput} /></label>
          <label><span>Steam Web API Key</span><input class="field" type="password" placeholder="32-character API key" bind:value={steamKeyInput} /></label>
          <div class="modal-actions"><button class="btn-ghost" onclick={() => (welcomeStep = 1)}>← Back</button><button class="btn-primary" onclick={() => (welcomeStep = 3)}>Next: Theme Studio →</button></div>
        {:else}
          <p class="sub">Pick your signature Wrath accent color (you can fine-tune any color anytime in SETTINGS):</p>
          <div class="preset-row" style="justify-content:center; padding: 12px 0;">{#each quickColors as qc}<button type="button" class="preset-dot" style="width:36px; height:36px; background:{qc};" class:chosen={accentColor.toLowerCase() === qc} onclick={() => { accentColor = qc; hexToHsv(qc); localStorage.setItem("wrath_accent", qc); }}></button>{/each}</div>
          <div class="modal-actions"><button class="btn-ghost" onclick={() => (welcomeStep = 2)}>← Back</button><button class="btn-primary" onclick={async () => { finishWelcome(); await saveSetup(); }}>🚀 Launch Wrath</button></div>
        {/if}
      </div>
    </div>
  {/if}

  {#if downloadingGame}
    <div class="dl-card" onclick={() => (showDownloadsModal = true)} onpointerdown={(e) => e.stopPropagation()} role="button" tabindex="0">
      <div class="dl-top"><div class="dl-info"><span class="dl-title">{downloadingGame} ↗</span><span class="dl-meta">{dlPaused ? "PAUSED" : dlSpeed} • {dlPercent.toFixed(1)}% • {dlEta}</span></div><div class="dl-actions" onclick={(e) => e.stopPropagation()}><button class="pause-btn" onclick={togglePause}>{dlPaused ? "▶" : "⏸"}</button><button class="stop-btn" onclick={stopDownload}>⏹</button></div></div>
      <div class="dl-bar"><div class="dl-fill" class:paused={dlPaused} style="width: {dlPercent}%"></div></div>
    </div>
  {:else if status}
    <div class="toast" onpointerdown={(e) => e.stopPropagation()}>{status}</div>
  {/if}
</main>

<style>
  :global(body) { margin: 0; background: #07080b; color: #e6e8ee; font-family: system-ui, sans-serif; user-select: none; overflow: hidden; }
  main { width: 100vw; height: 100vh; position: relative; cursor: grab; background: radial-gradient(circle at 50% 45%, color-mix(in srgb, var(--accent) 14%, #0b0e14) 0%, #06070a 78%); }
  main.grabbing { cursor: grabbing; }
  .hud-wrap { position: fixed; top: 14px; left: 20px; right: 20px; z-index: 30; display: flex; flex-direction: column; gap: 8px; pointer-events: none; }
  .nav-bar { pointer-events: auto; display: flex; align-items: center; justify-content: space-between; background: rgba(12, 15, 22, 0.94); border: 1px solid rgba(255,255,255,0.08); padding: 0 18px; border-radius: 12px; height: 44px; }
  .brand-inline { display: flex; align-items: center; gap: 9px; }
  .logo { font-weight: 900; color: var(--accent-ui); letter-spacing: 0.05em; }
  h1 { margin: 0; font-size: 0.9rem; letter-spacing: 0.12em; color: #f8fafc; }
  .count { font-size: 0.76rem; color: #64748b; background: #161b26; padding: 2px 7px; border-radius: 6px; }
  .main-nav { display: flex; align-items: center; gap: 20px; height: 100%; }
  .nav-link { height: 100%; background: transparent; border: none; border-bottom: 3px solid transparent; color: #cbd5e1; font-size: 0.8rem; font-weight: 800; letter-spacing: 0.08em; cursor: pointer; padding: 0 2px; display: flex; align-items: center; }
  .nav-link:hover { color: #ffffff; }
  .nav-link.active { color: var(--accent-ui); border-bottom-color: var(--accent); }
  .search-pill { pointer-events: auto; align-self: flex-start; display: flex; align-items: center; gap: 8px; background: rgba(14, 17, 24, 0.9); border: 1px solid rgba(255,255,255,0.08); padding: 6px 12px; border-radius: 10px; flex-wrap: wrap; }
  input { background: transparent; border: none; color: #fff; outline: none; font-size: 0.85rem; width: 160px; }
  .tabs { display: flex; gap: 2px; background: #121620; padding: 3px; border-radius: 8px; }
  .tabs button, .pill-btn { background: transparent; border: 1px solid transparent; color: #94a3b8; padding: 5px 10px; border-radius: 6px; cursor: pointer; font-size: 0.78rem; font-weight: 600; }
  .tabs button.active, .pill-btn.active { background: var(--accent); color: var(--accent-fg); border-color: rgba(255,255,255,0.2); }
  .recent-strip { position: fixed; top: 112px; left: 20px; z-index: 28; display: flex; align-items: center; gap: 8px; background: rgba(14, 17, 24, 0.86); border: 1px solid rgba(255,255,255,0.08); padding: 5px 10px; border-radius: 10px; max-width: calc(100vw - 40px); overflow-x: auto; }
  .recent-tag { font-size: 0.66rem; font-weight: 800; letter-spacing: 0.08em; color: var(--accent-ui); white-space: nowrap; }
  .recent-chip { display: flex; align-items: center; gap: 6px; background: #151a26; border: 1px solid rgba(255,255,255,0.08); color: #e2e8f0; padding: 3px 9px 3px 4px; border-radius: 7px; font-size: 0.74rem; font-weight: 600; cursor: pointer; white-space: nowrap; }
  .recent-chip img { width: 28px; height: 16px; object-fit: cover; border-radius: 4px; }
  .starfield { width: 100%; height: 100%; background-image: radial-gradient(rgba(255,255,255,0.12) 1px, transparent 1px); background-size: 48px 48px; }
  .world { position: absolute; top: 0; left: 0; transform-origin: 0 0; will-change: transform; }
  .node { position: absolute; width: 135px; cursor: pointer; contain: layout style; }
  .node:hover { z-index: 20; }
  .node-label { font-size: 0.72rem; font-weight: 600; color: #cbd5e1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; margin-bottom: 4px; opacity: 0.85; }
  main.zoomed-out .node-label { display: none; }
  .node-card { position: relative; aspect-ratio: 16 / 9; border-radius: 7px; overflow: hidden; background: #151923; border: 1px solid rgba(255,255,255,0.1); }
  .node.uninstalled .node-card img { opacity: 0.55; }
  .node-card img, .node-card video, .art img, .drawer-hero > video { position: relative; z-index: 1; width: 100%; height: 100%; object-fit: cover; image-rendering: optimizeSpeed; }
  .placeholder { position: absolute; inset: 0; display: grid; place-items: center; font-weight: 700; color: #334155; }
  .dot { position: absolute; top: 6px; right: 6px; z-index: 2; width: 8px; height: 8px; border-radius: 50%; background: #ef4444; box-shadow: 0 0 6px rgba(239,68,68,0.8); border: 1px solid rgba(0,0,0,0.6); }
  .dot.is-installed { background: #22c55e; box-shadow: 0 0 6px rgba(34,197,94,0.85); }
  .node-action { position: absolute; inset: 0; z-index: 3; background: rgba(7,8,11,0.78); display: grid; place-items: center; font-size: 0.72rem; font-weight: 800; letter-spacing: 0.08em; color: var(--accent-ui); opacity: 0; }
  .node:hover .node-action, .grid-card:hover .node-action { opacity: 1; }
  .minimap { position: fixed; bottom: 18px; right: 20px; width: 180px; height: 110px; background: rgba(12,15,22,0.9); border: 1px solid rgba(255,255,255,0.1); border-radius: 12px; z-index: 30; overflow: hidden; }
  .mini-dot { position: absolute; width: 3px; height: 3px; border-radius: 50%; background: #ef4444; }
  .mini-dot.is-installed { background: #22c55e; }
  .mini-label { position: absolute; bottom: 5px; left: 8px; font-size: 0.6rem; color: #64748b; letter-spacing: 0.08em; }
  .grid { padding: 132px 32px 32px; height: calc(100vh - 164px); overflow-y: auto; display: grid; grid-template-columns: repeat(auto-fill, minmax(175px, 1fr)); gap: 20px; cursor: default; }
  .grid-card { cursor: pointer; }
  .art { position: relative; aspect-ratio: 16 / 9; border-radius: 8px; overflow: hidden; background: #151923; }
  .badge { position: absolute; top: 6px; left: 6px; z-index: 2; font-size: 0.65rem; font-weight: 700; padding: 2px 6px; border-radius: 4px; background: rgba(15,23,42,0.85); }
  .g-title { margin-top: 6px; font-size: 0.85rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .toast { position: fixed; bottom: 20px; left: 20px; background: #111622; border: 1px solid var(--accent-ui); color: #fff; padding: 10px 16px; border-radius: 10px; font-size: 0.85rem; z-index: 40; }
  .dl-card { position: fixed; bottom: 20px; left: 20px; width: 350px; background: rgba(14, 18, 27, 0.95); border: 1px solid var(--accent-ui); border-radius: 12px; padding: 12px 14px; z-index: 45; display: flex; flex-direction: column; gap: 10px; cursor: pointer; }
  .dl-top { display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .dl-info { display: flex; flex-direction: column; min-width: 0; }
  .dl-title { font-size: 0.85rem; font-weight: 700; color: #f8fafc; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .dl-meta { font-size: 0.72rem; color: var(--accent-ui); font-weight: 600; margin-top: 2px; }
  .dl-actions { display: flex; gap: 6px; flex-shrink: 0; }
  .pause-btn { background: #1e293b; border: 1px solid #334155; color: #e2e8f0; padding: 5px 10px; border-radius: 6px; font-size: 0.75rem; font-weight: 700; cursor: pointer; }
  .stop-btn { background: #dc2626; border: none; color: #fff; padding: 5px 10px; border-radius: 6px; font-weight: 700; cursor: pointer; }
  .dl-bar { width: 100%; height: 6px; background: #1e293b; border-radius: 99px; overflow: hidden; }
  .dl-fill { height: 100%; background: var(--accent); transition: width 0.25s ease; }
  .dl-fill.paused { background: #eab308; }
  .drawer-backdrop { position: fixed; inset: 0; background: rgba(4, 6, 10, 0.65); z-index: 55; display: flex; justify-content: flex-end; cursor: default; }
  .drawer { width: min(460px, 94vw); height: 100vh; background: #0c1018; border-left: 1px solid rgba(255,255,255,0.1); display: flex; flex-direction: column; position: relative; overflow-y: auto; }
  .close-drawer { position: absolute; top: 14px; right: 14px; z-index: 10; width: 32px; height: 32px; border-radius: 50%; background: rgba(10,13,20,0.85); border: 1px solid rgba(255,255,255,0.15); color: #fff; cursor: pointer; font-weight: 700; }
  .drawer-hero { position: relative; width: 100%; height: 220px; flex-shrink: 0; background: #141923; overflow: hidden; }
  .drawer-hero > img:first-of-type { position: relative; z-index: 1; width: 100%; height: 100%; object-fit: cover; }
  .hero-fade { position: absolute; inset: 0; z-index: 2; background: linear-gradient(to top, #0c1018 4%, rgba(12,16,24,0.35) 60%, transparent 100%); }
  .hero-logo { position: absolute; bottom: 12px; left: 22px; z-index: 3; max-height: 68px; max-width: 65%; object-fit: contain; }
  .drawer-body { padding: 14px 24px 22px; display: flex; flex-direction: column; gap: 12px; flex: 1; }
  .drawer-meta { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .plat-pill { background: #161d2b; color: #cbd5e1; font-size: 0.7rem; font-weight: 700; padding: 4px 10px; border-radius: 6px; text-transform: uppercase; }
  .stat-pill { display: flex; align-items: center; gap: 6px; font-size: 0.74rem; font-weight: 700; color: #ef4444; background: rgba(239,68,68,0.12); padding: 4px 10px; border-radius: 6px; }
  .stat-pill .mini-indicator { width: 7px; height: 7px; border-radius: 50%; background: #ef4444; }
  .stat-pill.installed { color: #22c55e; background: rgba(34,197,94,0.12); }
  .stat-pill.installed .mini-indicator { background: #22c55e; }
  .drawer-body h2 { margin: 0; font-size: 1.45rem; color: #f8fafc; line-height: 1.2; }
  .sub-info { font-size: 0.78rem; color: #94a3b8; display: flex; gap: 6px; flex-wrap: wrap; }
  .sub-info strong { color: #e2e8f0; }
  .genre-row { display: flex; gap: 6px; flex-wrap: wrap; }
  .genre-tag { font-size: 0.7rem; font-weight: 600; color: var(--accent-ui); background: color-mix(in srgb, var(--accent) 14%, #131824); border: 1px solid color-mix(in srgb, var(--accent) 30%, transparent); padding: 3px 9px; border-radius: 99px; }
  .game-desc { margin: 2px 0; font-size: 0.83rem; line-height: 1.52; color: #cbd5e1; }
  .quick-tools { display: flex; gap: 7px; flex-wrap: wrap; }
  .tool-btn { background: #141a26; border: 1px solid #242e42; color: #cbd5e1; padding: 6px 10px; border-radius: 8px; font-size: 0.74rem; font-weight: 600; cursor: pointer; }
  .tool-btn.fav-active { border-color: var(--accent-ui); color: var(--accent-ui); background: color-mix(in srgb, var(--accent) 16%, #141a26); }
  .perf-row { display: flex; gap: 8px; }
  .toggle-chip { flex: 1; display: flex; align-items: center; justify-content: center; gap: 6px; background: #141924; border: 1px solid #263042; color: #94a3b8; padding: 8px; border-radius: 8px; font-size: 0.78rem; font-weight: 700; cursor: pointer; }
  .toggle-chip input { display: none; }
  .toggle-chip.on { background: color-mix(in srgb, var(--accent) 20%, #141924); border-color: var(--accent-ui); color: var(--accent-ui); }
  .runner-box { display: flex; flex-direction: column; gap: 6px; font-size: 0.78rem; font-weight: 600; color: #94a3b8; }
  .runner-box select { -webkit-appearance: none; appearance: none; background-color: #141924; color: var(--accent-ui); border: 1px solid color-mix(in srgb, var(--accent) 45%, #263042); padding: 9px 34px 9px 12px; border-radius: 8px; font-size: 0.85rem; font-weight: 700; outline: none; cursor: pointer; background-image: linear-gradient(45deg, transparent 50%, var(--accent-ui) 50%), linear-gradient(135deg, var(--accent-ui) 50%, transparent 50%); background-position: calc(100% - 16px) 50%, calc(100% - 11px) 50%; background-size: 5px 5px, 5px 5px; background-repeat: no-repeat; }
  .runner-box select option { background-color: #141924; color: #f8fafc; }
  .steam-ach-card { background: #090c12; border: 1px solid #1e2636; border-radius: 12px; padding: 12px 14px; display: flex; flex-direction: column; gap: 9px; }
  .ach-top-lbl { font-size: 0.68rem; font-weight: 800; letter-spacing: 0.08em; color: #64748b; }
  .ach-sub-lbl { font-size: 0.82rem; color: #cbd5e1; }
  .ach-sub-lbl strong { color: #f8fafc; }
  .ach-spotlight { display: flex; align-items: center; gap: 10px; background: #0e131d; border: 1px solid #1c2434; border-radius: 8px; padding: 8px; min-height: 46px; }
  .ach-spotlight img { width: 44px; height: 44px; border-radius: 6px; flex-shrink: 0; border: 1px solid rgba(255,255,255,0.15); }
  .ach-spotlight img.locked-img { filter: grayscale(100%) brightness(0.65); }
  .ach-spot-txt { display: flex; flex-direction: column; min-width: 0; gap: 2px; }
  .ach-spot-txt strong { font-size: 0.8rem; color: #f8fafc; }
  .ach-spot-txt span { font-size: 0.72rem; color: #94a3b8; line-height: 1.35; }
  .ach-locked-lbl { font-size: 0.74rem; color: #94a3b8; margin-top: 2px; }
  .ach-icon-grid { display: flex; gap: 6px; flex-wrap: wrap; }
  .ach-tile { width: 40px; height: 40px; padding: 0; border-radius: 6px; overflow: hidden; background: #141924; border: 1.5px solid transparent; cursor: pointer; }
  .ach-tile.unlocked { border-color: color-mix(in srgb, var(--accent) 45%, rgba(255,255,255,0.15)); }
  .ach-tile.locked img { filter: grayscale(100%) brightness(0.55); }
  .ach-tile.active { border-color: var(--accent-ui); transform: scale(1.06); }
  .ach-tile img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .ach-more-tile { width: 40px; height: 40px; border-radius: 6px; background: #171e2c; border: 1px solid #283347; color: #e2e8f0; font-size: 0.78rem; font-weight: 800; cursor: pointer; }
  .ach-view-all { align-self: flex-end; background: transparent; border: none; color: #94a3b8; font-size: 0.75rem; font-weight: 600; cursor: pointer; padding: 2px 0; }
  .ach-full-list { max-height: 62vh; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; }
  .ach-full-row { display: flex; align-items: center; gap: 12px; background: #0e131d; border: 1px solid #1b2230; padding: 8px 10px; border-radius: 9px; opacity: 0.55; }
  .ach-full-row.unlocked { opacity: 1; border-color: color-mix(in srgb, var(--accent) 35%, transparent); }
  .ach-full-row img { width: 42px; height: 42px; border-radius: 6px; flex-shrink: 0; }
  .rarity-pill { font-family: monospace; font-size: 0.72rem; font-weight: 700; color: var(--accent-ui); background: #141a26; border: 1px solid #232d40; padding: 3px 8px; border-radius: 6px; flex-shrink: 0; }
  .drawer-actions { margin-top: auto; display: flex; flex-direction: column; gap: 10px; padding-top: 10px; }
  .big-btn { width: 100%; padding: 13px; font-size: 0.95rem; letter-spacing: 0.06em; }
  .btn-danger { width: 100%; background: rgba(220,38,38,0.14); border: 1px solid rgba(220,38,38,0.35); color: #f87171; padding: 9px; border-radius: 8px; font-weight: 700; cursor: pointer; }
  .modal-backdrop { position: fixed; inset: 0; background: rgba(4, 6, 10, 0.82); z-index: 60; display: grid; place-items: center; cursor: default; }
  .modal, .dl-modal { width: min(460px, 92vw); background: #10141d; border: 1px solid rgba(255,255,255,0.14); border-radius: 16px; padding: 24px; display: flex; flex-direction: column; gap: 14px; }
  .dl-modal { width: min(760px, 92vw); max-height: 85vh; overflow-y: auto; }
  .dl-modal-head, .modal-top { display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap; }
  .modal h2, .dl-modal-head h2 { margin: 0; font-size: 1.15rem; color: #f8fafc; }
  .modal .sub { margin: 0; font-size: 0.82rem; color: #94a3b8; line-height: 1.45; }
  .modal label { display: flex; flex-direction: column; gap: 6px; font-size: 0.8rem; font-weight: 600; color: #cbd5e1; }
  .label-row { display: flex; justify-content: space-between; align-items: center; }
  .link-btn { background: color-mix(in srgb, var(--accent) 22%, #141924); border: 1px solid rgba(255,255,255,0.16); color: var(--accent-ui); font-size: 0.72rem; font-weight: 600; padding: 3px 8px; border-radius: 6px; cursor: pointer; }
  .field { width: 100%; box-sizing: border-box; background: #090c12; border: 1px solid #252d3d; border-radius: 8px; padding: 10px 12px; color: #fff; font-size: 0.9rem; }
  .epic-row { display: flex; gap: 8px; }
  .modal-actions { display: flex; justify-content: flex-end; gap: 10px; margin-top: 6px; }
  .btn-ghost { background: transparent; border: 1px solid #262f40; color: #94a3b8; padding: 8px 14px; border-radius: 8px; cursor: pointer; font-weight: 600; }
  .btn-primary { background: var(--accent); border: 1px solid rgba(255,255,255,0.2); color: var(--accent-fg); padding: 8px 16px; border-radius: 8px; cursor: pointer; font-weight: 800; }
  .settings-tabs { display: flex; gap: 4px; background: #090c12; padding: 4px; border-radius: 10px; border: 1px solid #1e2636; }
  .settings-tabs button { background: transparent; border: none; color: #94a3b8; padding: 6px 11px; border-radius: 7px; font-size: 0.76rem; font-weight: 700; cursor: pointer; }
  .settings-tabs button.active { background: var(--accent); color: var(--accent-fg); }
  .tab-page { display: flex; flex-direction: column; gap: 12px; min-height: 250px; }
  .preset-row { display: flex; gap: 10px; align-items: center; }
  .preset-dot { width: 26px; height: 26px; border-radius: 50%; border: 2px solid transparent; cursor: pointer; padding: 0; }
  .preset-dot.chosen { border-color: #fff; transform: scale(1.12); }
  .sys-row { display: flex; justify-content: space-between; align-items: center; font-size: 0.82rem; color: #cbd5e1; padding: 4px 0; border-bottom: 1px solid #161d2b; }
  .sys-row strong { color: #ef4444; font-size: 0.76rem; }
  .sys-row strong.ok { color: #22c55e; }
  .qr-msg { font-size: 0.75rem; color: var(--accent-ui); font-weight: 600; }
  .qr-box { background: #fff; color: #000; font-family: monospace; font-size: 5px; line-height: 5px; padding: 8px; border-radius: 8px; overflow-x: auto; margin: 0; align-self: center; }
  .theme-box { background: #090c12; border: 1px solid #1e2636; border-radius: 12px; padding: 12px; display: flex; flex-direction: column; gap: 12px; }
  .picker-stage { display: flex; height: 128px; border-radius: 10px; overflow: hidden; border: 1px solid rgba(255,255,255,0.1); }
  .preview-block { width: 36%; height: 100%; flex-shrink: 0; }
  .sv-pad { position: relative; flex: 1; height: 100%; cursor: crosshair; touch-action: none; }
  .sv-white { position: absolute; inset: 0; background: linear-gradient(to right, #fff, transparent); }
  .sv-black { position: absolute; inset: 0; background: linear-gradient(to top, #000, transparent); }
  .picker-ring { position: absolute; width: 14px; height: 14px; border: 2.5px solid #fff; border-radius: 50%; transform: translate(-50%, -50%); pointer-events: none; }
  .hue-bar { position: relative; height: 12px; border-radius: 99px; background: linear-gradient(to right, #f00 0%, #ff0 17%, #0f0 33%, #0ff 50%, #00f 67%, #f0f 83%, #f00 100%); cursor: pointer; touch-action: none; }
  .hue-ring { position: absolute; top: 50%; width: 16px; height: 16px; border: 2.5px solid #fff; border-radius: 50%; transform: translate(-50%, -50%); background: rgba(0,0,0,0.25); pointer-events: none; }
  .readout-row { display: flex; gap: 8px; }
  .readout-box { flex: 1; background: #0e121b; border: 1px solid #222a3a; border-radius: 8px; padding: 6px 10px; display: flex; flex-direction: column; align-items: center; gap: 2px; }
  .readout-box span { font-size: 0.65rem; font-weight: 700; color: #64748b; letter-spacing: 0.08em; }
  .readout-box input { width: 100%; text-align: center; font-family: monospace; font-size: 0.8rem; font-weight: 700; color: #f8fafc; background: transparent; border: none; outline: none; }
  .active-dl-banner { position: relative; border-radius: 12px; overflow: hidden; background: #141924; border: 1px solid rgba(255,255,255,0.1); min-height: 150px; display: flex; flex-direction: column; justify-content: flex-end; }
  .banner-bg { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0.55; }
  .banner-overlay { position: absolute; inset: 0; background: linear-gradient(to right, rgba(10,13,20,0.92) 25%, rgba(10,13,20,0.45) 100%); }
  .banner-content { position: relative; z-index: 2; padding: 18px 20px; display: flex; justify-content: space-between; align-items: flex-end; gap: 14px; }
  .banner-left h3 { margin: 6px 0 4px; font-size: 1.4rem; color: #fff; }
  .banner-sub { font-size: 0.8rem; color: var(--accent-ui); font-weight: 600; }
  .banner-right { display: flex; align-items: center; gap: 8px; }
  .big-pct { font-size: 1.15rem; font-weight: 800; color: #f8fafc; margin-right: 6px; }
  .banner-progress { position: relative; z-index: 2; width: 100%; height: 6px; background: rgba(255,255,255,0.12); }
  .graph-box { background: #090c12; border: 1px solid #1c2434; border-radius: 12px; padding: 14px 16px; display: flex; align-items: flex-end; gap: 18px; height: 95px; }
  .graph-stats { display: flex; flex-direction: column; gap: 10px; min-width: 120px; }
  .graph-stats div { display: flex; flex-direction: column; }
  .graph-stats span { font-size: 0.65rem; font-weight: 700; color: #64748b; letter-spacing: 0.08em; }
  .graph-stats strong { font-size: 0.9rem; color: var(--accent-ui); font-family: monospace; }
  .bars { flex: 1; height: 100%; display: flex; align-items: flex-end; gap: 3px; }
  .bar-col { flex: 1; background: var(--accent); border-radius: 2px 2px 0 0; opacity: 0.85; transition: height 0.25s ease; }
  .empty-dl { padding: 28px; text-align: center; color: #64748b; font-size: 0.88rem; background: #090c12; border-radius: 12px; border: 1px dashed #1e2636; }
  .comp-sec { display: flex; flex-direction: column; gap: 8px; }
  .comp-sec h4 { margin: 4px 0; font-size: 0.9rem; color: #cbd5e1; display: flex; align-items: center; gap: 8px; }
  .comp-row { display: flex; align-items: center; gap: 12px; background: #101520; border: 1px solid #1e2636; padding: 8px 12px; border-radius: 10px; }
  .comp-row img { width: 64px; height: 36px; object-fit: cover; border-radius: 6px; }
  .comp-info { display: flex; flex-direction: column; }
  .comp-info strong { font-size: 0.85rem; color: #f8fafc; }
  .comp-info span { font-size: 0.72rem; color: #64748b; }
</style>

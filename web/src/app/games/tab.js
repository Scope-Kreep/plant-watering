// The tab: a pull-out drawer on the right edge of every game page. Players
// who can't finish their sips put the rest on the tab and drink it down later.
// It draws itself in a shadow root, so it looks the same on every page and
// neither the page's styles nor its own leak across.
(function () {
  if (document.getElementById("plant-tab")) return;

  const MAX_SIPS = 999;
  const host = document.createElement("div");
  host.id = "plant-tab";
  const root = host.attachShadow({ mode: "open" });

  root.innerHTML = `
<style>
  :host { all: initial; }
  * { box-sizing: border-box; }
  [hidden] { display: none !important; }
  .handle {
    position: fixed; right: 0; top: 50%; transform: translateY(-50%); z-index: 45;
    display: flex; flex-direction: column; align-items: center; gap: 6px;
    padding: 12px 6px 12px 8px; border-radius: 10px 0 0 10px; cursor: pointer;
    background: #153426; color: #d9aa4c; border: 1px solid #d9aa4c; border-right: 0;
    box-shadow: -4px 6px 18px rgba(0,0,0,.4);
    font: 700 13px/1 "Barlow Condensed", "Arial Narrow", sans-serif; letter-spacing: .16em; text-transform: uppercase;
  }
  .handle:hover { filter: brightness(1.1); }
  .handle:focus-visible { outline: 2px solid #f5f1e6; outline-offset: 2px; }
  .handle .word { writing-mode: vertical-rl; transform: rotate(180deg); }
  .handle .badge {
    min-width: 22px; padding: 3px 5px; border-radius: 999px; text-align: center;
    background: #c9433a; color: #f3ecd9; letter-spacing: 0; font-size: 12px;
  }
  .backdrop {
    position: fixed; inset: 0; z-index: 50; background: rgba(8, 20, 14, .72);
    opacity: 0; transition: opacity .2s ease;
  }
  .drawer {
    position: fixed; top: 0; right: 0; bottom: 0; z-index: 51;
    width: min(400px, 100vw - 24px); overflow-y: auto; overscroll-behavior: contain;
    padding: max(18px, env(safe-area-inset-top)) 18px max(18px, env(safe-area-inset-bottom));
    display: flex; flex-direction: column; gap: 16px;
    background: #f3ecd9; color: #1c1a17; border-left: 6px solid #c9433a;
    box-shadow: -20px 0 50px rgba(0,0,0,.5);
    font: 15px/1.45 "Barlow", system-ui, sans-serif;
    transform: translateX(100%); transition: transform .25s cubic-bezier(.3,.7,.3,1);
  }
  .open .backdrop { opacity: 1; }
  .open .drawer { transform: none; }
  .top { display: flex; justify-content: space-between; align-items: center; gap: 12px; border-bottom: 2px dashed #d9cfb3; padding-bottom: 10px; }
  h2 { margin: 0; font: 400 28px/1.1 "Rye", Georgia, serif; color: #c9433a; }
  h3 { margin: 0 0 8px; font: 600 13px "Barlow Condensed", "Arial Narrow", sans-serif; letter-spacing: .14em; text-transform: uppercase; color: #6c6452; }
  p { margin: 0; }
  .hint { font-size: 14px; color: #4f4a3e; }
  button {
    font: 600 15px/1 "Barlow Condensed", "Arial Narrow", sans-serif; letter-spacing: .06em; text-transform: uppercase;
    padding: 10px 14px; border-radius: 8px; cursor: pointer;
    background: #fff8e6; color: #1c1a17; border: 1px solid #d9cfb3;
  }
  button:hover { filter: brightness(.97); }
  button:disabled { opacity: .4; cursor: default; filter: none; }
  button:focus-visible, select:focus-visible, input:focus-visible { outline: 2px solid #c9433a; outline-offset: 1px; }
  .close { padding: 6px 12px; font-size: 22px; line-height: 1; text-transform: none; }
  .primary { background: #c9433a; border-color: #c9433a; color: #f3ecd9; }
  .add { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; gap: 8px; align-items: center; }
  select, input {
    min-width: 0; height: 40px; padding: 0 8px; border-radius: 8px;
    border: 1px solid #d9cfb3; background: #fff8e6; color: #1c1a17;
    font: 500 15px "Barlow", system-ui, sans-serif;
    color-scheme: light;
  }
  option { background: #fff8e6; color: #1c1a17; }
  input { width: 64px; text-align: center; font: 700 17px "Barlow Condensed", "Arial Narrow", sans-serif; font-variant-numeric: tabular-nums; }
  .err { min-height: 1.2em; font-size: 14px; color: #c9433a; }
  .list { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  .list li {
    display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 8px 10px; align-items: center;
    padding: 10px; border: 1px solid #d9cfb3; border-radius: 8px; background: #fff8e6;
  }
  .name { font-weight: 600; overflow-wrap: anywhere; }
  .owed { font: 700 24px/1 "Barlow Condensed", "Arial Narrow", sans-serif; font-variant-numeric: tabular-nums; color: #c9433a; text-align: right; }
  .owed small { font: 500 12px "Barlow Condensed", "Arial Narrow", sans-serif; letter-spacing: .1em; text-transform: uppercase; color: #6c6452; margin-left: 4px; }
  .acts { grid-column: 1 / -1; display: flex; gap: 6px; flex-wrap: wrap; }
  .acts button { flex: 1 1 0; padding: 9px 8px; }
  .empty { font-size: 14px; color: #6c6452; padding: 10px; border: 1px dashed #d9cfb3; border-radius: 8px; }
  .total { margin-top: auto; padding-top: 10px; border-top: 2px dashed #d9cfb3; font-size: 14px; color: #4f4a3e; }
  @media (prefers-reduced-motion: reduce) { .backdrop, .drawer { transition: none; } }
</style>
<button type="button" class="handle" id="handle" aria-haspopup="dialog" aria-expanded="false">
  <span class="word">Tab</span><span class="badge" id="badge" hidden></span>
</button>
<div id="layer" hidden>
  <div class="backdrop" id="backdrop"></div>
  <section class="drawer" role="dialog" aria-modal="true" aria-labelledby="title">
    <div class="top">
      <h2 id="title">The tab</h2>
      <button type="button" class="close" id="close" aria-label="Close the tab">×</button>
    </div>
    <p class="hint">Can't finish your sips? Put the rest on the tab and drink them down later.</p>
    <div>
      <h3>Put on the tab</h3>
      <form class="add" id="add" novalidate>
        <select id="who" aria-label="Player"></select>
        <input type="number" id="sips" min="1" max="${MAX_SIPS}" step="1" value="1" inputmode="numeric" aria-label="Sips">
        <button type="submit" class="primary">Add</button>
      </form>
    </div>
    <p class="err" id="err" role="alert"></p>
    <div>
      <h3>Owed</h3>
      <ul class="list" id="list"></ul>
    </div>
    <p class="total" id="total"></p>
  </section>
</div>`;

  const $ = (id) => root.getElementById(id);
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  let lines = [];      // [{ id, name, owed }] for every active player
  let loaded = false;
  let busy = false;
  let lastFocus = null;

  async function api(method, body) {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 8000);
    try {
      const res = await fetch("/api/tab", {
        method,
        headers: body ? { "Content-Type": "application/json" } : {},
        body: body ? JSON.stringify(body) : undefined,
        signal: ctrl.signal,
      });
      const data = await res.json().catch(() => null);
      if (!res.ok) throw new Error((data && data.error) || `Server error ${res.status}`);
      return data;
    } finally {
      clearTimeout(timer);
    }
  }

  async function load() {
    try {
      lines = await api("GET");
      loaded = true;
      $("err").textContent = "";
    } catch (e) {
      loaded = false;
      $("err").textContent = "The server can't be reached, so the tab can't be shown right now.";
    }
    render();
  }

  function render() {
    const owing = lines.filter((l) => l.owed > 0);
    const total = owing.reduce((s, l) => s + l.owed, 0);
    const badge = $("badge");
    badge.hidden = !total;
    badge.textContent = total;
    $("handle").setAttribute("aria-label", total ? `Open the tab, ${total} sips owed` : "Open the tab");

    const who = $("who"), picked = who.value;
    who.innerHTML = `<option value="" disabled ${picked ? "" : "selected"}>Choose a player…</option>` +
      [...lines].sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()))
        .map((l) => `<option value="${l.id}" ${String(l.id) === picked ? "selected" : ""}>${esc(l.name)}</option>`).join("");
    $("add").querySelector("button").disabled = busy || !loaded;

    $("list").innerHTML = !loaded ? "" : owing.length
      ? owing.map((l) => `
        <li>
          <span class="name">${esc(l.name)}</span>
          <span class="owed">${l.owed}<small>${l.owed === 1 ? "sip" : "sips"}</small></span>
          <div class="acts">
            <button type="button" data-drink="1" data-id="${l.id}" ${busy ? "disabled" : ""} aria-label="${esc(l.name)} drank 1">Drank 1</button>
            <button type="button" data-drink="5" data-id="${l.id}" ${busy || l.owed < 5 ? "disabled" : ""} aria-label="${esc(l.name)} drank 5">Drank 5</button>
            <button type="button" data-drink="${l.owed}" data-id="${l.id}" ${busy ? "disabled" : ""} aria-label="${esc(l.name)} drank all ${l.owed}">Drank all</button>
          </div>
        </li>`).join("")
      : `<li class="empty">Nobody owes anything.</li>`;
    $("total").textContent = loaded ? `${total} ${total === 1 ? "sip" : "sips"} on the tab in total.` : "";
  }

  async function change(id, kind, sips) {
    if (busy) return;
    busy = true;
    render();
    try {
      const r = await api("POST", { player_id: id, kind, sips });
      const line = lines.find((l) => l.id === id);
      if (line) line.owed = r.owed;
      $("err").textContent = "";
      return true;
    } catch (e) {
      $("err").textContent = e.name === "AbortError" || e instanceof TypeError ? "Couldn't reach the server. Try again." : e.message;
      return false;
    } finally {
      busy = false;
      render();
    }
  }

  $("add").addEventListener("submit", async (e) => {
    e.preventDefault();
    const id = Number($("who").value);
    const sips = Math.floor(Number($("sips").value));
    if (!id) { $("err").textContent = "Choose a player."; return; }
    if (!(sips >= 1 && sips <= MAX_SIPS)) { $("err").textContent = `Sips must be between 1 and ${MAX_SIPS}.`; return; }
    if (await change(id, "add", sips)) $("sips").value = 1;
  });
  $("list").addEventListener("click", (e) => {
    const b = e.target.closest("button[data-drink]");
    if (b && !b.disabled) change(Number(b.dataset.id), "drink", Number(b.dataset.drink));
  });

  function open() {
    lastFocus = document.activeElement;
    $("layer").hidden = false;
    $("handle").setAttribute("aria-expanded", "true");
    document.documentElement.style.overflow = "hidden";
    requestAnimationFrame(() => requestAnimationFrame(() => $("layer").classList.add("open")));
    $("close").focus();
    load();
  }
  function close() {
    $("layer").classList.remove("open");
    $("handle").setAttribute("aria-expanded", "false");
    document.documentElement.style.overflow = "";
    const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
    setTimeout(() => { $("layer").hidden = true; }, reduce ? 0 : 250);
    if (lastFocus && lastFocus.focus) lastFocus.focus();
  }
  $("handle").addEventListener("click", open);
  $("close").addEventListener("click", close);
  $("backdrop").addEventListener("click", close);
  root.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !$("layer").hidden) { e.stopPropagation(); close(); }
  });
  // Keep the badge fresh when someone comes back to the page.
  document.addEventListener("visibilitychange", () => { if (!document.hidden && $("layer").hidden) load(); });

  document.body.appendChild(host);
  load();
})();

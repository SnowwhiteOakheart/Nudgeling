const $ = selector => document.querySelector(selector);
const language = document.documentElement.lang;
const german = language === "de";

const theme = $("#theme");
function setTheme(dark) {
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  theme.setAttribute("aria-pressed", String(dark));
}
let dark = matchMedia("(prefers-color-scheme: dark)").matches;
try {
  const choice = localStorage.getItem("nudgeling-theme");
  if (choice) dark = choice === "dark";
} catch { /* Storage is optional. */ }
setTheme(dark);
theme.hidden = false;
theme.onclick = () => {
  setTheme(document.documentElement.dataset.theme !== "dark");
  try {
    localStorage.setItem("nudgeling-theme", document.documentElement.dataset.theme);
  } catch { /* Keep the choice for this page only. */ }
};

// Drag the window by its title bar: whoever sits on it rides along.
const pane = document.querySelector(".stage .win");
const bar = pane?.querySelector(".bar");
if (bar) {
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let from = null;
  const clamp = (value, most) => Math.max(-most, Math.min(most, value));
  bar.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    from = { x: event.clientX, y: event.clientY };
    bar.setPointerCapture(event.pointerId);
    pane.style.transition = "none";
  });
  bar.addEventListener("pointermove", (event) => {
    if (!from) return;
    const x = clamp(event.clientX - from.x, 160);
    const y = clamp(event.clientY - from.y, 90);
    pane.style.transform = `translate(${x}px, ${y}px)`;
  });
  const drop = () => {
    if (!from) return;
    from = null;
    pane.style.transition = calm ? "none" : "transform 0.9s cubic-bezier(0.3, 1.3, 0.5, 1)";
    pane.style.transform = "";
  };
  bar.addEventListener("pointerup", drop);
  bar.addEventListener("pointercancel", drop);
}

const video = $("video");
const start = $(".start");
video.controls = false;
start.hidden = false;
function playDemo() {
  start.hidden = true;
  video.controls = true;
  video.focus({ preventScroll: true });
  video.play().catch(() => { video.controls = true; });
}
start.onclick = playDemo;
$(".watch").onclick = event => {
  event.preventDefault();
  video.scrollIntoView({ block: "center" });
  playDemo();
};
video.onended = () => {
  video.controls = false;
  start.hidden = false;
};

// With scripting disabled the clips remain a complete, readable list.
const filters = [...document.querySelectorAll("[data-filter]")];
const clips = [...document.querySelectorAll("[data-group]")];
const pager = $(".pager");
$(".filters").hidden = false;
let group, index;
function showClip(offset) {
  index = (offset + group.length) % group.length;
  for (const clip of clips) clip.hidden = clip !== group[index];
  pager.hidden = group.length === 1;
  pager.querySelector("output").textContent = (index + 1) + " / " + group.length;
}
function choose(filter, first = 0) {
  filters.forEach(button => button.setAttribute("aria-pressed", String(button === filter)));
  group = clips.filter(clip => clip.dataset.group === filter.dataset.filter);
  showClip(first);
}
filters.forEach(button => button.onclick = () => choose(button));
pager.firstElementChild.onclick = () => showClip(index - 1);
pager.lastElementChild.onclick = () => showClip(index + 1);
function galleryLink() {
  if (location.hash === "#wardrobe") {
    choose(filters[4], 3);
    $("#windows").scrollIntoView();
  } else if (location.hash === "#together") {
    choose(filters[1]);
  } else if (location.hash === "#windows" || !group) choose(filters[0]);
}
window.addEventListener("hashchange", galleryLink);
$('a[href="#together"]').onclick = () => choose(filters[1]);
$('a[href="#windows"]').onclick = () => choose(filters[0]);
galleryLink();

const cast = [...document.querySelectorAll(".cast button")];
const speech = $(".speech");
const listen = speech.querySelector("button");
const synth = window.speechSynthesis;
let selected, utterance;
function stopVoice() {
  if (utterance) synth.cancel();
  utterance = null;
  listen.setAttribute("aria-pressed", "false");
}
function greet(button) {
  stopVoice();
  selected = button;
  cast.forEach(item => item.setAttribute("aria-pressed", String(item === button)));
  speech.querySelector("p").textContent = button.innerText + " — “" + button.dataset.quote + "”";
}
speech.hidden = false;
greet(cast[2]);
cast.forEach(button => button.onclick = () => greet(button));
if (synth) {
  const voices = () => synth.getVoices().filter(v => v.localService && v.lang.toLowerCase().startsWith(language));
  const refresh = () => { listen.hidden = !voices().length; };
  refresh();
  synth.addEventListener("voiceschanged", refresh);
  listen.onclick = () => {
    if (utterance) return stopVoice();
    const local = voices();
    if (!local.length) return;
    const line = new SpeechSynthesisUtterance(selected.dataset.quote);
    line.voice = local[cast.indexOf(selected) % local.length];
    line.lang = line.voice.lang;
    line.pitch = [1.1, 1, 1.2, 0.95, 0.85][cast.indexOf(selected)];
    line.onend = line.onerror = () => {
      if (utterance === line) {
        utterance = null;
        listen.setAttribute("aria-pressed", "false");
      }
    };
    utterance = line;
    listen.setAttribute("aria-pressed", "true");
    synth.speak(line);
  };
  window.addEventListener("pagehide", stopVoice);
}

// Keep the permanent download link usable even if the public API is unavailable.
async function releaseInfo() {
  try {
    const response = await fetch("https://api.github.com/repos/SnowwhiteOakheart/Nudgeling/releases/latest", {
      credentials: "omit", referrerPolicy: "no-referrer"
    });
    if (!response.ok) return;
    const release = await response.json();
    const asset = release.assets.find(file => file.name === "Nudgeling-Setup.exe");
    if (!asset || !release.published_at || !release.tag_name) return;
    const date = new Intl.DateTimeFormat(language, { dateStyle: "medium" }).format(new Date(release.published_at));
    $("#release").textContent = [german ? "Kostenlos für Windows" : "Free for Windows",
      release.tag_name, date, Math.round(asset.size / 1000000) + " MB"].join(" · ");
  } catch { /* Static size estimate remains visible offline. */ }
}
const observer = new IntersectionObserver(entries => {
  if (entries.some(entry => entry.isIntersecting)) {
    observer.disconnect();
    releaseInfo();
  }
}, { rootMargin: "400px" });
observer.observe($("#get"));

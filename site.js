// Site de Prisme. Sans ce fichier, la page reste entière et lisible : il ajoute la lumière, le mouvement et la recherche.
const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
const calme = matchMedia("(prefers-reduced-motion: reduce)"), etroit = matchMedia("(max-width: 760px)");

// ---------- liens : tout vient de LINKS, en haut de index.html ----------
for (const a of $$("[data-link]")) {
  if (LINKS[a.dataset.link]) a.href = LINKS[a.dataset.link];
  else { a.classList.add("soon"); a.textContent = "Coming soon"; }
}
if (LINKS.repo) {
  for (const a of $$("[data-repo]")) a.href = LINKS.repo + a.dataset.repo;
  $("#project").hidden = false;
}

for (const a of $$("#menu a")) a.addEventListener("click", () => { if (a.closest(":popover-open")) $("#menu").hidePopover(); });

// La première scène reste collée sous les suivantes : au clavier, on y remonte pour voir le bouton choisi.
$(".hero").addEventListener("focusin", (e) => { if (scrollY > innerHeight / 2 && getComputedStyle(e.currentTarget).position === "sticky") setTimeout(() => scrollTo({ top: 0 }), 50); });

// ---------- images animées : chargées et jouées seulement quand on les voit ----------
const boucles = $$("video[data-loop]"), part = new Map(), bouton = $("#motion");
const garde = { lit: () => { try { return localStorage.getItem("still"); } catch { return null; } }, met: (v) => { try { localStorage.setItem("still", v); } catch { /* navigation privée */ } } };
let fige = calme.matches || garde.lit() === "1", eteint = false;
const fichier = (v) => /^d\d/.test(v.dataset.loop) ? v.dataset.loop : v.dataset.loop + (etroit.matches ? "-p" : "-l");
function joue() {
  // Dans les scènes empilées, seule celle du dessus joue.
  const scene = boucles.filter((v) => v.closest(".stack") && part.get(v) > 0.35).pop();
  for (const v of boucles) {
    const veut = !fige && !document.hidden && (v.closest(".stack") ? v === scene : part.get(v) > 0.05) && !(eteint && v.dataset.loop === "desk");
    if (!veut) { v.pause(); continue; }
    const src = `media/${fichier(v)}.mp4`;
    if (v.getAttribute("src") !== src) { v.src = src; v.addEventListener("playing", () => v.classList.add("on"), { once: true }); }
    v.play().catch(() => {});   // lecture refusée (économie d'énergie) : l'image fixe reste
  }
}
const oeil = new IntersectionObserver((es) => { es.forEach((e) => part.set(e.target, e.intersectionRatio)); joue(); }, { threshold: [0, 0.06, 0.2, 0.36, 0.6] });
boucles.forEach((v) => oeil.observe(v));
etroit.addEventListener("change", joue);
document.addEventListener("visibilitychange", joue);
function montre() {
  bouton.setAttribute("aria-pressed", fige);
  bouton.ariaLabel = bouton.title = fige ? "Play the moving pictures" : "Pause the moving pictures";
}
bouton.onclick = () => { fige = !fige; garde.met(fige ? "1" : "0"); montre(); joue(); };
montre();

// ---------- la pièce : Sync, Pause et luminosité ----------
const bureau = $("#desk"), sync = $("#sync"), niveau = $("#level");
function lumiere(oui) {
  bureau.classList.toggle("lit", oui);
  eteint = !oui;
  sync.textContent = oui ? "Pause" : "Sync";
  $("#state").textContent = oui ? "Lights on" : "Lights off";
  joue();
}
function remplit(e) { e.style.setProperty("--p", `${(e.value - e.min) / (e.max - e.min) * 100}%`); }
niveau.oninput = () => {
  remplit(niveau);
  $("#level-out").textContent = `${niveau.value} %`;
  bureau.style.setProperty("--nuit-a", 1 - niveau.value / 100);
  if (eteint && niveau.value > 0) lumiere(true);
};
sync.onclick = () => lumiere(eteint);
niveau.oninput();
// À l'arrivée, la pièce est éteinte, puis Sync se presse tout seul.
lumiere(false);
const nuit = $(".off img");
Promise.race([Promise.all([nuit.decode(), $(".desk > picture img").decode(), document.fonts.ready]), new Promise((r) => setTimeout(r, 2500))]).catch(() => {}).then(() => {
  setTimeout(() => {
    if (!eteint) return;
    sync.classList.add("press");
    setTimeout(() => { sync.classList.remove("press"); if (eteint) lumiere(true); }, calme.matches ? 0 : 160);
  }, calme.matches ? 0 : 650);
});

// ---------- papier : chaque morceau se pose quand on arrive dessus ----------
if (!calme.matches) {
  const pose = new IntersectionObserver((es) => es.forEach((e) => {
    if (!e.isIntersecting) return;
    e.target.classList.replace("wait", "seen");
    pose.unobserve(e.target);
  }), { rootMargin: "0px 0px -8% 0px" });
  for (const e of $$(".tape, .sticker, .apps li, .card dl > div")) {
    e.style.setProperty("--i", [...e.parentElement.children].indexOf(e));
    e.classList.add("wait");
    pose.observe(e);
  }
}

// ---------- appareils ----------
const cherche = $("#find"), dit = $("#found"), liste = $("#models"), accueil = dit.textContent;
cherche.oninput = () => {
  const mots = cherche.value.toLowerCase().split(/\s+/).filter(Boolean);
  liste.textContent = "";
  if (!mots.length) { dit.textContent = accueil; return; }
  const oui = DEVICES.filter((d) => mots.every((m) => `${d[0]} ${d[1]}`.toLowerCase().includes(m)));
  dit.textContent = oui.length ? `${oui.length} ${oui.length > 1 ? "models match" : "model matches"}${oui.length > 6 ? ". Here are the first six." : "."}` : "Not on the list yet, and more devices are in development. You can already try every effect in the preview.";
  for (const [nom, genre] of oui.slice(0, 6)) {
    const li = document.createElement("li"), b = document.createElement("b"), s = document.createElement("span");
    b.textContent = nom;
    s.textContent = genre;
    li.append(b, s);
    liste.append(li);
  }
};

// ---------- Prisme Cooling : la courbe de la vidéo, à faire glisser ----------
const POINTS = [[30, 24], [45, 34], [60, 56], [70, 78], [80, 100]], temp = $("#temp");
const X = (t) => 110 + (t - 30) / 50 * 650, Y = (p) => 370 - p / 100 * 320;
const trace = "M" + POINTS.map(([t, p]) => `${X(t)} ${Y(p)}`).join("L");
$("#curve").innerHTML = `<path d="M110 370H770M110 34V370" stroke="#14120e" stroke-width="5" fill="none"/>${[25, 50, 75, 100].map((p) => `<path d="M110 ${Y(p)}H770" stroke="#14120e" stroke-width="2" opacity=".18"/>`).join("")}
<path d="${trace}V370H110Z" fill="#e8ab4a" opacity=".55"/><path d="${trace}" fill="none" stroke="#c4432a" stroke-width="13" stroke-linejoin="round" stroke-linecap="round"/>
${POINTS.map(([t, p]) => `<circle cx="${X(t)}" cy="${Y(p)}" r="12" fill="#f4f0e4" stroke="#c4432a" stroke-width="7"/>`).join("")}
<g id="ici"><path stroke="#14120e" stroke-width="4" stroke-dasharray="4 9" stroke-linecap="round"/><circle r="19" fill="#c4432a" stroke="#f4f0e4" stroke-width="5"/></g>
<text x="96" y="${Y(100) + 12}" text-anchor="end" fill="#14120e">100%</text><text x="110" y="418" text-anchor="middle" fill="#14120e">30</text><text x="${X(80)}" y="418" text-anchor="middle" fill="#14120e">80 °C</text>`;
temp.oninput = () => {
  const t = +temp.value, i = Math.min(3, POINTS.findLastIndex(([a]) => a <= t)), [a, p] = POINTS[i], [b, q] = POINTS[i + 1];
  const v = p + (q - p) * (t - a) / (b - a);
  remplit(temp);
  $("#ici path").setAttribute("d", `M${X(t)} 370V${Y(v)}`);
  $("#ici circle").setAttribute("cx", X(t));
  $("#ici circle").setAttribute("cy", Y(v));
  $("#temp-out").textContent = `${t} °C, fans at ${Math.round(v)} %`;
  $("#fan").playbackRate = $("#fan").defaultPlaybackRate = 0.35 + v / 100 * 1.3;   // le ventilateur suit la courbe
};
temp.oninput();

// ---------- écrans de l'application ----------
const rangee = $("#reel"), ecrans = $$("figure", rangee), avant = $("#prev"), apres = $("#next");
const pas = (n) => rangee.scrollBy({ left: n * (ecrans[1].offsetLeft - ecrans[0].offsetLeft), behavior: calme.matches ? "auto" : "smooth" });
avant.onclick = () => pas(-1);
apres.onclick = () => pas(1);
rangee.onkeydown = (e) => { const n = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (n) { e.preventDefault(); pas(n); } };
const bouts = () => { avant.disabled = rangee.scrollLeft < 8; apres.disabled = rangee.scrollLeft > rangee.scrollWidth - rangee.clientWidth - 8; };
rangee.addEventListener("scroll", bouts, { passive: true });
bouts();

// ---------- le film ----------
const film = $("#film"), bande = $("#film-video");
$("#film-open").onclick = () => { bande.src ||= bande.dataset.src; film.showModal(); bande.play().catch(() => {}); };
$("#film-close").onclick = () => film.close();
film.onclick = (e) => { if (e.target === film) film.close(); };
film.onclose = () => bande.pause();

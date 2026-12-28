const text = document.getElementById("text");
const replay = document.querySelector(".tools button");
const note = document.querySelector(".note");
const words = text.textContent.split(" ");
replay.hidden = false;
replay.addEventListener("click", () => {
  replay.disabled = true;
  text.style.display = "inline";
  text.parentElement.style.minHeight = text.parentElement.offsetHeight + "px";
  text.textContent = "";
  note.classList.add("playing");
  let i = 0;
  const timer = setInterval(() => {
    text.textContent = words.slice(0, ++i).join(" ");
    if (i === words.length) {
      clearInterval(timer);
      note.classList.remove("playing");
      replay.disabled = false;
      text.parentElement.style.minHeight = "";
    }
  }, 265);
});
fetch("https://api.github.com/repos/sma-abyar/voltip/releases/latest")
  .then((r) => (r.ok ? r.json() : null))
  .then((release) => {
    if (!release) return;
    for (const a of document.querySelectorAll("[data-asset]")) {
      const asset =
        release.assets.find((x) => x.name === a.dataset.asset) ||
        release.assets.find((x) => x.name.endsWith(a.dataset.asset));
      a.href = asset ? asset.browser_download_url : release.html_url;
    }
    const link = document.getElementById("release-link");
    if (link) {
      const icon = link.querySelector("svg");
      const version = (release.assets[0]?.name.match(/_(\d+\.\d+\.\d+)_/) || [])[1];
      link.href = release.html_url;
      link.textContent = (version ? version + " · " : "") + release.tag_name;
      if (icon) link.append(" ", icon);
    }
  })
  .catch(() => {});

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

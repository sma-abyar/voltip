const box = document.querySelector('input');
const rows = [...document.querySelectorAll('#scores tbody tr')];
const count = document.querySelector('[role=status]');
box.parentElement.hidden = false;
function normalize(s) {
  return s.toLowerCase().normalize('NFKD').replace(/\p{M}|\u200c/gu,'').replace(/ي/g,'ی').replace(/ك/g,'ک').trim();
}
box.addEventListener('input', () => {
  const q = normalize(box.value);
  let n = 0;
  for (const tr of rows) {
    tr.hidden = !normalize(tr.dataset.search).includes(q);
    if (!tr.hidden) n++;
  }
  count.textContent = n ? n.toLocaleString(document.documentElement.lang)+' '+count.dataset.unit : count.dataset.none;
  rows[0].closest('.scroll').scrollTop = 0;
});
const replay = document.querySelector('button');
const text = document.getElementById('text');
const words = text.textContent.split(' ');
replay.hidden = false;
replay.addEventListener('click', () => {
  replay.disabled = true;
  text.parentElement.style.minHeight = text.parentElement.offsetHeight+'px';
  const cursor = document.querySelector('.head');
  let i = 0;
  function show() {
    text.textContent = words.slice(0,++i).join(' ');
    if (i===words.length) {
      cursor.removeAttribute('transform');
      text.parentElement.style.minHeight = '';
      replay.disabled = false;
    } else {
      cursor.setAttribute('transform','translate('+(416*i/words.length-261)+',0)');
      setTimeout(show,260);
    }
  }
  show();
});

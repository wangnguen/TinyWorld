// Demo with files: a pet, a file to drag and the boxes that suit it, as in the app. Dropping the file in a box or
// clicking the box plays the job on the card in the taskbar; no real file is touched. The texts and pictures come from
// the app through scripts/prepare-website.mjs.
import { preload, Sprite } from './sprite.js';

/** Height of the taskbar in the scene, like `.files-demo__bar`. */
const BAR = 56;
/** Width of the scene (CSS px) at which the pet and the boxes have their full size. */
const FULL = 480;
const PET = 0.76;
const BOX = 108;

const BOX_SVG = `<svg viewBox="-4 0 108 112" preserveAspectRatio="none" aria-hidden="true">
  <g class="files-box__open"><path class="files-box__in" d="M8 22 22 8h56l14 14z"/><path class="files-box__flap" d="M6 22-2 4h24l10 18zM94 22l8-18H78L68 22z"/></g>
  <path class="files-box__front" d="M6 22h88v96H6z"/>
  <g class="files-box__lid"><path class="files-box__flap" d="M1 8h98v15H1z"/><path class="files-box__tape" d="M42 8h16v15H42z"/></g>
</svg>`;

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function element(className, html = '') {
  const el = document.createElement('div');
  el.className = className;
  el.innerHTML = html;
  return el;
}

/** Text is set as text, never as HTML. */
function labelled(className, text) {
  const el = document.createElement('span');
  el.className = className;
  el.textContent = text;
  return el;
}

export class FilesDemo {
  constructor(root, def, text) {
    this.text = text;
    this.stage = root.querySelector('[data-files-stage]');
    this.row = root.querySelector('[data-files-boxes]');
    this.file = root.querySelector('[data-files-file]');
    this.card = root.querySelector('[data-files-card]');
    this.chips = [...document.querySelectorAll('[data-file-chips] [data-file-kind]')];
    for (const chip of this.chips) chip.addEventListener('click', () => this.setKind(chip.dataset.fileKind));
    /** Goes up with every new scene, so that an older one still waiting stops. */
    this.turn = 0;
    this.busy = false;
    this.setUpDrag();
    this.setPet(def);
    this.setKind(this.chips[0].dataset.fileKind);
    new ResizeObserver(() => this.layout()).observe(this.stage);
    new IntersectionObserver(([entry]) => {
      this.visible = entry.isIntersecting;
      this.run();
    }).observe(this.stage);
  }

  /** The pet of the scene, which a click in the gallery changes. */
  setPet(def) {
    preload(def);
    this.sprite?.el.remove();
    this.def = def;
    this.sprite = null;
    this.layout();
  }

  layout() {
    const unit = Math.min(1, this.stage.clientWidth / FULL);
    if (!unit) return;
    if (!this.sprite || this.sprite.scale !== PET * unit) {
      this.sprite?.el.remove();
      this.sprite = new Sprite(this.def, PET * unit, 'demo-pet');
      this.sprite.play('idle', performance.now());
      this.stage.insertBefore(this.sprite.el, this.file);
    }
    const ground = this.stage.clientHeight - BAR + 1;
    // The pet stands at the right end and looks at the boxes.
    const { width } = this.sprite.body(0, ground, -1);
    const x = this.stage.clientWidth - 18 * unit - width / 2;
    const body = this.sprite.body(x, ground, -1);
    this.sprite.place(x, ground, -1);
    this.sprite.update(performance.now());
    this.stage.style.setProperty('--box-width', `${BOX * unit}px`);
    this.stage.style.setProperty('--box-height', `${body.height * 1.04}px`);
    this.stage.style.setProperty('--boxes-right', `${this.stage.clientWidth - body.x + 8 * unit}px`);
    this.stage.style.setProperty('--box-text', `${Math.max(10, 13 * unit)}px`);
  }

  setKind(kind) {
    this.kind = this.text.kinds[kind];
    for (const chip of this.chips) chip.setAttribute('aria-pressed', String(chip.dataset.fileKind === kind));
    this.show();
  }

  /** The file and its boxes, ready to be used. */
  async show() {
    const turn = ++this.turn;
    this.busy = false;
    this.card.classList.remove('files-card--on');
    this.boxes = this.kind.boxes.map((job) => {
      const box = document.createElement('button');
      box.type = 'button';
      box.className = 'files-box files-box--down';
      box.innerHTML = BOX_SVG;
      const face = element('files-box__face', job.icon);
      face.append(labelled('files-box__label', job.label));
      box.append(face);
      box.addEventListener('click', () => this.drop(box, job));
      return { box, job };
    });
    this.row.replaceChildren(...this.boxes.map(({ box }) => box));
    this.file.innerHTML = this.kind.icon;
    this.file.append(labelled('files-demo__name', this.kind.sample));
    this.file.classList.remove('files-demo__file--in');
    this.move(0, 0);
    await wait(60);
    for (const { box } of [...this.boxes].reverse()) {
      if (turn !== this.turn) return;
      box.classList.remove('files-box--down');
      await wait(70);
    }
  }

  /** The file goes into `box`, which closes and sinks, and the card tells how it goes. */
  async drop(box, job) {
    if (this.busy) return;
    this.busy = true;
    const turn = ++this.turn;
    const over = () => turn !== this.turn;
    this.aim(null);
    const to = box.getBoundingClientRect();
    const from = this.file.getBoundingClientRect();
    this.move(
      this.at.x + to.x + to.width / 2 - from.x - from.width / 2,
      this.at.y + to.y + to.height * 0.3 - from.y - from.height / 2,
    );
    this.file.classList.add('files-demo__file--in');
    for (const other of this.boxes) if (other.box !== box) other.box.classList.add('files-box--down');
    await wait(320);
    if (over()) return;
    box.classList.add('files-box--closed');
    await wait(420);
    if (over()) return;
    box.classList.add('files-box--down');
    this.tell(job.doing, null);
    await wait(1900);
    if (over()) return;
    this.tell(this.text.done, job.result);
    this.sprite.play('react', performance.now(), true);
    await wait(3600);
    if (!over()) this.show();
  }

  /** Without `result` the card shows a bar that fills up. */
  tell(title, result) {
    const words = element('files-card__words');
    words.append(labelled('files-card__title', title));
    if (result) words.append(labelled('files-card__result', result));
    else words.append(element('files-card__line', '<i></i>'));
    const picture = element(`files-card__icon${result ? ' files-card__icon--done' : ''}`, this.kind.icon);
    this.card.replaceChildren(picture, words);
    this.card.classList.add('files-card--on');
  }

  move(x, y) {
    this.at = { x, y };
    this.file.style.translate = `${x}px ${y}px`;
  }

  /** Lights up the box the file would go into. */
  aim(target) {
    for (const { box } of this.boxes) box.classList.toggle('files-box--aim', box === target);
  }

  setUpDrag() {
    const file = this.file;
    let start = null;
    const under = (event) => {
      const y = this.row.getBoundingClientRect().top;
      if (event.clientY < y - 24) return null;
      return this.boxes.find(({ box }) => {
        const { left, right } = box.getBoundingClientRect();
        return event.clientX >= left - 5 && event.clientX <= right + 5;
      });
    };
    file.addEventListener('pointerdown', (event) => {
      if (this.busy || event.button !== 0) return;
      event.preventDefault();
      start = { x: event.clientX, y: event.clientY };
      file.setPointerCapture(event.pointerId);
      file.classList.add('files-demo__file--held');
    });
    file.addEventListener('pointermove', (event) => {
      if (!start) return;
      this.move(event.clientX - start.x, event.clientY - start.y);
      this.aim(under(event)?.box ?? null);
    });
    const release = (event) => {
      if (!start) return;
      start = null;
      file.classList.remove('files-demo__file--held');
      const target = event.type === 'pointerup' ? under(event) : null;
      if (target) this.drop(target.box, target.job);
      else if (!this.busy) {
        this.aim(null);
        this.move(0, 0);
      }
    };
    file.addEventListener('pointerup', release);
    file.addEventListener('pointercancel', release);
  }

  run() {
    if (this.running || !this.visible) return;
    this.running = true;
    const frame = (now) => {
      if (!this.visible) {
        this.running = false;
        return;
      }
      if (this.sprite.animation !== 'idle' && this.sprite.done(now)) this.sprite.play('idle', now);
      this.sprite.update(now);
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }
}

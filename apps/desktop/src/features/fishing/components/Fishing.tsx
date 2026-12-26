import {
  memo,
  useCallback,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent,
} from 'react';

import {
  fill,
  LOOK_TIERS,
  lookTier,
  rarityOf,
  type Kept,
  type LookKind,
  type LookTier,
  type Messages,
  type ShopItem,
  type TackleState,
} from '@tinyworld/core';

import { Panels } from '@/components/ui/Panels';
import { SteadyText } from '@/components/ui/SteadyText';
import { useLang, useMessages } from '@/shared/i18n';

import { fishingApi } from '../api';
import { filterBasket, loadKeep, speciesOf, stillThere, type BasketFilter } from '../utils/basketFilter';
import { nameOf, useRevealTop } from '../utils/fishList';
import { lookImage } from '../utils/lookImages';
import { useTackle } from '../utils/useTackle';
import { BasketFilters } from './BasketFilters';
import { FishBook, FishSprite, Pager } from './FishBook';
import { Quests } from './Quests';

/** Fish per basket page. */
const BASKET_PAGE = 20;

type Section = 'book' | 'basket' | 'shop';
const SECTIONS: Section[] = ['book', 'basket', 'shop'];

/** Switch between the collection, basket and shop. */
export function FishArea() {
  const m = useMessages();
  const [section, setSection] = useState<Section>('book');
  return (
    <>
      <div className="segments fishing__sections" role="tablist">
        {SECTIONS.map((id) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={section === id}
            className={`segment${section === id ? ' segment--active' : ''}`}
            onClick={() => setSection(id)}
          >
            {m.fish.sections[id]}
          </button>
        ))}
      </div>
      <Panels ids={SECTIONS} active={section}>
        {(id) =>
          id === 'book' ? (
            <>
              <TodaysQuests />
              <FishBook />
            </>
          ) : (
            <Tackle view={id} />
          )
        }
      </Panels>
    </>
  );
}

function TodaysQuests() {
  const { state } = useTackle();
  return state && <Quests quests={state.quests} />;
}

function Tackle({ view }: { view: 'basket' | 'shop' }) {
  const m = useMessages();
  const { state, error, run } = useTackle();

  if (!state) return <p className="muted loading">{error ?? m.settings.loading}</p>;
  return (
    <>
      {view === 'basket' ? <Basket state={state} run={run} /> : <Shop state={state} run={run} />}
      {error && <p className="error">{error}</p>}
    </>
  );
}

type Run = (task: () => Promise<TackleState | void>) => Promise<void>;

function Coins({ coins }: { coins: number }) {
  const m = useMessages();
  return (
    <span className="coins">
      <span className="coin" aria-hidden="true" />
      {fill(m.fish.coins, { coins })}
    </span>
  );
}

export function Basket({ state, run }: { state: TackleState; run: Run }) {
  const m = useMessages();
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [selling, setSelling] = useState(false);
  const [filter, setFilter] = useState<BasketFilter>(() => ({ grades: [], species: null, keep: loadKeep() }));
  const inFlight = useRef(false);
  const active = stillThere(filter, state.basket);
  // Only fish on the list can be selected and sold, so nothing leaves the basket unseen.
  const rows = filterBasket([...state.basket].reverse(), active);
  const narrowed = rows.length < state.basket.length;
  const toggle = (key: number) =>
    setPicked((prev) => {
      const next = new Set(prev);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  const total = (list: Kept[]) => list.reduce((sum, kept) => sum + kept.value, 0);
  const selected = rows.filter((kept) => picked.has(kept.key));
  const allPicked = selected.length === rows.length;
  const { sellAll, sellShown, sellSelected } = m.fish.basket;
  const [offer, offerText] = selected.length > 0 ? [selected, sellSelected] : [rows, narrowed ? sellShown : sellAll];
  const sell = (items: Kept[]) => {
    if (inFlight.current || items.length === 0) return;
    inFlight.current = true;
    setSelling(true);
    const done = () => {
      inFlight.current = false;
      setSelling(false);
    };
    run(async () => {
      const next = await fishingApi.sellFish(items.map((kept) => kept.key));
      setPicked(new Set());
      return next;
    }).then(done, done);
  };

  return (
    <section className="field">
      <div className="field__head">
        <h2 className="field__label">{m.fish.sections.basket}</h2>
        <span className="fishbook__total">
          {fill(m.fish.basket.count, { count: state.basket.length, max: state.basketMax })}
        </span>
        <Coins coins={state.coins} />
      </div>
      <p className="hint">{m.fish.basket.full}</p>
      {state.basket.length === 0 ? (
        <p className="hint">{m.fish.basket.empty}</p>
      ) : (
        <>
          <BasketFilters basket={state.basket} filter={active} onChange={setFilter} />
          {rows.length === 0 ? (
            <p className="hint">{m.fish.basket.noMatch}</p>
          ) : (
            <>
              <div className="basket__actions">
                <button
                  type="button"
                  className="button button--quiet basket__pick"
                  disabled={selling}
                  onClick={() => setPicked(allPicked ? new Set() : new Set(rows.map((kept) => kept.key)))}
                >
                  <SteadyText among={[m.fish.basket.selectAll, m.fish.basket.clearSelection]}>
                    {allPicked ? m.fish.basket.clearSelection : m.fish.basket.selectAll}
                  </SteadyText>
                </button>
                <button
                  type="button"
                  className="button button--primary basket__sell"
                  disabled={selling}
                  onClick={() => sell(offer)}
                >
                  {fill(offerText, { count: offer.length, coins: total(offer) })}
                </button>
              </div>
              <BasketList key={JSON.stringify(active)} rows={rows} picked={picked} toggle={toggle} disabled={selling} />
            </>
          )}
        </>
      )}
      <small className="hint">{fill(m.fish.basket.earned, { coins: state.earned })}</small>
    </section>
  );
}

/** List individual catches in the basket. */
function BasketList({
  rows,
  picked,
  toggle,
  disabled,
}: {
  rows: Kept[];
  picked: Set<number>;
  toggle: (key: number) => void;
  disabled: boolean;
}) {
  const [page, setPage] = useState(0);
  // Clamp the current page when a sale reduces the page count.
  const pages = Math.max(1, Math.ceil(rows.length / BASKET_PAGE));
  const current = Math.min(page, pages - 1);
  const shown = rows.slice(current * BASKET_PAGE, (current + 1) * BASKET_PAGE);
  const list = useRevealTop<HTMLUListElement>(current);
  return (
    <>
      <ul className={pages > 1 ? 'basket basket--paged' : 'basket'} ref={list}>
        {shown.map((kept) => (
          <BasketRow key={kept.key} kept={kept} on={picked.has(kept.key)} onToggle={toggle} disabled={disabled} />
        ))}
      </ul>
      {/* Luôn chừa chỗ thanh trang; danh sách luôn cao bằng một trang đầy: đổi sang trang ít con không bị kéo lên. */}
      <div className="fishbook__pages">{pages > 1 && <Pager page={current} pages={pages} onChange={setPage} />}</div>
    </>
  );
}

/** Skips drawing again while nothing of its own changed, so ticking one of 20 fish draws one row. */
const BasketRow = memo(function BasketRow({
  kept,
  on,
  onToggle,
  disabled,
}: {
  kept: Kept;
  on: boolean;
  onToggle: (key: number) => void;
  disabled: boolean;
}) {
  const m = useMessages();
  const lang = useLang();
  const species = speciesOf(kept.id);
  const locale = lang === 'vi' ? 'vi-VN' : 'en-GB';
  const at = kept.at === null ? null : new Date(kept.at);
  // Compact local date and time for each catch.
  const two = (n: number) => String(n).padStart(2, '0');
  const short =
    at &&
    `${two(at.getDate())}/${two(at.getMonth() + 1)}${at.getFullYear() === new Date().getFullYear() ? '' : `/${at.getFullYear()}`} ${two(at.getHours())}:${two(at.getMinutes())}`;
  const full = at?.toLocaleString(locale, {
    hour: '2-digit',
    minute: '2-digit',
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
  });
  const caught = full === undefined ? m.fish.basket.timeUnknown : fill(m.fish.basket.caught, { time: full });
  return (
    <li>
      <label
        className={`basket-row rarity rarity--${species ? rarityOf(species) : 'white'}${on ? ' basket-row--on' : ''}`}
      >
        <input
          className="checkbox"
          type="checkbox"
          checked={on}
          disabled={disabled}
          aria-label={m.fish.basket.select}
          onChange={() => onToggle(kept.key)}
        />
        <span className="basket-row__art">
          {species && <FishSprite species={species} variant={kept.variant} shadow={false} cell={1} />}
        </span>
        {/* Tên được cả cột giữa (dài thì xuống tối đa hai dòng, không cắt chữ); nhãn nằm ở cột phải dưới giá. */}
        <span className="basket-row__text">
          <strong>{nameOf(m, kept.id)}</strong>
          <small title={caught}>
            {kept.size !== null && fill(m.fish.basket.size, { size: Math.floor(kept.size) })}
            {kept.size !== null && ' · '}
            {short ?? m.fish.basket.timeUnknown}
          </small>
        </span>
        <span className="basket-row__side">
          <span className="basket-row__value">{fill(m.fish.basket.value, { coins: kept.value })}</span>
          {(kept.variant || kept.record) && (
            <span className="basket-row__badges">
              {kept.variant && (
                <span className={`variant variant--${kept.variant}`}>{m.fish.variants[kept.variant]}</span>
              )}
              {kept.record && (
                <span
                  className="variant variant--record"
                  title={m.fish.basket.record}
                  aria-label={m.fish.basket.record}
                >
                  ★
                </span>
              )}
            </span>
          )}
        </span>
      </label>
    </li>
  );
});

/** Preview colors for fishing rods. */
const ROD_COLORS: Record<string, [string, string]> = {
  wood: ['#a8743c', '#e8453c'],
  bamboo: ['#8fb85a', '#f2e8c9'],
  lantern: ['#c8322f', '#ffd24a'],
  pro: ['#3a4452', '#d8dde6'],
  gold: ['#f2c23c', '#ffe58a'],
  dragon: ['#7a2fb8', '#f4ecff'],
  candy: ['#ff6b8a', '#ffffff'],
  sakura: ['#f7a8c4', '#ffd9e6'],
  carrot: ['#ff8a2a', '#7ccf4a'],
  coral: ['#ff7a6b', '#ffb347'],
  crystal: ['#7fd8ff', '#c9f1ff'],
  star: ['#5a63d8', '#ffe36a'],
  duck: ['#e6ee3a', '#ffd23a'],
  broom: ['#7a5a3a', '#e8741a'],
  xmas: ['#2e7a3e', '#d02a2a'],
  rainbow: ['#e04a4a', '#4a9ae0'],
  cat: ['#f0a0c0', '#8a7ad8'],
  sunflower: ['#5a9a3a', '#f8c820'],
  thunder: ['#3a2a6a', '#fff07a'],
  frost: ['#9ad4f0', '#ffffff'],
  music: ['#f4f0e8', '#1a1a1e'],
};
const POND_COLORS: Record<string, [string, string]> = {
  lotus: ['#2f7f8f', '#ff9fc4'],
  stone: ['#4a6a86', '#8a93a6'],
  swamp: ['#3f5f2f', '#c9e85a'],
  sea: ['#1f7fd0', '#f2dca0'],
  river: ['#3a8fd0', '#8a6a3a'],
  falls: ['#5ab8e8', '#e8f6ff'],
  ice: ['#a8dcf0', '#ffffff'],
  bamboo: ['#3f8a5a', '#9ad06a'],
  sakura: ['#6a8fc8', '#ffc2d8'],
  oasis: ['#2fb0b8', '#e8c46a'],
  galaxy: ['#1a1a4a', '#b884ff'],
  lava: ['#c8321a', '#ffa63a'],
  rice: ['#8cc4a8', '#d8b440'],
  tet: ['#74d0d4', '#f8d040'],
  autumn: ['#7ab8c4', '#c8462a'],
  candy: ['#f8a8c8', '#d8a060'],
  spooky: ['#3a5a52', '#7af0c8'],
  jungle: ['#1e6a5a', '#3e9a3e'],
};

type TierFilter = 'all' | LookTier;

export function Shop({ state, run }: { state: TackleState; run: Run }) {
  const m = useMessages();
  return (
    <>
      <div className="shop__wallet">
        <Coins coins={state.coins} />
      </div>
      <ShopSection
        kind="rod"
        items={state.rods}
        equipped={state.rod}
        previewing={state.preview?.rod ?? null}
        coins={state.coins}
        run={run}
      />
      <ShopSection
        kind="pond"
        items={state.ponds}
        equipped={state.pond}
        previewing={state.preview?.pond ?? null}
        coins={state.coins}
        run={run}
      />
      <small className="hint">{m.fish.shop.previewHint}</small>
    </>
  );
}

function lookText(m: Messages, kind: LookKind, id: string): { name: string; desc: string } {
  const table = (kind === 'rod' ? m.fish.rods : m.fish.pondStyles) as Record<string, { name: string; desc: string }>;
  return table[id] ?? { name: id, desc: '' };
}

/** A shop section for one equipment category. */
function ShopSection({
  kind,
  items,
  equipped,
  previewing,
  coins,
  run,
}: {
  kind: LookKind;
  items: ShopItem[];
  equipped: string;
  /** Item currently previewed in the fishing corner. */
  previewing: string | null;
  coins: number;
  run: Run;
}) {
  const m = useMessages();
  const shownNow = previewing ?? equipped;
  const [tier, setTier] = useState<TierFilter>('all');
  const shown = items.filter((item) => tier === 'all' || lookTier(item.price) === tier);
  const [index, setIndex] = useState(() =>
    Math.max(
      0,
      shown.findIndex((item) => item.id === equipped),
    ),
  );
  const current = Math.min(index, Math.max(0, shown.length - 1));
  const track = useRef<HTMLUListElement>(null);
  const drag = useRef<{ x: number; left: number; moved: boolean } | null>(null);
  const wheelAt = useRef(0);
  /** Ignore intermediate cards while smooth scrolling to the target. */
  const aim = useRef<number | null>(null);

  /** Center a card on the track. */
  const scrollCard = useCallback((next: number, smooth: boolean) => {
    const list = track.current;
    const card = list?.children[next] as HTMLElement | undefined;
    aim.current = smooth && list && card ? next : null;
    if (list && card) {
      list.scrollTo({
        left: card.offsetLeft - (list.clientWidth - card.clientWidth) / 2,
        behavior: smooth ? 'smooth' : 'auto',
      });
    }
  }, []);
  const go = useCallback(
    (i: number) => {
      const next = Math.max(0, Math.min(i, shown.length - 1));
      setIndex(next);
      scrollCard(next, true);
    },
    [shown.length, scrollCard],
  );

  // Changing tiers selects the equipped item when available or the first item otherwise.
  const [previousTier, setPreviousTier] = useState(tier);
  if (previousTier !== tier) {
    setPreviousTier(tier);
    setIndex(
      Math.max(
        0,
        shown.findIndex((item) => item.id === equipped),
      ),
    );
  }
  const alignTier = useEffectEvent(() => scrollCard(current, false));
  useEffect(() => {
    alignTier();
  }, [tier]);

  /** Start from the equipped item, showing every tier when the chosen one does not have it. */
  const enter = useEffectEvent(() => {
    const at = shown.findIndex((item) => item.id === equipped);
    if (at < 0) {
      setTier('all');
      return;
    }
    setIndex(at);
    scrollCard(at, false);
  });
  // The shop is built while its tab is still hidden and stays mounted afterwards, and a hidden track cannot scroll. Its
  // width goes from zero to something each time the shop is opened.
  useEffect(() => {
    const list = track.current;
    if (!list) return;
    let width = 0;
    const observer = new ResizeObserver(() => {
      const opened = width === 0 && list.clientWidth > 0;
      width = list.clientWidth;
      if (opened) enter();
    });
    observer.observe(list);
    return () => observer.disconnect();
  }, []);

  // A non-passive listener prevents the page from scrolling while the wheel changes cards.
  useEffect(() => {
    const list = track.current;
    if (!list) return;
    const onWheel = (event: WheelEvent) => {
      if (Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
      event.preventDefault();
      const now = performance.now();
      if (now - wheelAt.current < 220) return;
      wheelAt.current = now;
      go(current + Math.sign(event.deltaY));
    };
    list.addEventListener('wheel', onWheel, { passive: false });
    return () => list.removeEventListener('wheel', onWheel);
  }, [current, go]);

  /** Find the card closest to the center after dragging. */
  const nearest = () => {
    const list = track.current;
    if (!list) return current;
    const middle = list.scrollLeft + list.clientWidth / 2;
    let best = 0;
    [...list.children].forEach((child, i) => {
      const card = child as HTMLElement;
      const a = Math.abs(card.offsetLeft + card.clientWidth / 2 - middle);
      const b = Math.abs(
        (list.children[best] as HTMLElement).offsetLeft + (list.children[best] as HTMLElement).clientWidth / 2 - middle,
      );
      if (a < b) best = i;
    });
    return best;
  };

  const onPointerDown = (event: PointerEvent<HTMLUListElement>) => {
    if (event.pointerType !== 'mouse' || event.button !== 0 || (event.target as HTMLElement).closest('button')) return;
    drag.current = { x: event.clientX, left: track.current?.scrollLeft ?? 0, moved: false };
  };
  const onPointerMove = (event: PointerEvent<HTMLUListElement>) => {
    const d = drag.current;
    const list = track.current;
    if (!d || !list) return;
    const dx = event.clientX - d.x;
    if (!d.moved && Math.abs(dx) < 4) return;
    if (!d.moved) {
      d.moved = true;
      list.setPointerCapture(event.pointerId);
      list.classList.add('look-track--dragging');
    }
    list.scrollLeft = d.left - dx;
  };
  const onPointerUp = () => {
    const d = drag.current;
    drag.current = null;
    if (!d?.moved) return;
    track.current?.classList.remove('look-track--dragging');
    go(nearest());
  };

  return (
    <section className="field">
      <h2 className="field__label">{kind === 'rod' ? m.fish.shop.rods : m.fish.shop.ponds}</h2>
      <p className="hint">{kind === 'rod' ? m.fish.shop.rodsHint : m.fish.shop.pondsHint}</p>
      <div className="segments look-tiers" role="group" aria-label={m.fish.shop.filterTier}>
        {(['all', ...LOOK_TIERS] as TierFilter[]).map((t) => (
          <button
            key={t}
            type="button"
            className={`segment${tier === t ? ' segment--active' : ''}${t === 'all' ? '' : ` look-tier look-tier--${t}`}`}
            aria-pressed={tier === t}
            onClick={() => setTier(t)}
          >
            {m.fish.shop.tiers[t]}
          </button>
        ))}
      </div>
      <div className="look-carousel">
        <button
          type="button"
          className="look-carousel__arrow look-carousel__arrow--prev"
          aria-label={m.fish.shop.prev}
          disabled={current === 0}
          onClick={() => go(current - 1)}
        >
          ‹
        </button>
        <ul
          ref={track}
          className="look-track"
          tabIndex={0}
          onKeyDown={(event) => {
            if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
              event.preventDefault();
              go(current + (event.key === 'ArrowLeft' ? -1 : 1));
            }
          }}
          onScroll={() => {
            if (drag.current) return;
            const i = nearest();
            // Wait for the selected card during smooth scrolling.
            if (aim.current !== null) {
              if (i === aim.current) aim.current = null;
              return;
            }
            if (i !== current) setIndex(i);
          }}
          onScrollEnd={() => {
            aim.current = null;
          }}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
        >
          {shown.map((item, i) => (
            <LookCard
              key={item.id}
              kind={kind}
              item={item}
              equipped={equipped}
              previewing={previewing}
              coins={coins}
              run={run}
              active={i === current}
            />
          ))}
        </ul>
        <button
          type="button"
          className="look-carousel__arrow look-carousel__arrow--next"
          aria-label={m.fish.shop.next}
          disabled={current >= shown.length - 1}
          onClick={() => go(current + 1)}
        >
          ›
        </button>
      </div>
      <div className="look-dots">
        {shown.map((item, i) => (
          <button
            key={item.id}
            type="button"
            className={`look-dot look-dot--${lookTier(item.price)}${i === current ? ' look-dot--on' : ''}${item.id === shownNow ? ' look-dot--used' : ''}`}
            aria-label={fill(m.fish.shop.goTo, { index: i + 1 })}
            aria-current={i === current}
            onClick={() => go(i)}
          />
        ))}
        <small className="look-dots__count">
          {fill(m.fish.shop.position, { index: current + 1, count: shown.length })}
        </small>
      </div>
    </section>
  );
}

/** Shop card with an animated preview. */
function LookCard({
  kind,
  item,
  equipped,
  previewing,
  coins,
  run,
  active,
}: {
  kind: LookKind;
  item: ShopItem;
  equipped: string;
  previewing: string | null;
  coins: number;
  run: Run;
  active: boolean;
}) {
  const m = useMessages();
  const shown = item.id === previewing;
  const inUse = item.id === equipped && previewing === null;
  const backToEquipped = () => run(() => fishingApi.previewLook(kind, equipped));
  const text = lookText(m, kind, item.id);
  const tier = lookTier(item.price);
  const missing = item.price - coins;
  const pond = lookImage(kind === 'pond' ? `pond-${item.id}` : 'pond-lotus');
  const rod = kind === 'rod' ? lookImage(`rod-${item.id}`) : undefined;
  const [a, b] = (kind === 'rod' ? ROD_COLORS : POND_COLORS)[item.id] ?? ['#7d8fb3', '#dbe3f6'];
  // Recover when a preview is temporarily unavailable during generation.
  const [failed, setFailed] = useState(0);
  const retry = () => setFailed((n) => n + 1);
  const bust = (src: string) => (failed === 1 ? `${src}${src.includes('?') ? '&' : '?'}retry` : src);
  const art = failed < 2 && (kind === 'rod' ? rod : pond);
  return (
    <li className={`look-card look-card--${tier}${inUse || shown ? ' look-card--active' : ''}`} aria-hidden={!active}>
      <span className="look-card__art">
        {art ? (
          <>
            {pond && <img src={bust(pond)} alt="" draggable={false} onError={retry} />}
            {rod && <img src={bust(rod)} alt="" draggable={false} onError={retry} />}
          </>
        ) : (
          // New items may lack a pre-rendered preview.
          <span className={`swatch swatch--${kind}`} style={{ '--a': a, '--b': b } as CSSProperties} />
        )}
        <span className={`look-card__tier look-tier--${tier}`}>{m.fish.shop.tiers[tier]}</span>
      </span>
      <span className="look-card__body">
        <span className="shop-card__text">
          <strong>{text.name}</strong>
          <small>{text.desc}</small>
          <span className="shop-card__price">
            {shown
              ? m.fish.shop.previewing
              : inUse
                ? m.fish.shop.equipped
                : item.owned
                  ? m.fish.shop.owned
                  : item.price === 0
                    ? m.fish.shop.free
                    : fill(m.fish.shop.price, { coins: item.price })}
          </span>
        </span>
        <span className="look-card__buttons">
          {!item.owned && (
            <button
              type="button"
              className="button button--primary"
              disabled={missing > 0}
              tabIndex={active ? 0 : -1}
              title={missing > 0 ? fill(m.fish.shop.needCoins, { coins: missing }) : undefined}
              onClick={() => run(() => fishingApi.buyLook(kind, item.id))}
            >
              {missing > 0 ? fill(m.fish.shop.needCoins, { coins: missing }) : m.fish.shop.buy}
            </button>
          )}
          {item.owned && !inUse && (
            <button
              type="button"
              className="button"
              tabIndex={active ? 0 : -1}
              onClick={item.id === equipped ? backToEquipped : () => run(() => fishingApi.equipLook(kind, item.id))}
            >
              {m.fish.shop.equip}
            </button>
          )}
          {!item.owned && (
            <button
              type="button"
              className="button button--quiet"
              tabIndex={active ? 0 : -1}
              onClick={shown ? backToEquipped : () => run(() => fishingApi.previewLook(kind, item.id))}
            >
              {shown ? m.fish.shop.stopPreview : m.fish.shop.preview}
            </button>
          )}
        </span>
      </span>
    </li>
  );
}

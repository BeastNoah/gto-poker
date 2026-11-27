import { RANKS, SUITS, cardColor, suitSymbol } from '../model';

/** Cards written out with suit symbols, e.g. "AsKd" → A♠ K♦. */
export function CardText({ cards }: { cards: string }) {
  const list = cards.match(/.{2}/g) ?? [];
  return (
    <span className="cardtext">
      {list.map((c, i) => (
        <span key={i} style={{ color: cardColor(c) }}>
          {c[0]}
          {suitSymbol(c[1])}
        </span>
      ))}
    </span>
  );
}

/** A face-up card. */
export function Card({ card, size = 'md' }: { card: string; size?: 'sm' | 'md' | 'lg' }) {
  return (
    <span className={`card card--${size}`} style={{ color: cardColor(card) }} aria-label={card}>
      <span className="card__rank">{card[0]}</span>
      <span className="card__suit">{suitSymbol(card[1])}</span>
    </span>
  );
}

export function parseBoard(board: string): string[] {
  return (board.replace(/\s+/g, '').match(/.{2}/g) ?? []).map((c) => c[0].toUpperCase() + c[1].toLowerCase());
}

interface PickerProps {
  board: string;
  onChange: (board: string) => void;
}

/** Choose three to five board cards from the deck. */
export function BoardPicker({ board, onChange }: PickerProps) {
  const cards = parseBoard(board);
  const toggle = (c: string) => {
    if (cards.includes(c)) onChange(cards.filter((x) => x !== c).join(''));
    else if (cards.length < 5) onChange([...cards, c].join(''));
  };
  const random = (n: number) => {
    const deck = SUITS.split('').flatMap((s) => RANKS.split('').map((r) => r + s));
    const out: string[] = [];
    while (out.length < n) {
      const c = deck[Math.floor(Math.random() * deck.length)];
      if (!out.includes(c)) out.push(c);
    }
    onChange(out.join(''));
  };
  return (
    <div className="picker">
      <div className="picker__board" aria-live="polite">
        {[0, 1, 2, 3, 4].map((k) =>
          cards[k] ? (
            <button key={k} type="button" className="picker__slot" onClick={() => toggle(cards[k])} aria-label={`Remove ${cards[k]}`}>
              <Card card={cards[k]} size="sm" />
            </button>
          ) : (
            <span key={k} className={`picker__slot picker__slot--empty${k >= 3 ? ' picker__slot--optional' : ''}`} />
          ),
        )}
        <span className="picker__buttons">
          <button type="button" className="btn btn--small" onClick={() => random(3)}>
            Random flop
          </button>
        </span>
      </div>
      <div className="picker__deck" role="group" aria-label="Deck">
        {SUITS.split('').map((s) =>
          RANKS.split('').map((r) => {
            const c = r + s;
            const on = cards.includes(c);
            return (
              <button
                key={c}
                type="button"
                className={`picker__card${on ? ' is-on' : ''}`}
                style={{ color: cardColor(c) }}
                onClick={() => toggle(c)}
                aria-pressed={on}
                aria-label={c}
              >
                {r}
                <small>{suitSymbol(s)}</small>
              </button>
            );
          }),
        )}
      </div>
      <span className="field__hint">
        {cards.length < 3 ? 'Pick three cards for a flop, four for a turn, five for a river.' : `${['Flop', 'Turn', 'River'][cards.length - 3]} spot.`}
      </span>
    </div>
  );
}

interface DealProps {
  cards: { card: string; child: number }[];
  street: string;
  onPick: (child: number) => void;
}

/** At a chance node: pick the next card. */
export function DealPicker({ cards, street, onPick }: DealProps) {
  const byCard = new Map(cards.map((c) => [c.card, c.child]));
  return (
    <div className="deal">
      <div className="deal__grid" role="group" aria-label={`Deal the ${street}`}>
        {SUITS.split('').map((s) =>
          RANKS.split('').map((r) => {
            const c = r + s;
            const child = byCard.get(c);
            return (
              <button
                key={c}
                type="button"
                className="deal__card"
                disabled={child === undefined}
                style={{ color: child === undefined ? undefined : cardColor(c) }}
                onClick={() => child !== undefined && onPick(child)}
                aria-label={c}
              >
                {r}
                <small>{suitSymbol(s)}</small>
              </button>
            );
          }),
        )}
      </div>
      <button type="button" className="btn" onClick={() => onPick(cards[Math.floor(Math.random() * cards.length)].child)}>
        Deal a random card
      </button>
    </div>
  );
}

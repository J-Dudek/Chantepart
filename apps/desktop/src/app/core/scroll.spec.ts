import { describe, expect, it } from 'vitest';
import { centre, settle } from './scroll';

/** Panneau de 100 × 100 sur un contenu plus grand ; retient où on le fait défiler. */
function panel(place: { scrollLeft: number; scrollTop: number }, content: [number, number]) {
  const moves: ScrollToOptions[] = [];
  const view = {
    ...place,
    clientWidth: 100,
    clientHeight: 100,
    scrollWidth: content[0],
    scrollHeight: content[1],
    getBoundingClientRect: () => ({ left: 10, top: 10 }),
    scrollTo: (options: ScrollToOptions) => moves.push(options),
  };
  return { view: view as unknown as Element, moves };
}
const at = (left: number, top: number) =>
  ({ getBoundingClientRect: () => ({ left, top, width: 20, height: 20 }) }) as Element;

describe('défilement', () => {
  it('ramène un panneau resté au-delà de sa fin', () => {
    const late = panel({ scrollLeft: 181, scrollTop: 10 }, [150, 200]);
    settle(late.view);
    expect(late.moves).toEqual([{ left: 50, top: 10, behavior: 'instant' }]);
    const right = panel({ scrollLeft: 50, scrollTop: 100 }, [150, 200]);
    settle(right.view);
    expect(right.moves).toEqual([]);
  });

  it('centre un élément, sans dépasser les bords', () => {
    const middle = panel({ scrollLeft: 0, scrollTop: 0 }, [500, 500]);
    centre(middle.view, at(210, 15));
    centre(middle.view, at(480, 210), 'smooth');
    expect(middle.moves).toEqual([
      { left: 160, top: 0, behavior: 'instant' },
      { left: 400, top: 160, behavior: 'smooth' },
    ]);
  });
});

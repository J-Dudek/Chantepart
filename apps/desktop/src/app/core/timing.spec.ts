import { Score } from './model';
import { clock, seconds, sounding, timeline } from './timing';

describe('temps et positions', () => {
  const beats = [0.5, 1, 1.5, 2.5];

  it('suit les variations de tempo', () => {
    expect(seconds({ beats, compound: false }, 0)).toBe(0.5);
    expect(seconds({ beats, compound: false }, 18)).toBe(1.25);
    expect(seconds({ beats, compound: false }, 30)).toBe(2);
  });

  it('compte en noires pointées dans les mesures ternaires', () => {
    expect(seconds({ beats, compound: true }, 27)).toBe(1.25);
  });

  it('prolonge au-delà du dernier temps', () => {
    expect(seconds({ beats, compound: false }, 48)).toBe(3.5);
    expect(seconds({ beats: [], compound: false }, 12)).toBe(0);
  });

  it('retrouve la note qui sonne, en sons réels', () => {
    const base = { slur: false, breath: false, pitch: 62 };
    const score = {
      beats,
      compound: false,
      notes: [
        { id: 1, start: 0, duration: 12, ...base },
        { id: 2, start: 24, duration: 12, ...base },
      ],
    } as unknown as Score;
    const notes = timeline(score, 2);
    expect(notes[0]?.pitch).toBe(60);
    expect(sounding(notes, 0.2)).toBeNull();
    expect(sounding(notes, 0.7)).toBe(1);
    expect(sounding(notes, 1.2)).toBeNull();
    expect(sounding(notes, 2.4)).toBe(2);
    expect(sounding(notes, 9)).toBeNull();
  });

  it('écrit les durées', () => {
    expect([0, 59.9, 60, 83, -4].map(clock)).toEqual(['0:00', '0:59', '1:00', '1:23', '0:00']);
  });
});

import { ScoreDraft, ScoreDraftError } from './draft';

const ATTRIBUTES =
  '<divisions>2</divisions><key><fifths>0</fifths></key>' +
  '<time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef>';

/** Partie d'une voix ; `attributes` en tête de la première mesure. */
function score(measures: string[], attributes = ATTRIBUTES): string {
  const body = measures
    .map(
      (content, index) =>
        `<measure number="${index + 1}">` +
        (index === 0 ? `<attributes>${attributes}</attributes>` : '') +
        `${content}</measure>`,
    )
    .join('');
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" "http://www.musicxml.org/dtds/partwise.dtd">
<score-partwise version="4.0">
  <part-list><score-part id="P1"><part-name>Clarinette</part-name></score-part></part-list>
  <part id="P1">${body}</part>
</score-partwise>`;
}

function note(pitch: string, duration: number, type: string, extra = ''): string {
  const [, step, alter, octave] = /^([A-G])(#|b)?(\d)$/.exec(pitch)!;
  const altered = alter ? `<alter>${alter === '#' ? 1 : -1}</alter>` : '';
  return (
    `<note><pitch><step>${step}</step>${altered}<octave>${octave}</octave></pitch>` +
    `<duration>${duration}</duration><voice>1</voice><type>${type}</type>${extra}</note>`
  );
}

function rest(duration: number, type: string): string {
  return `<note><rest/><duration>${duration}</duration><voice>1</voice><type>${type}</type></note>`;
}

/**
 * Notes du fichier enregistré, en clair : `+` pour une note d'accord, hauteur (ou R), figure,
 * points, durée, altération écrite, ligatures.
 */
function summary(xml: string): string[] {
  const document = new DOMParser().parseFromString(xml, 'application/xml');
  return Array.from(document.getElementsByTagName('note')).map((element) => {
    const get = (name: string) => element.getElementsByTagName(name)[0]?.textContent ?? '';
    const alter = { '1': '#', '-1': 'b' }[get('alter')] ?? '';
    const height = get('step') ? `${get('step')}${alter}${get('octave')}` : 'R';
    const dots = '.'.repeat(element.getElementsByTagName('dot').length);
    const accidental = get('accidental') ? ` !${get('accidental')}` : '';
    const beams = Array.from(element.getElementsByTagName('beam'))
      .map((beam) => beam.textContent)
      .join(',');
    const chord = element.getElementsByTagName('chord').length ? '+' : '';
    return `${chord}${height}:${get('type')}${dots}/${get('duration')}${accidental}${beams ? ` [${beams}]` : ''}`;
  });
}

/** Partition telle que le moteur la donne : notes et mesures identifiées. */
function parse(xml: string): ScoreDraft {
  let [note, measure] = [0, 0];
  return ScoreDraft.parse(
    xml
      .replace(/<note>/g, () => `<note id="note-${++note}">`)
      .replace(/<measure /g, () => `<measure source-number="${++measure}" `),
  );
}

function element(xml: string, name: string): Element[] {
  return Array.from(new DOMParser().parseFromString(xml, 'application/xml').getElementsByTagName(name));
}

/**
 * Mesure 22 imprimée de la clarinette 2 de l'essai : la dernière croche lue en noire, avec un la en
 * trop dans un accord.
 */
const MISREAD_MEASURE =
  note('F5', 4, 'half') +
  note('F5', 1, 'eighth') +
  note('F5', 2, 'quarter') +
  note('A4', 2, 'quarter') +
  note('F5', 2, 'quarter').replace('<pitch>', '<chord/><pitch>');
const MISREAD = score([MISREAD_MEASURE]);

describe('ScoreDraft', () => {
  it('refuse ce qui n’est pas un MusicXML score-partwise', () => {
    expect(() => ScoreDraft.parse('<score-timewise/>')).toThrow(ScoreDraftError);
    expect(() => ScoreDraft.parse('pas du xml')).toThrow(ScoreDraftError);
  });

  it('retrouve les notes et leurs mesures', () => {
    const draft = parse(score([note('C5', 4, 'half') + rest(4, 'half')]));

    expect(draft.ids()).toEqual(['note-1', 'note-2']);
    expect(draft.xml()).toContain('<note id="note-2">');
    expect(draft.firstOf('1')).toBe('note-1');
    expect(draft.firstOf('9')).toBeNull();
  });

  it('décrit une note : mesure, hauteur, altération écrite, figure et accord', () => {
    const draft = parse(MISREAD);

    expect(draft.facts('note-5')).toEqual({
      id: 'note-5',
      measure: '1',
      pitch: { step: 'F', octave: 5, alter: 0 },
      accidental: null,
      type: 'quarter',
      dots: 0,
      chord: 2,
      grace: false,
      sourceMeasure: '1',
    });
    expect(draft.facts('inconnue')).toBeNull();
  });

  it('compare la durée de la mesure à son chiffrage', () => {
    const draft = parse(score([note('C5', 8, 'whole'), MISREAD_MEASURE, rest(4, 'half')]));

    expect(draft.fill('note-2')).toEqual({ measure: '2', actual: 4.5, expected: 4, edge: false });
    expect(draft.fill('note-7')).toMatchObject({ actual: 2, edge: true });
  });

  it('liste les mesures de durée fausse, la première et la dernière pouvant être plus courtes', () => {
    const short = note('C5', 4, 'half');
    const draft = parse(score([short, MISREAD_MEASURE, short, short + short + short]));

    expect(draft.unfilled()).toEqual(['2', '3', '4']);
    expect(parse(score([short, note('C5', 8, 'whole'), short])).unfilled()).toEqual([]);
  });

  it('corrige la mesure mal lue : le la retiré de l’accord, la noire changée en croche', () => {
    const draft = parse(MISREAD);
    const { draft: withoutA, selected } = draft.without('note-4');

    expect(selected).toBe('note-5');
    const fixed = withoutA.withDuration('note-5', 'eighth', 0);

    expect(summary(fixed.xml())).toEqual(['F5:half/4', 'F5:eighth/1', 'F5:quarter/2', 'F5:eighth/1']);
    expect(fixed.fill('note-5')).toMatchObject({ actual: 4, expected: 4 });
    // le brouillon d'origine reste intact : l'éditeur s'en sert pour annuler
    expect(summary(draft.xml())).toHaveLength(5);
  });

  describe('hauteur', () => {
    it('change le nom de la note à l’octave la plus proche, do vers ré, si vers do', () => {
      const draft = parse(score([note('C5', 4, 'half') + note('B4', 4, 'half')]));

      const moved = draft.withStep('note-1', 'D').withStep('note-2', 'C');

      expect(summary(moved.xml())).toEqual(['D5:half/4', 'C5:half/4']);
    });

    it('monte ou descend d’un degré ou d’une octave', () => {
      const draft = parse(score([note('B4', 8, 'whole')]));

      expect(summary(draft.moved('note-1', 1).xml())).toEqual(['C5:whole/8']);
      expect(summary(draft.moved('note-1', -7).xml())).toEqual(['B3:whole/8']);
    });

    it('suit l’armure quand aucune altération n’est écrite', () => {
      const draft = parse(
        score([note('C5', 8, 'whole')], ATTRIBUTES.replace('<fifths>0</fifths>', '<fifths>1</fifths>')),
      );

      expect(summary(draft.withStep('note-1', 'F').xml())).toEqual(['F#5:whole/8']);
    });

    it('écrit une altération, que les notes suivantes de même nom suivent dans la mesure', () => {
      const draft = parse(
        score([note('F5', 2, 'quarter') + note('F5', 2, 'quarter') + note('F4', 4, 'half')]),
      );

      const sharp = draft.withAccidental('note-1', 'sharp');
      expect(summary(sharp.xml())).toEqual(['F#5:quarter/2 !sharp', 'F#5:quarter/2', 'F4:half/4']);

      const natural = sharp.withAccidental('note-1', null);
      expect(summary(natural.xml())).toEqual(['F5:quarter/2', 'F5:quarter/2', 'F4:half/4']);
      expect(summary(sharp.withAccidental('note-1', 'flat').xml())[1]).toBe('Fb5:quarter/2');
    });

    it('fait d’un silence une note près du milieu de la portée, figure comprise', () => {
      const measureRest = '<note><rest measure="yes"/><duration>8</duration><voice>1</voice></note>';
      const draft = parse(
        score(
          [measureRest],
          ATTRIBUTES.replace('<sign>G</sign><line>2</line>', '<sign>F</sign><line>4</line>'),
        ),
      );

      expect(summary(draft.withStep('note-1', 'C').xml())).toEqual(['C3:whole/8']);
    });

    it('défait la prolongation d’une note qui change de hauteur', () => {
      const tied = (type: 'start' | 'stop') =>
        `<tie type="${type}"/><notations><tied type="${type}"/></notations>`;
      const draft = parse(
        score([
          note('D5', 4, 'half') + note('D5', 4, 'half', tied('start')),
          note('D5', 4, 'half', tied('stop')) + note('D5', 4, 'half'),
        ]),
      );

      const moved = draft.withStep('note-2', 'E').xml();

      expect(element(moved, 'tie')).toHaveLength(0);
      expect(element(moved, 'tied')).toHaveLength(0);
      expect(element(moved, 'notations')).toHaveLength(0);
    });
  });

  describe('figure', () => {
    it('change une blanche en ronde, ou la pointe', () => {
      const draft = parse(score([note('G4', 4, 'half')]));

      expect(summary(draft.withDuration('note-1', 'whole', 0).xml())).toEqual(['G4:whole/8']);
      expect(summary(draft.withDuration('note-1', 'half', 1).xml())).toEqual(['G4:half./6']);
    });

    it('multiplie les divisions de la partie quand la durée n’y tombe pas juste', () => {
      const draft = parse(
        score(
          [note('G4', 1, 'quarter') + note('A4', 3, 'half', '<dot/>'), note('B4', 4, 'whole')],
          ATTRIBUTES.replace('<divisions>2</divisions>', '<divisions>1</divisions>'),
        ),
      );

      const shorter = draft.withDuration('note-1', 'eighth', 0).xml();

      expect(element(shorter, 'divisions')[0]!.textContent).toBe('2');
      expect(summary(shorter)).toEqual(['G4:eighth/1', 'A4:half./6', 'B4:whole/8']);
    });

    it('garde la voix suivante de la mesure à sa place', () => {
      const backup = '<backup><duration>8</duration></backup>';
      const voice2 = note('C4', 8, 'whole').replace('<voice>1</voice>', '<voice>2</voice>');
      const draft = parse(score([note('E5', 4, 'half') + note('E5', 4, 'half') + backup + voice2]));

      const longer = draft.withDuration('note-2', 'whole', 0).xml();

      expect(element(longer, 'backup')[0]!.textContent).toBe('12');
    });

    it('refait les ligatures autour de la note', () => {
      const beam = (value: string, level = 1) => `<beam number="${level}">${value}</beam>`;
      const draft = parse(
        score([
          note('C5', 1, 'eighth', beam('begin')) +
            note('D5', 1, 'eighth', beam('continue')) +
            note('E5', 1, 'eighth', beam('end')) +
            note('F5', 5, 'half', '<dot/>'),
        ]),
      );

      expect(summary(draft.withDuration('note-3', 'quarter', 0).xml()).slice(0, 3)).toEqual([
        'C5:eighth/1 [begin]',
        'D5:eighth/1 [end]',
        'E5:quarter/2',
      ]);
      expect(summary(draft.withDuration('note-2', '16th', 0).xml()).slice(0, 3)).toEqual([
        'C5:eighth/2 [begin]',
        'D5:16th/1 [continue,backward hook]',
        'E5:eighth/2 [end]',
      ]);
      expect(
        summary(draft.withDuration('note-1', 'quarter', 0).withDuration('note-3', 'quarter', 0).xml()).slice(
          0,
          3,
        ),
      ).toEqual(['C5:quarter/2', 'D5:eighth/1', 'E5:quarter/2']);
    });
  });

  describe('suppression', () => {
    it('fait d’une note seule un silence de même durée, sans ce qui ne vaut que pour une note', () => {
      const draft = parse(
        score([
          note(
            'C5',
            4,
            'half',
            '<accidental>sharp</accidental><stem>down</stem><notations><accent/></notations>',
          ) + rest(4, 'half'),
        ]),
      );

      const { draft: emptied, selected } = draft.without('note-1');

      expect(selected).toBe('note-1');
      expect(summary(emptied.xml())).toEqual(['R:half/4', 'R:half/4']);
      expect(element(emptied.xml(), 'stem')).toHaveLength(0);
      expect(emptied.facts('note-1')?.pitch).toBeNull();
    });

    it('retire un silence en trop, et choisit ce qui le suit', () => {
      const draft = parse(score([note('C5', 8, 'whole') + rest(2, 'quarter'), rest(8, 'whole')]));

      const { draft: shorter, selected } = draft.without('note-2');

      expect(selected).toBe('note-3');
      expect(summary(shorter.xml())).toEqual(['C5:whole/8', 'R:whole/8']);
      expect(shorter.fill('note-1')).toMatchObject({ actual: 4 });
    });

    it('garde les ligatures de l’accord quand sa première note est retirée', () => {
      const beam = (value: string) => `<beam number="1">${value}</beam>`;
      const draft = parse(
        score([
          note('A4', 1, 'eighth', beam('begin')) +
            note('F5', 1, 'eighth').replace('<pitch>', '<chord/><pitch>') +
            note('G5', 1, 'eighth', beam('end')) +
            note('C5', 6, 'half', '<dot/>'),
        ]),
      );

      const { draft: lighter, selected } = draft.without('note-1');

      expect(selected).toBe('note-2');
      expect(summary(lighter.xml()).slice(0, 2)).toEqual(['F5:eighth/1 [begin]', 'G5:eighth/1 [end]']);
    });
  });

  describe('ajout', () => {
    const beam = (value: string) => `<beam number="1">${value}</beam>`;
    const QUARTERS = note('C5', 2, 'quarter') + note('D5', 2, 'quarter') + note('E5', 4, 'half');

    it('ajoute après la note une note de même hauteur et de même figure, et la choisit', () => {
      const draft = parse(score([QUARTERS]));

      const { draft: longer, selected } = draft.inserted('note-2', 'note', 'after');

      expect(summary(longer.xml())).toEqual(['C5:quarter/2', 'D5:quarter/2', 'D5:quarter/2', 'E5:half/4']);
      expect(selected).toBe('note-4');
      expect(longer.ids()).toEqual(['note-1', 'note-2', 'note-4', 'note-3']);
      expect(longer.fill('note-4')).toMatchObject({ actual: 5 });
      expect(element(longer.xml(), 'voice').map((voice) => voice.textContent)).toEqual(['1', '1', '1', '1']);
    });

    it('ajoute un silence avant la note, et des identifiants toujours neufs', () => {
      const draft = parse(score([QUARTERS]));

      const once = draft.inserted('note-2', 'rest', 'before');
      const twice = once.draft.inserted('note-3', 'rest', 'before');

      expect(summary(twice.draft.xml())).toEqual([
        'C5:quarter/2',
        'R:quarter/2',
        'D5:quarter/2',
        'R:half/4',
        'E5:half/4',
      ]);
      expect([once.selected, twice.selected]).toEqual(['note-4', 'note-5']);
    });

    it('ajoute après tout l’accord, pas dedans', () => {
      const chord = note('C5', 2, 'quarter') + note('E5', 2, 'quarter').replace('<pitch>', '<chord/><pitch>');
      const draft = parse(score([chord + note('G5', 4, 'half')]));

      const { draft: longer } = draft.inserted('note-1', 'rest', 'after');

      expect(summary(longer.xml())).toEqual(['C5:quarter/2', '+E5:quarter/2', 'R:quarter/2', 'G5:half/4']);
    });

    it('suit l’armure et les altérations de la mesure, et met une note au milieu de la portée après un silence', () => {
      const key = ATTRIBUTES.replace('<fifths>0</fifths>', '<fifths>1</fifths>');
      const draft = parse(score([note('F#5', 2, 'quarter') + rest(2, 'quarter')], key));

      const sharp = draft.inserted('note-1', 'note', 'after').draft;
      const middle = draft.inserted('note-2', 'note', 'after').draft;

      expect(sharp.facts('note-3')?.pitch).toEqual({ step: 'F', octave: 5, alter: 1 });
      expect(element(sharp.xml(), 'accidental')).toHaveLength(0);
      expect(middle.facts('note-3')?.pitch).toEqual({ step: 'B', octave: 4, alter: 0 });
    });

    it('lie une note ajoutée au milieu d’un groupe de croches, et coupe le groupe pour un silence', () => {
      const draft = parse(
        score([
          note('C5', 1, 'eighth', beam('begin')) +
            note('D5', 1, 'eighth', beam('end')) +
            note('E5', 6, 'half', '<dot/>'),
        ]),
      );

      expect(summary(draft.inserted('note-1', 'note', 'after').draft.xml()).slice(0, 3)).toEqual([
        'C5:eighth/1 [begin]',
        'C5:eighth/1 [continue]',
        'D5:eighth/1 [end]',
      ]);
      expect(summary(draft.inserted('note-1', 'rest', 'after').draft.xml()).slice(0, 3)).toEqual([
        'C5:eighth/1',
        'R:eighth/1',
        'D5:eighth/1',
      ]);
    });

    it('allonge le retour en arrière de la voix suivante', () => {
      const draft = parse(
        score([
          note('C5', 4, 'half') +
            '<backup><duration>4</duration></backup>' +
            rest(4, 'half').replace('<voice>1</voice>', '<voice>2</voice>'),
        ]),
      );

      const { draft: longer } = draft.inserted('note-1', 'note', 'after');

      expect(element(longer.xml(), 'backup')[0]!.textContent).toContain('8');
      expect(element(longer.xml(), 'voice').map((voice) => voice.textContent)).toEqual(['1', '1', '2']);
    });

    it('ajoute à l’accord une note une tierce au-dessus de la plus haute', () => {
      const draft = parse(score([QUARTERS]));

      const { draft: chord, selected } = draft.withChordNote('note-2');

      expect(summary(chord.xml()).slice(1, 3)).toEqual(['D5:quarter/2', '+F5:quarter/2']);
      expect(chord.facts(selected!)?.chord).toBe(2);
      expect(chord.fill('note-1')).toMatchObject({ actual: 4 });
      expect(draft.withChordNote('inconnue').draft).toBe(draft);
    });

    it('n’ajoute pas de note à un silence', () => {
      const draft = parse(score([rest(8, 'whole')]));
      expect(draft.withChordNote('note-1')).toEqual({ draft, selected: 'note-1' });
    });

    it('ajoute une mesure vide après celle de la note, et renumérote les suivantes', () => {
      const draft = parse(score([note('C5', 8, 'whole'), note('D5', 8, 'whole'), note('E5', 8, 'whole')]));

      const { draft: longer, selected } = draft.withMeasureAfter('note-1');

      const measures = element(longer.xml(), 'measure');
      expect(measures.map((measure) => measure.getAttribute('number'))).toEqual(['1', '2', '3', '4']);
      expect(summary(longer.xml())).toEqual(['C5:whole/8', 'R:/8', 'D5:whole/8', 'E5:whole/8']);
      expect(measures[1]!.querySelector('rest')?.getAttribute('measure')).toBe('yes');
      expect(longer.facts(selected!)).toMatchObject({ measure: '2', sourceMeasure: null });
      expect(longer.facts('note-2')).toMatchObject({ measure: '3', sourceMeasure: '2' });
    });

    it('donne à la mesure ajoutée la durée du chiffrage en vigueur, dans chaque partie', () => {
      const threeFour = ATTRIBUTES.replace('<beats>4</beats>', '<beats>3</beats>');
      const part = (pitch: string) =>
        `<measure number="1"><attributes>${threeFour}</attributes>${note(pitch, 6, 'half', '<dot/>')}</measure>`;
      const twoParts = score([]).replace(
        /<part-list>.*<\/part>/s,
        '<part-list><score-part id="P1"/><score-part id="P2"/></part-list>' +
          `<part id="P1">${part('C5')}</part><part id="P2">${part('E4')}</part>`,
      );

      const longer = parse(twoParts).withMeasureAfter('note-1').draft;

      expect(element(longer.xml(), 'measure')).toHaveLength(4);
      expect(summary(longer.xml())).toEqual(['C5:half./6', 'R:/6', 'E4:half./6', 'R:/6']);
      expect(longer.unfilled()).toEqual([]);
    });

    it('retire une mesure et transmet ses réglages à la suivante', () => {
      const draft = parse(score([note('C5', 8, 'whole'), note('D5', 8, 'whole'), note('E5', 8, 'whole')]));

      const { draft: shorter, selected } = draft.withoutMeasure('note-1');

      expect(summary(shorter.xml())).toEqual(['D5:whole/8', 'E5:whole/8']);
      expect(selected).toBe('note-2');
      expect(shorter.facts('note-2')).toMatchObject({ measure: '1', sourceMeasure: '2' });
      expect(shorter.signature('note-3')).toEqual({ fifths: 0, beats: 4, beatType: 4 });
      const last = shorter.withoutMeasure('note-3');
      expect(last.selected).toBe('note-2');
      expect(last.draft.withoutMeasure('note-2').draft).toBe(last.draft);
    });

    it('change l’armure : les notes sans altération écrite la suivent, liaisons comprises', () => {
      const tie = (type: string) => `<tie type="${type}"/>`;
      const tied = (pitch: string, type: string) =>
        note(pitch, 4, 'half').replace('<voice>', `${tie(type)}<voice>`);
      const draft = parse(
        score([
          note('F5', 4, 'half') +
            tied('C#5', 'start').replace('</type>', '</type><accidental>sharp</accidental>'),
          tied('C#5', 'stop') + note('F5', 4, 'half'),
        ]),
      );

      const changed = draft.withKey('note-1', 1);

      expect(summary(changed.xml()).map((n) => n.split(':')[0])).toEqual(['F#5', 'C#5', 'C#5', 'F#5']);
      expect(changed.signature('note-4')?.fifths).toBe(1);
      const later = changed.withKey('note-3', -2);
      expect(summary(later.xml()).map((n) => n.split(':')[0])).toEqual(['F#5', 'C#5', 'C#5', 'F5']);
    });

    it('compte les mesures de silence', () => {
      const pause = '<note><rest measure="yes"/><duration>8</duration><voice>1</voice></note>';
      const draft = parse(score([note('C5', 8, 'whole'), pause, pause, pause, note('D5', 8, 'whole')]));
      const lengths = (d: ScoreDraft) => summary(d.xml()).map((n) => n.split(':')[0]);

      expect(draft.rests('note-1')).toBe(0);
      expect(draft.rests('note-3')).toBe(3);
      expect(lengths(draft.withRests('note-3', 5))).toEqual(['C5', 'R', 'R', 'R', 'R', 'R', 'D5']);
      expect(draft.withRests('note-3', 5).facts('note-5')?.measure).toBe('7');
      expect(lengths(draft.withRests('note-2', 1))).toEqual(['C5', 'R', 'D5']);
      expect(draft.withRests('note-1', 4).xml()).toBe(draft.xml());
    });

    it('change le chiffrage à partir d’une mesure', () => {
      const pause = '<note><rest measure="yes"/><duration>8</duration><voice>1</voice></note>';
      const draft = parse(score([note('C5', 6, 'half', '<dot/>'), pause, pause]));

      const changed = draft.withTime('note-1', 3, 4);

      expect(changed.fill('note-1')).toMatchObject({ actual: 3, expected: 3 });
      expect(changed.fill('note-2')).toMatchObject({ actual: 3, expected: 3 });
      expect(changed.unfilled()).toEqual([]);
    });
  });
});

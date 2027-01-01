/** Partition factice : deux parties, dont la première a une mesure trop courte. */

const note = (step: string, octave: number, duration: number, type: string, extra = '') =>
  `<note><pitch><step>${step}</step><octave>${octave}</octave></pitch><duration>${duration}</duration>` +
  `<voice>1</voice><type>${type}</type>${extra}</note>`;
const pause = '<note><rest measure="yes"/><duration>8</duration><voice>1</voice></note>';
const SETTINGS =
  '<attributes><divisions>2</divisions><key><fifths>0</fifths></key>' +
  '<time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>';

const MEASURES = [
  SETTINGS + note('C', 5, 2, 'quarter') + note('F', 5, 2, 'quarter') + note('G', 4, 4, 'half'),
  note('A', 4, 2, 'quarter') + note('B', 4, 2, 'quarter') + note('C', 5, 4, 'half'),
  // Il manque une croche.
  note('F', 5, 4, 'half') + note('E', 5, 2, 'quarter') + note('D', 5, 1, 'eighth'),
  pause,
  pause,
  pause,
  note('C', 5, 8, 'whole'),
];

function xml(measures: readonly string[]): string {
  let id = 0;
  const body = measures
    .map((m, i) => `<measure number="${i + 1}" source-number="${i + 1}">${m}</measure>`)
    .join('')
    .replace(/<note>/g, () => `<note id="note-${++id}">`);
  return (
    '<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Partie</part-name></score-part>' +
    `</part-list><part id="P1">${body}</part></score-partwise>`
  );
}

const part = {
  title: 'Marche des étoiles',
  composer: 'J. Martin',
  arranger: '',
  label: '1re Trompette',
  instrument: 'trompette-sib' as string | null,
  desk: 1,
  percussion: false,
  xml: xml(MEASURES),
  issues: [
    {
      measure: 3,
      text: { fr: '3,5 noires au lieu de 4 noires', en: '3.5 quarter notes instead of 4' },
      fixed: false,
    },
    { measure: 1, text: { fr: 'Triolet rétabli', en: 'Triplet restored' }, fixed: true },
  ],
  pages: [0],
  frames: [1, 2, 3].map((measure) => ({
    measure,
    page: 0,
    x: 0.1 + 0.28 * (measure - 1),
    y: 0.1,
    width: 0.28,
    height: 0.12,
  })),
};

export const SHEET = {
  parts: [
    part,
    {
      ...part,
      label: 'Tuba',
      instrument: null,
      desk: null,
      xml: xml(MEASURES.slice(3)),
      issues: [],
      frames: [],
    },
  ],
  pages: 1,
  notices: [
    {
      fr: 'La page 2 n’a pas de portée : elle a été laissée de côté.',
      en: 'Page 2 has no staff: it was left out.',
    },
  ],
  saved: false,
  dirty: true,
  settings: null,
  performRate: 44100,
};

/** Quatre portées vides, en JPEG. */
export const PAGE =
  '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';

/**
 * Correction d'une partie en MusicXML (`score-partwise`) : hauteur, figure, ajout ou suppression
 * d'une note, d'un silence ou d'une mesure, faits dans le document lui-même, pour que tout le
 * reste soit gardé. Chaque correction rend un nouveau brouillon : le précédent sert à annuler.
 *
 * Chaque note et chaque silence a un identifiant (`id`), que Verovio reprend dans son dessin.
 * Chaque mesure garde son numéro de départ (`source-number`), celui des cadres de l'original,
 * même quand une mesure ajoutée décale la numérotation.
 *
 * Repris de partition-transformation.
 */

import {
  Accidental,
  accidentalOf,
  blankLike,
  chordOf,
  child,
  childrenNamed,
  degree,
  durationOf,
  figureOf,
  heightAt,
  insertMeasureAfter,
  isAccidental,
  isNoteType,
  lengthIn,
  MeasureFill,
  measureFill,
  measureFills,
  measureOf,
  NoteType,
  Pitch,
  pitchOf,
  promoteToHead,
  removeMeasure,
  rebeam,
  rebeamInserted,
  repitch,
  shiftNextBackup,
  silentRun,
  signatureOf,
  soundAs,
  staffMiddle,
  Step,
  STEPS,
  text,
  toRest,
  untie,
  writeDuration,
  writeFigure,
  writeKey,
  writeTime,
} from './note-edits';

/** Ce que l'éditeur montre d'une note ou d'un silence. */
export interface NoteFacts {
  id: string;
  /** Numéro de la mesure (`number`). */
  measure: string;
  /** Hauteur ; `null` pour un silence. */
  pitch: Pitch | null;
  /** Altération écrite devant la note. */
  accidental: Accidental | null;
  /** Figure ; `null` pour un silence qui remplit la mesure sans figure écrite. */
  type: NoteType | null;
  dots: number;
  /** Notes jouées ensemble, celle-ci comprise (1 hors accord). */
  chord: number;
  /** Petite note (appoggiature) : sans durée propre. */
  grace: boolean;
  /** Numéro de la mesure dans la partition reçue (celui des cadres de l'original) ; `null` pour
   * une mesure ajoutée. */
  sourceMeasure: string | null;
}

/** Où ajouter une note ou un silence, par rapport à la note choisie et à son accord. */
export type Placement = 'before' | 'after';

/** Correction qui a fait disparaître ou déplacé la note choisie : celle à choisir ensuite. */
export interface Revision {
  draft: ScoreDraft;
  selected: string | null;
}

export class ScoreDraftError extends Error {}

const ID_PREFIX = 'note-';
const SOURCE = 'source-number';

export class ScoreDraft {
  private readonly notes: Element[];

  private constructor(private readonly document: XMLDocument) {
    this.notes = Array.from(document.getElementsByTagName('note'));
  }

  /** Lit le MusicXML venu du moteur, où chaque note est déjà identifiée. */
  static parse(xml: string): ScoreDraft {
    const document = new DOMParser().parseFromString(xml, 'application/xml');
    if (
      document.getElementsByTagName('parsererror').length > 0 ||
      document.documentElement.tagName !== 'score-partwise'
    ) {
      throw new ScoreDraftError('Partition illisible : MusicXML « score-partwise » attendu.');
    }
    return new ScoreDraft(document);
  }

  /** Notes et silences dans l'ordre du document : partie par partie, mesure par mesure. */
  ids(): string[] {
    return this.notes.map((note) => note.getAttribute('id') ?? '');
  }

  /** Première note (ou premier silence) de la mesure qui porte ce numéro. */
  firstOf(measure: string): string | null {
    const note = this.notes.find((candidate) => measureOf(candidate) === measure);
    return note?.getAttribute('id') ?? null;
  }

  facts(id: string): NoteFacts | null {
    const note = this.find(id);
    if (!note) {
      return null;
    }
    const type = text(note, 'type');
    const accidental = text(note, 'accidental');
    return {
      id,
      measure: measureOf(note),
      pitch: pitchOf(note),
      accidental: isAccidental(accidental) ? accidental : null,
      type: isNoteType(type) ? type : null,
      dots: childrenNamed(note, 'dot').length,
      chord: chordOf(note).length,
      grace: child(note, 'grace') !== null,
      sourceMeasure: note.parentElement?.getAttribute(SOURCE) ?? null,
    };
  }

  /** Durée de la mesure de cette note (sa voix la plus longue), comparée à son chiffrage. */
  fill(id: string): MeasureFill | null {
    const measure = this.find(id)?.parentElement;
    return measure ? measureFill(measure) : null;
  }

  /**
   * Mesures dont la durée ne correspond pas au chiffrage (la première et la dernière peuvent être
   * plus courtes), comme le contrôle du serveur.
   */
  unfilled(): string[] {
    return Array.from(this.document.getElementsByTagName('part'))
      .flatMap(measureFills)
      .filter(({ actual, expected, edge }) => actual > expected || (actual < expected && !edge))
      .map(({ measure }) => measure);
  }

  /**
   * Note d'un autre nom, à l'octave la plus proche (près du milieu de la portée pour un silence,
   * qui devient une note). L'altération écrite reste.
   */
  withStep(id: string, step: Step): ScoreDraft {
    return this.edit(id, (note) => {
      const pitch = pitchOf(note);
      const reference = pitch ? degree(pitch.step, pitch.octave) : staffMiddle(note);
      const octave = Math.round((reference - STEPS.indexOf(step)) / 7);
      repitch(note, step, octave, accidentalOf(note));
    });
  }

  /** Note montée ou descendue d'autant de degrés (7 : une octave). Sans effet sur un silence. */
  moved(id: string, degrees: number): ScoreDraft {
    return this.edit(id, (note) => {
      const pitch = pitchOf(note);
      if (pitch) {
        const target = degree(pitch.step, pitch.octave) + degrees;
        const { step, octave } = heightAt(target);
        repitch(note, step, octave, accidentalOf(note));
      }
    });
  }

  /**
   * Altération écrite devant la note ; sans, la note suit l'armure et les altérations qui la
   * précèdent dans la mesure.
   */
  withAccidental(id: string, accidental: Accidental | null): ScoreDraft {
    return this.edit(id, (note) => {
      const pitch = pitchOf(note);
      if (pitch) {
        repitch(note, pitch.step, pitch.octave, accidental);
      }
    });
  }

  /**
   * Autre figure, pointée ou non, pour toutes les notes de l'accord. La voix suivante de la mesure
   * reste à sa place, et les ligatures se refont autour de la note.
   */
  withDuration(id: string, type: NoteType, dots: number): ScoreDraft {
    return this.edit(id, (note) => {
      const chord = chordOf(note);
      const [head] = chord;
      if (child(head, 'grace')) {
        chord.forEach((member) => writeFigure(member, type, dots));
        return;
      }
      const length = lengthIn(head, type, dots);
      const before = durationOf(head);
      for (const member of chord) {
        writeDuration(member, length);
        writeFigure(member, type, dots);
        child(member, 'rest')?.removeAttribute('measure');
      }
      shiftNextBackup(chord.at(-1)!, length - before);
      rebeam(head);
    });
  }

  /**
   * Retire une note d'un accord ; seule, elle devient un silence de même durée ; un silence est
   * retiré, et la mesure raccourcie d'autant.
   */
  without(id: string): Revision {
    const index = this.ids().indexOf(id);
    let selected: string | null = id;
    const draft = this.edit(id, (note) => {
      const chord = chordOf(note);
      if (chord.length > 1) {
        const remaining = chord.find((member) => member !== note)!;
        if (note === chord[0]) {
          promoteToHead(remaining, note);
        }
        untie(note);
        note.remove();
        selected = remaining.getAttribute('id');
      } else if (child(note, 'rest')) {
        shiftNextBackup(note, -durationOf(note));
        note.remove();
        const ids = this.ids();
        selected = ids[index + 1] ?? ids[index - 1] ?? null;
      } else {
        toRest(note);
      }
    });
    return { draft, selected };
  }

  /**
   * Ajoute une note de même hauteur (au milieu de la portée près d'un silence) ou un silence, de
   * la même figure, avant ou après la note choisie et son accord, dans sa voix ; c'est lui qui est
   * choisi ensuite. La mesure s'allonge d'autant, la voix suivante reste à sa place.
   */
  inserted(id: string, kind: 'note' | 'rest', placement: Placement): Revision {
    let fresh: Element | null = null;
    const draft = this.edit(id, (note) => {
      const chord = chordOf(note);
      const [head] = chord;
      if (child(head, 'grace')) {
        return;
      }
      const type = text(head, 'type');
      const figure = isNoteType(type)
        ? { type, dots: childrenNamed(head, 'dot').length }
        : (figureOf(head) ?? { type: 'quarter' as const, dots: 0 });
      fresh = blankLike(head);
      if (placement === 'after') {
        chord.at(-1)!.after(fresh);
      } else {
        head.before(fresh);
      }
      writeFigure(fresh, figure.type, figure.dots);
      writeDuration(fresh, lengthIn(fresh, figure.type, figure.dots));
      if (kind === 'note') {
        const pitch = pitchOf(note);
        soundAs(fresh, pitch ?? { ...heightAt(staffMiddle(fresh)), alter: 0 });
      }
      shiftNextBackup(fresh, durationOf(fresh));
      rebeamInserted(fresh);
    });
    return this.revised(draft, fresh, id);
  }

  /** Ajoute à l'accord de la note (ou à la note seule) une note une tierce au-dessus de la plus
   * haute, de même figure. Sans effet sur un silence. */
  withChordNote(id: string): Revision {
    let fresh: Element | null = null;
    const draft = this.edit(id, (note) => {
      const chord = chordOf(note);
      const [head] = chord;
      const heights = chord.map(pitchOf).map((pitch) => pitch && degree(pitch.step, pitch.octave));
      if (heights.includes(null) || child(head, 'grace')) {
        return;
      }
      const target = Math.max(...(heights as number[])) + 2;
      fresh = blankLike(head, true);
      chord.at(-1)!.after(fresh);
      const type = text(head, 'type');
      if (isNoteType(type)) {
        writeFigure(fresh, type, childrenNamed(head, 'dot').length);
      }
      writeDuration(fresh, durationOf(head));
      const tuplet = child(head, 'time-modification');
      if (tuplet) {
        fresh.append(tuplet.cloneNode(true));
      }
      const { step, octave } = heightAt(target);
      repitch(fresh, step, octave, null);
    });
    return this.revised(draft, fresh, id);
  }

  /** Ajoute après la mesure de la note une mesure vide, dans chaque partie ; sa pause est choisie. */
  withMeasureAfter(id: string): Revision {
    let fresh: Element | null = null;
    const draft = this.edit(id, (note) => {
      fresh = childrenNamed(insertMeasureAfter(note.parentElement!), 'note')[0] ?? null;
    });
    return this.revised(draft, fresh, id);
  }

  /** Retire la mesure de la note ; il en reste toujours une. */
  withoutMeasure(id: string): Revision {
    const measure = this.find(id)?.parentElement;
    const alone = measure?.parentElement?.querySelectorAll(':scope > measure').length === 1;
    if (!measure || alone) {
      return { draft: this, selected: id };
    }
    const ids = this.ids();
    const inside = Array.from(measure.getElementsByTagName('note')).map((n) => n.getAttribute('id') ?? '');
    const selected = ids[ids.indexOf(inside.at(-1)!) + 1] ?? ids[ids.indexOf(inside[0]!) - 1] ?? null;
    return { draft: this.edit(id, (note) => removeMeasure(note.parentElement!)), selected };
  }

  /** Nombre de mesures de silence qui se suivent là où se trouve cette note, ou 0. */
  rests(id: string): number {
    const measure = this.find(id)?.parentElement;
    return measure ? silentRun(measure).length : 0;
  }

  /** Porte à `count` les mesures de silence qui se suivent à partir de celle-ci. */
  withRests(id: string, count: number): ScoreDraft {
    return this.edit(id, (note) => {
      const run = silentRun(note.parentElement!);
      if (!run.length || count < 1) {
        return;
      }
      for (let i = run.length; i < count; i++) {
        insertMeasureAfter(run.at(-1)!);
      }
      // La mesure choisie reste, avec sa première : elles portent les réglages et l'original.
      const spare = run.filter((measure) => measure !== note.parentElement && measure !== run[0]);
      spare.slice(0, Math.max(0, run.length - count)).forEach(removeMeasure);
    });
  }

  /** Armure et chiffrage en vigueur là où se trouve cette note. */
  signature(id: string): { fifths: number; beats: number; beatType: number } | null {
    const measure = this.find(id)?.parentElement;
    return measure ? signatureOf(measure) : null;
  }

  /** Autre armure à partir de la mesure de la note. */
  withKey(id: string, fifths: number): ScoreDraft {
    return this.edit(id, (note) => writeKey(note.parentElement!, fifths));
  }

  /** Autre chiffrage à partir de la mesure de la note. */
  withTime(id: string, beats: number, beatType: number): ScoreDraft {
    return this.edit(id, (note) => writeTime(note.parentElement!, beats, beatType));
  }

  /** MusicXML corrigé, identifiants compris. */
  xml(): string {
    return new XMLSerializer().serializeToString(this.document);
  }

  private find(id: string): Element | null {
    return this.notes.find((note) => note.getAttribute('id') === id) ?? null;
  }

  /** Copie du brouillon où `change` a corrigé la note ; le même brouillon si elle n'existe pas.
   * Les notes ajoutées reçoivent un identifiant neuf. */
  private edit(id: string, change: (note: Element) => void): ScoreDraft {
    const copy = new ScoreDraft(this.document.cloneNode(true) as XMLDocument);
    const note = copy.find(id);
    if (!note) {
      return this;
    }
    change(note);
    const notes = Array.from(copy.document.getElementsByTagName('note'));
    let last = Math.max(
      0,
      ...notes.map((element) => Number(element.getAttribute('id')?.slice(ID_PREFIX.length)) || 0),
    );
    notes
      .filter((element) => !element.hasAttribute('id'))
      .forEach((element) => element.setAttribute('id', `${ID_PREFIX}${++last}`));
    return new ScoreDraft(copy.document);
  }

  /** Brouillon où une note a été ajoutée, choisie ensuite ; inchangé si rien ne l'a été. */
  private revised(draft: ScoreDraft, added: Element | null, id: string): Revision {
    return added ? { draft, selected: added.getAttribute('id') } : { draft: this, selected: id };
  }
}

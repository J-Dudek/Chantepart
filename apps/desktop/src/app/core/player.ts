import { Injectable, inject, signal } from '@angular/core';
import { Backend } from './backend';
import { Score, Track } from './model';
import { TimedNote, sounding, timeline } from './timing';

export type Source = 'score' | 'voice' | 'mix' | 'both';

/** Harmoniques de chaque famille d'instruments. */
const TIMBRES: Record<string, number[]> = {
  'reed-closed': [1, 0.04, 0.6, 0.04, 0.35, 0.03, 0.18, 0.02, 0.08],
  'reed-open': [1, 0.75, 0.55, 0.42, 0.3, 0.2, 0.13, 0.08, 0.05],
  flute: [1, 0.35, 0.12, 0.05, 0.02],
  brass: [1, 0.85, 0.7, 0.55, 0.42, 0.3, 0.2, 0.13, 0.08],
  string: [1, 0.6, 0.45, 0.35, 0.28, 0.2, 0.15, 0.12, 0.09, 0.06],
};

/** Avance de programmation des notes, en secondes. */
const AHEAD = 0.6;

/** Joue la partition, l'enregistrement, ou les deux ensemble. */
@Injectable({ providedIn: 'root' })
export class Player {
  private readonly backend = inject(Backend);

  readonly playing = signal(false);
  readonly time = signal(0);
  /** Note en train de sonner. */
  readonly note = signal<number | null>(null);

  private context?: AudioContext;
  private master?: GainNode;
  private readonly tracks = new Map<Track, AudioBuffer>();
  private recording?: AudioBufferSourceNode;
  private notes: TimedNote[] = [];
  private next = 0;
  private origin = 0;
  private begin = 0;
  private speed = 1;
  private end = 0;
  private wave?: PeriodicWave;
  /** Passage repris sans fin, à la place d'une lecture jusqu'au bout. */
  private loop = false;
  private round = 0;
  private frame = 0;
  private timer = 0;
  private run = 0;

  /** Oublie les sons du morceau précédent. */
  reset(): void {
    this.stop();
    this.tracks.clear();
    this.time.set(0);
  }

  async play(
    score: Score,
    instrument: { transposition: number; timbre: string },
    source: Source,
    options: { from: number; speed: number; rate: number; loop?: { from: number; to: number } | null },
  ): Promise<void> {
    this.stop();
    const run = ++this.run;
    const context = (this.context ??= new AudioContext());
    await context.resume();
    let buffer: AudioBuffer | undefined;
    if (source !== 'score') {
      buffer = await this.track(context, source === 'voice' ? 'voice' : 'mix', options.rate);
    }
    if (run !== this.run) {
      return;
    }

    const master = context.createGain();
    master.connect(context.destination);
    this.master = master;
    this.notes = timeline(score, instrument.transposition);
    this.speed = source === 'score' ? options.speed : 1;
    this.loop = !!options.loop;
    this.round = 0;
    this.begin = Math.max(0, options.loop?.from ?? options.from);
    this.origin = context.currentTime + 0.08;
    if (options.loop) {
      const { from, to } = options.loop;
      this.end = to;
      this.notes = this.notes.filter((n) => n.from >= from - 0.01 && n.from < to - 0.01);
      this.next = 0;
    } else {
      this.end = Math.max(this.notes.at(-1)?.to ?? 0, buffer?.duration ?? 0);
      this.next = this.notes.findIndex((n) => n.to > this.begin + 0.02);
    }
    this.wave = harmonics(context, TIMBRES[instrument.timbre] ?? [1, 0.5, 0.25]);

    if (buffer) {
      const node = context.createBufferSource();
      node.buffer = buffer;
      const gain = context.createGain();
      gain.gain.value = source === 'both' ? 0.55 : 0.9;
      node.connect(gain).connect(master);
      if (options.loop) {
        [node.loop, node.loopStart, node.loopEnd] = [true, this.begin, this.end];
      }
      node.start(this.origin, this.begin);
      this.recording = node;
    }
    this.playing.set(true);
    if (source === 'score' || source === 'both') {
      this.schedule();
      // Une minuterie, et non l'affichage : le son continue fenêtre réduite.
      this.timer = window.setInterval(() => this.schedule(), 200);
    }
    this.follow();
  }

  stop(): void {
    this.run++;
    window.clearInterval(this.timer);
    cancelAnimationFrame(this.frame);
    if (this.master && this.context) {
      const now = this.context.currentTime;
      const master = this.master;
      master.gain.setTargetAtTime(0, now, 0.015);
      this.recording?.stop(now + 0.1);
      window.setTimeout(() => master.disconnect(), 150);
    }
    this.master = undefined;
    this.recording = undefined;
    this.playing.set(false);
    this.note.set(null);
  }

  /** Durée jouée depuis le début, tours compris, dans le temps du morceau. */
  private played(): number {
    return Math.max(0, this.context!.currentTime - this.origin) * this.speed;
  }

  private position(): number {
    const played = this.played();
    return this.begin + (this.loop ? played % (this.end - this.begin) : played);
  }

  private follow(): void {
    const time = this.position();
    this.time.set(time);
    this.note.set(sounding(this.notes, time));
    if (!this.loop && time >= this.end) {
      this.stop();
      this.time.set(0);
      return;
    }
    this.frame = requestAnimationFrame(() => this.follow());
  }

  private schedule(): void {
    if (this.next < 0) {
      return;
    }
    const horizon = this.played() + AHEAD * this.speed;
    const length = this.end - this.begin;
    while (this.next < this.notes.length) {
      const note = this.notes[this.next]!;
      const lap = this.round * length;
      if (note.from - this.begin + lap >= horizon) {
        return;
      }
      this.sound(note, lap);
      this.next++;
      if (this.loop && this.next === this.notes.length) {
        this.next = 0;
        this.round++;
      }
    }
  }

  private sound(note: TimedNote, lap: number): void {
    const context = this.context!;
    const at = (time: number) => this.origin + (time - this.begin + lap) / this.speed;
    const start = Math.max(at(note.from), context.currentTime);
    const stop = Math.max(at(note.to) - (note.legato ? 0 : 0.03), start + 0.05);
    const oscillator = context.createOscillator();
    oscillator.setPeriodicWave(this.wave!);
    oscillator.frequency.value = 440 * 2 ** ((note.pitch - 69) / 12);
    const envelope = context.createGain();
    const level = 0.22;
    envelope.gain.setValueAtTime(0, start);
    envelope.gain.linearRampToValueAtTime(level, start + (note.legato ? 0.015 : 0.03));
    envelope.gain.setTargetAtTime(level * 0.7, start + 0.05, 0.3);
    envelope.gain.setTargetAtTime(0, stop - 0.02, 0.02);
    oscillator.connect(envelope).connect(this.master!);
    oscillator.start(start);
    oscillator.stop(stop + 0.15);
  }

  private async track(context: AudioContext, name: Track, rate: number): Promise<AudioBuffer> {
    const known = this.tracks.get(name);
    if (known) {
      return known;
    }
    const samples = await this.backend.audio(name);
    const buffer = context.createBuffer(1, Math.max(1, samples.length), rate);
    const channel = buffer.getChannelData(0);
    for (let i = 0; i < samples.length; i++) {
      channel[i] = samples[i]! / 32_768;
    }
    this.tracks.set(name, buffer);
    return buffer;
  }
}

function harmonics(context: AudioContext, levels: number[]): PeriodicWave {
  const imaginary = new Float32Array([0, ...levels]);
  return context.createPeriodicWave(new Float32Array(imaginary.length), imaginary);
}

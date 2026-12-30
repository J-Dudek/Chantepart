import { Injectable, inject, signal } from '@angular/core';
import { Backend } from './backend';
import { Score, Track } from './model';
import { TimedNote, sounding, timeline } from './timing';

/** `band` : la partition sur le morceau privé de sa voix ; `both` : sur le morceau entier. */
export type Source = 'score' | 'band' | 'both' | 'voice' | 'mix';

const TRACKS: Record<Exclude<Source, 'score'>, Track> = {
  band: 'backing',
  both: 'mix',
  voice: 'voice',
  mix: 'mix',
};
/** Niveau de l'instrument par rapport au morceau qu'il accompagne. */
const BALANCE = 1.1;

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
  private nodes: AudioBufferSourceNode[] = [];
  private readonly tracks = new Map<Track, AudioBuffer>();
  /** Dernière partition jouée : la réécouter ne demande rien au moteur. */
  private performed?: { score: Score; speed: number; buffer: AudioBuffer };
  private notes: TimedNote[] = [];
  private origin = 0;
  private begin = 0;
  private speed = 1;
  private end = 0;
  /** Passage repris sans fin, à la place d'une lecture jusqu'au bout. */
  private loop = false;
  private frame = 0;
  private run = 0;

  /** Oublie les sons du morceau précédent. */
  reset(): void {
    this.stop();
    this.tracks.clear();
    this.performed = undefined;
    this.time.set(0);
  }

  async play(
    score: Score,
    instrument: { transposition: number },
    source: Source,
    options: {
      from: number;
      speed: number;
      rate: number;
      performRate: number;
      loop?: { from: number; to: number } | null;
    },
  ): Promise<void> {
    this.stop();
    const run = ++this.run;
    const context = (this.context ??= new AudioContext());
    await context.resume();
    const speed = source === 'score' ? options.speed : 1;
    const [track, performance] = await Promise.all([
      source === 'score' ? null : this.track(context, TRACKS[source], options.rate),
      source === 'voice' || source === 'mix'
        ? null
        : this.perform(context, score, speed, options.performRate),
    ]);
    if (run !== this.run) {
      return;
    }

    // L'instrument prend la place du chanteur : assez fort pour s'entendre, sans couvrir.
    const [a, b] = [track && loudness(track), performance && loudness(performance)];
    const blend = a && b ? (BALANCE * a.level) / b.level : 1;
    const master = context.createGain();
    master.gain.value = Math.min(4, 0.9 / ((a?.peak ?? 0) + (b?.peak ?? 0) * blend));
    master.connect(context.destination);
    this.master = master;
    this.notes = timeline(score, instrument.transposition);
    this.speed = speed;
    this.loop = !!options.loop;
    this.begin = Math.max(0, options.loop?.from ?? options.from);
    this.end = options.loop?.to ?? Math.max(this.notes.at(-1)?.to ?? 0, track?.duration ?? 0);
    this.origin = context.currentTime + 0.08;
    if (track) {
      this.start(track, 1, 1);
    }
    if (performance) {
      this.start(performance, blend, speed);
    }
    this.playing.set(true);
    this.follow();
  }

  stop(): void {
    this.run++;
    cancelAnimationFrame(this.frame);
    if (this.master && this.context) {
      const now = this.context.currentTime;
      const master = this.master;
      master.gain.setTargetAtTime(0, now, 0.015);
      this.nodes.forEach((node) => node.stop(now + 0.1));
      window.setTimeout(() => master.disconnect(), 150);
    }
    this.master = undefined;
    this.nodes = [];
    this.playing.set(false);
    this.note.set(null);
  }

  /** Lance un son dont l'instant `t` du morceau se trouve à `t / speed`. */
  private start(buffer: AudioBuffer, level: number, speed: number): void {
    const context = this.context!;
    const node = context.createBufferSource();
    node.buffer = buffer;
    const gain = context.createGain();
    gain.gain.value = level;
    node.connect(gain).connect(this.master!);
    if (this.loop) {
      [node.loop, node.loopStart, node.loopEnd] = [true, this.begin / speed, this.end / speed];
    }
    node.start(this.origin, this.begin / speed);
    this.nodes.push(node);
  }

  private position(): number {
    const played = Math.max(0, this.context!.currentTime - this.origin) * this.speed;
    return this.begin + (this.loop ? played % (this.end - this.begin) : played);
  }

  private follow(): void {
    const time = this.position();
    this.time.set(time);
    this.note.set(sounding(this.notes, time));
    // Le dernier son a le temps de s'éteindre dans la salle.
    if (!this.loop && time >= this.end + 1.5 * this.speed) {
      this.stop();
      this.time.set(0);
      return;
    }
    this.frame = requestAnimationFrame(() => this.follow());
  }

  private async perform(
    context: AudioContext,
    score: Score,
    speed: number,
    rate: number,
  ): Promise<AudioBuffer> {
    const known = this.performed;
    if (known?.score === score && known.speed === speed) {
      return known.buffer;
    }
    const buffer = decode(context, await this.backend.perform(score, speed), 2, rate);
    this.performed = { score, speed, buffer };
    return buffer;
  }

  private async track(context: AudioContext, name: Track, rate: number): Promise<AudioBuffer> {
    const known = this.tracks.get(name);
    if (known) {
      return known;
    }
    const buffer = decode(context, await this.backend.audio(name), 1, rate);
    this.tracks.set(name, buffer);
    return buffer;
  }
}

/** Crête et niveau moyen d'un son, silences exclus. */
function loudness(buffer: AudioBuffer): { peak: number; level: number } {
  const samples = buffer.getChannelData(0);
  let peak = 1e-3;
  for (const sample of samples) {
    peak = Math.max(peak, Math.abs(sample));
  }
  let [sum, count] = [0, 1];
  for (const sample of samples) {
    if (Math.abs(sample) > peak * 0.02) {
      sum += sample * sample;
      count++;
    }
  }
  return { peak, level: Math.max(1e-3, Math.sqrt(sum / count)) };
}

/** PCM 16 bits entrelacé → son jouable. */
function decode(context: AudioContext, samples: Int16Array, channels: number, rate: number): AudioBuffer {
  const length = Math.floor(samples.length / channels);
  const buffer = context.createBuffer(channels, Math.max(1, length), rate);
  for (let channel = 0; channel < channels; channel++) {
    const target = buffer.getChannelData(channel);
    for (let i = 0; i < length; i++) {
      target[i] = samples[i * channels + channel]! / 32_768;
    }
  }
  return buffer;
}

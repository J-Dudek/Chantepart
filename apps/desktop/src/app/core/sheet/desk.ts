import { Injectable, computed, effect, inject, signal, untracked } from '@angular/core';
import { Backend } from '../backend';
import { Engraver } from '../engraver';
import { Messages } from '../messages';
import { Issue, Part, ScoreFormat, Sheet, Wish } from '../model';
import { ScoreDraft } from './draft';
import { Heading, LAYOUT, Layout } from './layout';

interface Step {
  parts: readonly Part[];
  index: number;
  selected: string | null;
}

export type Tab = 'notes' | 'pages';

const HISTORY = 200;
/** Délai avant la copie de secours d'un changement, en millisecondes. */
const REMEMBER = 400;

export const heading = ({ title, composer, arranger, label }: Part): Heading => ({
  title,
  composer,
  arranger,
  label,
});

/** Partition importée, ses corrections et sa mise en page. */
@Injectable({ providedIn: 'root' })
export class Desk {
  private readonly backend = inject(Backend);
  private readonly engraver = inject(Engraver);
  private readonly messages = inject(Messages);

  readonly sheet = signal<Sheet | null>(null);
  readonly parts = signal<readonly Part[]>([]);
  readonly index = signal(0);
  /** Note ou silence choisi. */
  readonly selected = signal<string | null>(null);
  readonly layout = signal<Layout>(LAYOUT);
  readonly tab = signal<Tab>('notes');
  readonly dirty = signal(false);
  /** Cette partition est déjà dans la bibliothèque. */
  readonly shelved = signal(false);
  private readonly past = signal<readonly Step[]>([]);
  private readonly future = signal<readonly Step[]>([]);
  readonly canUndo = computed(() => this.past().length > 0);
  readonly canRedo = computed(() => this.future().length > 0);

  readonly part = computed(() => this.parts()[this.index()] ?? null);
  private readonly xml = computed(() => this.part()?.xml ?? '');
  /** Partie affichée ; aucune si elle ne se lit pas. */
  readonly draft = computed(() => {
    const xml = this.xml();
    return xml ? ScoreDraft.parse(xml) : null;
  });
  readonly facts = computed(() => {
    const id = this.selected();
    return id ? (this.draft()?.facts(id) ?? null) : null;
  });
  /** Première note de chaque mesure à vérifier. */
  readonly wrong = computed(() => {
    const [draft, issues] = [this.draft(), this.part()?.issues ?? []];
    return issues.flatMap(({ measure, fixed }) =>
      measure && !fixed ? (draft?.firstOf(String(measure)) ?? []) : [],
    );
  });

  constructor() {
    effect((onCleanup) => {
      const [parts, layout] = [this.parts(), this.layout()];
      if (!this.sheet() || !this.dirty()) {
        return;
      }
      const timer = setTimeout(
        () => void this.backend.rememberParts(parts, layout).catch(() => undefined),
        REMEMBER,
      );
      onCleanup(() => clearTimeout(timer));
    });
    // Le contrôle suit chaque correction, sans la retarder.
    effect((onCleanup) => {
      const xml = this.xml();
      if (!xml || !untracked(this.dirty)) {
        return;
      }
      let stale = false;
      onCleanup(() => (stale = true));
      void this.backend.inspect(xml).then(
        (issues) => !stale && this.review(xml, issues),
        () => undefined,
      );
    });
  }

  open(sheet: Sheet): void {
    this.shelved.set(false);
    this.parts.set(sheet.parts);
    this.index.set(0);
    this.selected.set(null);
    this.past.set([]);
    this.future.set([]);
    this.tab.set('notes');
    this.layout.set({ ...LAYOUT, ...(sheet.settings as Partial<Layout> | null) });
    this.dirty.set(sheet.dirty);
    this.sheet.set(sheet);
  }

  close(): void {
    this.sheet.set(null);
    this.parts.set([]);
    this.past.set([]);
    this.future.set([]);
    this.dirty.set(false);
  }

  show(index: number): void {
    if (index !== this.index()) {
      this.index.set(index);
      this.selected.set(null);
    }
  }

  // --- Corrections -----------------------------------------------------------

  /** Corrige la partie affichée. `change` rend le brouillon et la note à choisir ensuite. */
  edit(
    change: (draft: ScoreDraft, id: string) => ScoreDraft | { draft: ScoreDraft; selected: string | null },
  ): void {
    const [draft, id] = [this.draft(), this.selected()];
    if (!draft || !id) {
      return;
    }
    const outcome = change(draft, id);
    const next = outcome instanceof ScoreDraft ? { draft: outcome, selected: id } : outcome;
    if (next.draft !== draft) {
      this.update({ xml: next.draft.xml() });
      this.selected.set(next.selected);
    }
  }

  /** Change la partie affichée : son en-tête, son instrument ou ses notes. */
  update(patch: Partial<Part>): void {
    const [part, index] = [this.part(), this.index()];
    if (part && Object.entries(patch).some(([key, value]) => part[key as keyof Part] !== value)) {
      this.change(this.parts().map((p, i) => (i === index ? { ...part, ...patch } : p)));
    }
  }

  /** Change une ligne d'en-tête, et avec elle celle des parties qui portent la même. */
  rename(name: 'title' | 'composer' | 'arranger', value: string): void {
    const before = this.part()?.[name];
    const text = value.trim();
    if (before !== undefined && before !== text) {
      this.change(this.parts().map((part) => (part[name] === before ? { ...part, [name]: text } : part)));
    }
  }

  /** Ajoute une version de la partie affichée, à la suite. */
  async addVersion(wish: Wish): Promise<boolean> {
    let made = false;
    await this.messages.quietly(async () => {
      const [part, index] = [this.part(), this.index()];
      if (part) {
        const version = await this.backend.version(part, wish);
        const parts = this.parts();
        this.change([...parts.slice(0, index + 1), version, ...parts.slice(index + 1)]);
        this.show(index + 1);
        made = true;
      }
    });
    return made;
  }

  /** Remplace la musique de la partie affichée par un MusicXML corrigé ailleurs. */
  async replacePart(): Promise<void> {
    await this.messages.quietly(async () => {
      const part = this.part();
      const corrected = part && (await this.backend.replacePart(part));
      if (corrected) {
        this.update(corrected);
        this.selected.set(null);
        this.messages.tell((t) => t.sheet.replaced);
      }
    });
  }

  removePart(): void {
    const index = this.index();
    if (this.parts().length > 1) {
      this.change(this.parts().filter((_, i) => i !== index));
      this.index.set(Math.min(index, this.parts().length - 1));
      this.selected.set(null);
    }
  }

  private change(parts: readonly Part[]): void {
    this.past.update((past) => [...past.slice(1 - HISTORY), this.step()]);
    this.future.set([]);
    this.parts.set(parts);
    this.dirty.set(true);
  }

  private step(): Step {
    return { parts: this.parts(), index: this.index(), selected: this.selected() };
  }

  undo(): void {
    this.travel(this.past, this.future);
  }

  redo(): void {
    this.travel(this.future, this.past);
  }

  private travel(from: typeof this.past, to: typeof this.past): void {
    const step = from().at(-1);
    if (step) {
      from.update((list) => list.slice(0, -1));
      to.update((list) => [...list, this.step()]);
      this.parts.set(step.parts);
      this.index.set(step.index);
      this.selected.set(step.selected);
      this.dirty.set(true);
    }
  }

  /** Remplace les remarques, en gardant ce qui a été réparé à la lecture. */
  private review(xml: string, issues: Issue[]): void {
    this.parts.update((parts) =>
      parts.map((part) =>
        part.xml === xml ? { ...part, issues: [...part.issues.filter((i) => i.fixed), ...issues] } : part,
      ),
    );
  }

  // --- Mise en page et fichiers ------------------------------------------------

  arrange(patch: Partial<Layout>): void {
    this.layout.update((layout) => ({ ...layout, ...patch }));
    this.dirty.set(true);
  }

  async save(choose = false): Promise<void> {
    await this.messages.quietly(async () => {
      const parts = this.parts();
      if (await this.backend.saveParts(parts, this.layout(), choose)) {
        this.dirty.set(this.parts() !== parts);
        this.messages.tell((t) => t.messages.saved);
      }
    });
  }

  /** Exporte la partie affichée, ou toutes dans un dossier. */
  async export(format: ScoreFormat, all = false): Promise<void> {
    await this.messages.quietly(async () => {
      const wanted = all ? this.parts() : [this.part()!];
      const layout = this.layout();
      const outputs = [];
      for (const part of wanted) {
        const { pages } =
          format === 'pdf' ? await this.engraver.pages(part.xml, heading(part), layout) : { pages: [] };
        outputs.push({ part, pages });
      }
      const name = await this.backend.exportScores(outputs, format, layout.paper);
      if (name) {
        this.messages.tell(({ messages }) =>
          outputs.length > 1 ? messages.allReady(outputs.length, name) : messages.ready(name),
        );
      }
    });
  }
}

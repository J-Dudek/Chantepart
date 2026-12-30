#!/usr/bin/env python3
"""Prépare les sons d'instruments à partir d'enregistrements libres.

    git clone https://github.com/sgossner/VSCO-2-CE          (CC0)
    git clone https://github.com/nbrosowsky/tonejs-instruments   (saxophone, CC BY 3.0)
    scripts/sons.py VSCO-2-CE tonejs-instruments

Demande numpy, soundfile et ffmpeg. Écrit crates/chantepart-core/sons.
Chaque note est rognée, égalisée et bouclée ; toutes celles d'un instrument sont mises bout
à bout dans un seul fichier, décrit par sons.json.
"""

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
import soundfile as sf

RATE = 44_100
LONGEST = 4.2  # secondes gardées par note
GAP = 0.05
LEVEL = 0.12  # niveau efficace de la tenue

# banque : (dossier, motif des notes douces, motif des notes fortes)
BANKS = {
    "clarinette": ("Woodwinds/Clarinet/susLong", "_v1_", "_v3_"),
    "flute": ("Woodwinds/Flute/susvib", None, "_v1_1"),
    "flute-droite": ("Woodwinds/Flute/susNV", None, r"_v[23]_|C6_v1"),
    "hautbois": ("Woodwinds/Oboe/Vib", "_v1_", "_v3_"),
    "basson": ("Woodwinds/Bassoon/vib", "_v1_", "_v2_1"),
    "trompette": ("Brass/Trumpet/susvib", "_v1_", r"_(F2|A2|C3)_v1|_(D#3|F3|G3|A#3|D4|F4|A4|C5)_v2"),
    "cor": ("Brass/F Horn/sus", "_v2_", r"_v3_|[DF]4_v1"),
    "trombone": ("Brass/Tenor Trombone/sus", "_v2_", "_v3_"),
    "tuba": ("Brass/Tuba/sus", "_v1_", "_v2_"),
    "violon": ("Strings/Solo Violin/Arco Vib", "_p", "_f"),
    "alto": ("Strings/Viola Section/susvib", "_v1_", "_v2_"),
    "violoncelle": ("Strings/Cello Section/susvib", "_v1_", "_v3_"),
    "saxophone": (None, None, r"^(Cs3|E3|G3|As3|Cs4|E4|G4|As4|Cs5|E5|G5|A5)$"),
}


def pitch(x: np.ndarray) -> float:
    """Hauteur MIDI de la tenue, par autocorrélation."""
    found = []
    for place in np.linspace(0.25, 0.6, 7):
        start, width = int(len(x) * place), int(RATE * 0.12)
        s = x[start : start + 2 * width]
        spectrum = np.fft.rfft(s - s.mean(), 8 * width)
        curve = np.fft.irfft(abs(spectrum) ** 2)[:width]
        curve /= curve[0] * np.linspace(1, 0.5, width)
        low = np.argmax(curve < 0.5)
        k = low + int(np.argmax(curve[low:] > 0.93 * curve[low:].max()))
        while curve[k + 1] > curve[k]:
            k += 1
        a, b, c = curve[k - 1 : k + 2]
        found.append(RATE / (k + 0.5 * (a - c) / (a - 2 * b + c)))
    return 69 + 12 * np.log2(np.median(found) / 440)


def envelope(x: np.ndarray, width: float = 0.01) -> np.ndarray:
    n = int(RATE * width)
    return np.sqrt(np.convolve(x**2, np.ones(n) / n, "same"))


def loop(x: np.ndarray, period: float) -> tuple[np.ndarray, int, int]:
    """Cherche deux instants qui se ressemblent, puis fond l'un dans l'autre."""
    fade = int(0.18 * RATE)
    window = int(0.06 * RATE)
    end = len(x) - fade
    level = envelope(x, 0.08)
    best = (-1.0, 0, 0)
    for stop in range(end - int(0.7 * RATE), end - window, int(0.05 * RATE)):
        tail = x[stop : stop + window]
        for guess in range(int(1.0 * RATE), stop - int(0.8 * RATE), int(0.02 * RATE)):
            # Calage fin, sur une période.
            span = int(period) + 2
            area = x[guess : guess + window + span]
            score = np.correlate(area, tail, "valid")
            power = np.sqrt(np.convolve(area**2, np.ones(window), "valid") * (tail**2).sum())
            k = int(np.argmax(score / (power + 1e-9)))
            match = score[k] / (power[k] + 1e-9)
            match -= abs(np.log(level[guess + k] / level[stop])) * 0.5
            if match > best[0]:
                best = (float(match), guess + k, stop)
    _, start, stop = best
    # Le son qui précède `start` remplace peu à peu celui qui précède `stop`.
    ramp = np.linspace(0, np.pi / 2, fade)
    out = x[:stop].copy()
    likeness = max(best[0], 0)
    mix_in, mix_out = np.sin(ramp) ** (2 - (1 - likeness)), np.cos(ramp) ** (2 - (1 - likeness))
    out[stop - fade : stop] = out[stop - fade : stop] * mix_out + x[start - fade : start] * mix_in
    return out, start, stop


def prepare(path: Path) -> tuple[np.ndarray, float, int, int]:
    x, rate = sf.read(path)
    x = x if x.ndim == 1 else x.mean(1)
    if rate != RATE:
        x = np.interp(np.arange(0, len(x), rate / RATE), np.arange(len(x)), x)
    spectrum = np.fft.rfft(x)
    hz = np.fft.rfftfreq(len(x), 1 / RATE)
    x = np.fft.irfft(spectrum / (1 + (25 / np.maximum(hz, 1e-3)) ** 4), len(x))
    midi = pitch(x)
    level = envelope(x)
    steady = np.median(level[int(0.3 * RATE) : int(1.5 * RATE)])
    x = x[max(0, int(np.argmax(level > 0.12 * steady)) - int(0.004 * RATE)) :][: int(6 * RATE)]
    # Certaines notes enflent lentement : on aplanit, sans toucher au vibrato.
    slow = envelope(np.pad(x, int(0.2 * RATE), "edge"), 0.4)[int(0.2 * RATE) : -int(0.2 * RATE)]
    x = x * np.clip(np.median(slow) / np.maximum(slow, 1e-6), 0.5, 5) ** 0.8
    # Les attaques très progressives font paraître la note en retard : on les abrège.
    level = envelope(x)
    steady = np.median(level[int(0.3 * RATE) : int(2 * RATE)])
    full = int(np.argmax(level > 0.7 * steady))
    start, fade = 0, 0.003
    if full > 0.12 * RATE:
        start, fade = full - int(0.08 * RATE), 0.04
    x = x[start : start + int(LONGEST * RATE)]
    # On s'arrête avant que la note ne s'éteigne.
    alive = np.nonzero(envelope(x, 0.1) > 0.4 * steady)[0]
    x = x[: alive[-1]]
    period = RATE / (440 * 2 ** ((midi - 69) / 12))
    x, a, b = loop(x, period)
    x *= LEVEL / np.sqrt((x[a:b] ** 2).mean())
    x[: int(fade * RATE)] *= np.linspace(0, 1, int(fade * RATE))
    return x, midi, a, b


def main() -> None:
    vsco, sax = map(Path, sys.argv[1:3])
    target = Path(__file__).resolve().parent.parent / "crates/chantepart-core/sons"
    target.mkdir(exist_ok=True)
    index = {}
    for bank, (folder, soft, loud) in BANKS.items():
        source = vsco / folder if folder else sax / "samples/saxophone"
        zones, sound = [], []
        place = 0
        for layer, pattern in (("doux", soft), ("fort", loud)):
            if pattern is None:
                continue
            for path in sorted(source.glob("*.wav")):
                if not re.search(pattern + ("$" if pattern in ("_p", "_f") else ""), path.stem):
                    continue
                x, midi, a, b = prepare(path)
                peak = abs(x).max()
                if peak > 0.98:
                    x *= 0.98 / peak
                zones.append(
                    {
                        "layer": layer,
                        "pitch": round(float(midi), 3),
                        "start": place,
                        "loopStart": place + a,
                        "loopEnd": place + b,
                    }
                )
                sound += [x, np.zeros(int(GAP * RATE))]
                place += len(x) + int(GAP * RATE)
        zones.sort(key=lambda z: (z["layer"], z["pitch"]))
        index[bank] = zones
        with tempfile.NamedTemporaryFile(suffix=".wav") as wav:
            sf.write(wav.name, np.concatenate(sound), RATE, subtype="PCM_24")
            out = target / f"{bank}.ogg"
            subprocess.run(
                ["ffmpeg", "-v", "error", "-y", "-i", wav.name, "-map_metadata", "-1"]
                + ["-fflags", "+bitexact", "-flags:a", "+bitexact"]
                + ["-c:a", "libvorbis", "-q:a", "5", str(out)],
                check=True,
            )
        print(f"{bank:14} {len(zones):3} notes, {place / RATE:5.0f} s, {out.stat().st_size / 1e6:.2f} Mo")
    lines = ",\n".join(
        f'  "{bank}": [\n' + ",\n".join(f"    {json.dumps(z)}" for z in zones) + "\n  ]"
        for bank, zones in index.items()
    )
    (target / "sons.json").write_text("{\n" + lines + "\n}\n")


if __name__ == "__main__":
    main()

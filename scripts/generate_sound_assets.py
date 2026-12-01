#!/usr/bin/env python3
"""Génère les assets audio YAOR (WAV PCM 24 bits, 48 kHz, mono).

Usage depuis la racine du dépôt : python3 scripts/generate_sound_assets.py
Dépendances : bibliothèque standard Python uniquement.
"""
from __future__ import annotations

import math
import pathlib
import struct
import wave

SAMPLE_RATE = 48_000
PEAK = 0.70
OUTPUT_DIR = pathlib.Path(__file__).resolve().parents[1] / "maquettes/sound-design/audio"


def note_sample(
    frequency: float,
    t: float,
    decay: float,
    attack: float,
    partials: tuple[float, ...],
    glide: tuple[float, float, float] | None = None,
) -> float:
    if t < 0:
        return 0.0
    current_frequency = frequency
    if glide is not None:
        start, end, duration = glide
        current_frequency = start + (end - start) * min(t / duration, 1.0)
    envelope = 1.0 - math.exp(-t / max(attack, 1e-4))
    value = 0.0
    for harmonic, amplitude in enumerate(partials, start=1):
        tau = decay / (1.0 + 0.6 * (harmonic - 1))
        value += amplitude * math.exp(-t / tau) * math.sin(
            2 * math.pi * current_frequency * harmonic * t
        )
    return envelope * value


def render(notes: list[dict], duration: float) -> list[float]:
    count = int(duration * SAMPLE_RATE)
    buffer = [0.0] * count
    for note in notes:
        start_index = int(note["start"] * SAMPLE_RATE)
        for index in range(start_index, count):
            t = (index - start_index) / SAMPLE_RATE
            buffer[index] += note_sample(
                note["frequency"],
                t,
                note["decay"],
                note.get("attack", 0.008),
                note.get("partials", (1.0, 0.30, 0.12, 0.05)),
                note.get("glide"),
            )
    maximum = max((abs(sample) for sample in buffer), default=0.0) or 1.0
    buffer = [sample * PEAK / maximum for sample in buffer]
    fade_samples = int(0.012 * SAMPLE_RATE)
    for index in range(fade_samples):
        gain = index / fade_samples
        buffer[index] *= gain
        buffer[-1 - index] *= gain
    return buffer


def write_pcm24(path: pathlib.Path, samples: list[float]) -> None:
    with wave.open(str(path), "wb") as output:
        output.setnchannels(1)
        output.setsampwidth(3)
        output.setframerate(SAMPLE_RATE)
        frames = bytearray()
        for sample in samples:
            value = max(-8_388_608, min(8_388_607, round(sample * 8_388_607)))
            frames.extend(struct.pack("<i", value)[:3])
        output.writeframes(frames)


SOUNDS = {
    "demarrage-session-01.wav": (0.95, [
        {"start": 0.00, "frequency": 220.00, "decay": 0.55, "attack": 0.020},
        {"start": 0.18, "frequency": 329.63, "decay": 0.62, "attack": 0.020},
        {"start": 0.18, "frequency": 110.00, "decay": 0.50,
         "attack": 0.030, "partials": (1.0, 0.15)},
    ]),
    "notification-normale-01.wav": (0.38, [
        {"start": 0.00, "frequency": 523.25, "decay": 0.16, "attack": 0.006},
    ]),
    "notification-critique-01.wav": (0.55, [
        {"start": 0.00, "frequency": 659.25, "decay": 0.15, "attack": 0.006},
        {"start": 0.16, "frequency": 523.25, "decay": 0.22, "attack": 0.006},
        {"start": 0.16, "frequency": 130.81, "decay": 0.20,
         "attack": 0.010, "partials": (1.0, 0.12)},
    ]),
    "erreur-action-01.wav": (0.30, [
        {"start": 0.00, "frequency": 98.00, "decay": 0.11, "attack": 0.005,
         "partials": (1.0, 0.25, 0.08), "glide": (98.0, 82.0, 0.30)},
    ]),
    "alimentation-branchement-01.wav": (0.26, [
        {"start": 0.00, "frequency": 440.00, "decay": 0.09, "attack": 0.005},
        {"start": 0.07, "frequency": 659.25, "decay": 0.13, "attack": 0.005},
    ]),
}


def main() -> None:
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    for filename, (duration, notes) in SOUNDS.items():
        write_pcm24(OUTPUT_DIR / filename, render(notes, duration))
        print(f"Généré : {OUTPUT_DIR / filename} ({duration:.2f} s)")


if __name__ == "__main__":
    main()

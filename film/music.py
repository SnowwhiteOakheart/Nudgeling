"""Background music for the films, made by MiniMax-Music3 on the own computer.

    <Music3>/.venv/Scripts/python.exe film/music.py <Music3> dist/film/tour/music [wide|tall] [seed]

<Music3> is the folder of the model with its `studio_worker.py`. Start it from there (it looks for its models
where it is started) with PYTHONUTF8=1. `wide` is calm, for long films; `tall` is lively, for shorts.
Its licence allows advertising, but machine-made content has to be named as such where it is published.
"""

import os
import shutil
import sys
import wave
from pathlib import Path

os.environ["HF_HUB_OFFLINE"] = "1"
sys.dont_write_bytecode = True
sys.path.insert(0, sys.argv[1])

import numpy
import studio_worker
import torch

GIB = 1024**3

NO_VOICE = "Vocal Details: no vocals, purely instrumental. "
# The more sections, the longer the piece.
PIECES = {
    "wide": (
        "Global Metadata: instrumental lo-fi chillhop, cozy and playful, 84 BPM, D major, warm and light-hearted, "
        "background music for a friendly software video, clean soft mix. " + NO_VOICE + "Arrangement: soft electric "
        "piano chords, plucked kalimba and music box melody, round upright bass, brushed drums, gentle vinyl warmth, "
        "steady energy, no drops.",
        "Intro Instrumental Verse Instrumental Chorus Instrumental Verse Solo Chorus Instrumental Bridge Instrumental Chorus Outro",
        130.0,
        21,
    ),
    "tall": (
        "Global Metadata: instrumental upbeat electro-pop, cute and cheerful, 112 BPM, G major, bright and bouncy, "
        "background music for a short social video. " + NO_VOICE + "Arrangement: marimba and pizzicato strings hook "
        "from the first second, finger snaps, light claps, bouncy synth bass, soft kick, sparkling bells.",
        "Intro Instrumental Chorus Instrumental Solo Chorus Outro",
        80.0,
        22,
    ),
}


def save(audio, rate, path):
    """The model's own way needs a library that is not everywhere."""
    sound = numpy.atleast_2d(audio.detach().float().cpu().numpy().squeeze()).clip(-1, 1)
    with wave.open(path, "wb") as file:
        file.setnchannels(sound.shape[0])
        file.setsampwidth(2)
        file.setframerate(rate)
        file.writeframes((sound.T * 32767).astype("<i2").tobytes())


out = Path(sys.argv[2]).resolve()
free, whole = torch.cuda.mem_get_info()
used = whole - free
wanted = sys.argv[3:4] or list(PIECES)
studio_worker.save_audio = save
studio_worker.OUTPUTS_DIR = out / "takes"
for name in wanted:
    prompt, sections, seconds, seed = PIECES[name]
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else seed
    studio_worker.run_generate(
        {
            "prompt": prompt,
            "lyrics": "\n\n".join(f"[{section}]" for section in sections.split()),
            "max_audio_duration": seconds,
            "seed": seed,
            # Only what is free: beside a running Nudgeling it would spill over and crawl.
            "vram_reserve_gib": (used + 1.5 * GIB) / GIB,
        }
    )
    take = max(studio_worker.OUTPUTS_DIR.glob(f"*_seed{seed}"))
    shutil.copy(take / "audio.wav", out / f"{name}.wav")

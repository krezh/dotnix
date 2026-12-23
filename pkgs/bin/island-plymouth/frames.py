"""Draws the splash: island's glass square on black with its light running round it."""

import sys
from concurrent.futures import ProcessPoolExecutor
from math import ceil, exp
from pathlib import Path

import numpy as np
from PIL import Image

RATE = 50
LAYOUT = (1600, 900)
MIDDLE = (800, 430)
HALF = 48
ROUND = 20
REACH = 126
GLASS = np.array([0.17, 0.17, 0.25])
RIM = np.array([0.8, 0.84, 0.96])
SKY = np.array([0.537, 0.863, 0.922])
LAP = 2.4
START = 0.4325
BEAM = 0.3
GROWS_FROM = 0.7
ENTERS = 1.2


def smoothstep(low, high, value):
    share = np.clip((value - low) / (high - low), 0, 1)
    return share * share * (3 - 2 * share)


def unit(vector):
    return np.array(vector) / np.linalg.norm(vector)


def distance(x, y, half):
    across, down = np.abs(x) - half + ROUND, np.abs(y) - half + ROUND
    outside = np.hypot(np.maximum(across, 0), np.maximum(down, 0))
    return outside + np.minimum(np.maximum(across, down), 0) - ROUND


def glass(x, y, half, pixel):
    """As `splash` in island's `gpu/backdrop.rs`."""
    d = distance(x, y, half)
    step = 0.75
    lean = [
        (distance(x + step, y, half) - distance(x - step, y, half)) / (2 * step),
        (distance(x, y + step, half) - distance(x, y - step, half)) / (2 * step),
    ]
    bend = np.clip(1 + d / 26, 0, 1)
    facing = np.stack(
        [lean[0] * bend, lean[1] * bend, np.sqrt(np.maximum(1 - bend**2, 0)) + 0.02], -1
    )
    facing /= np.linalg.norm(facing, axis=-1, keepdims=True)
    shine = 0.3 * np.maximum(facing @ unit([-0.35, -0.62, 0.7]), 0) ** 46
    under = 0.105 * np.maximum(facing @ unit([0.3, 0.8, 0.45]), 0) ** 5
    rim = (1 - smoothstep(0, 1.6, np.abs(d + 0.9))) * (0.216 + 0.5 * np.maximum(-lean[1], 0))
    body = 0.92 * (0.72 + 0.28 * facing[..., 2] - 0.22 * lean[1] * bend)
    lit = (
        GLASS * (body + 0.126 * bend**3 + under)[..., None]
        + 0.85 * shine[..., None]
        + (RIM * 0.65 + GLASS * 0.35) * rim[..., None]
        + np.array([0.067, 0.067, 0.106]) * 0.02
    )
    inside = np.clip(0.5 - d / pixel, 0, 1)
    halo = 0.06 * np.exp(-np.maximum(d, 0) / 34) * (1 - inside)
    return lit * inside[..., None] + GLASS * halo[..., None]


def along(x, y, half):
    """How far round the edge a place is, clockwise from the start of the top one."""
    flat = half - ROUND
    side, arc = 2 * flat, np.pi / 2 * ROUND
    turn = np.arctan2(np.abs(x) - flat, np.abs(y) - flat) * ROUND
    corner = np.select(
        [(x > 0) & (y < 0), x > 0, y > 0],
        [side + turn, 2 * side + 2 * arc - turn, 3 * side + 2 * arc + turn],
        4 * side + 4 * arc - turn,
    )
    edge = np.where(
        half - np.abs(y) < half - np.abs(x),
        np.where(y < 0, x + flat, 2 * side + 2 * arc + flat - x),
        np.where(x > 0, side + arc + y + flat, 3 * side + 3 * arc + flat - y),
    )
    cornered = (np.abs(x) > flat) & (np.abs(y) > flat)
    return np.where(cornered, corner, edge) / (4 * side + 4 * arc)


def light(x, y, half, head):
    behind = (head - along(x, y, half)) % 1
    lit = np.where(behind < BEAM, 1 - np.abs(2 * behind / BEAM - 1), 0)
    off = np.abs(distance(x, y, half) + 0.6)
    line = (1 - smoothstep(0.5, 2.3, off)) * 0.95
    glow = (line + np.exp(-off / 7) * 0.3 + np.exp(-off / 30) * 0.14) * lit
    core = 0.35 * glow * (1 - smoothstep(0, 2, off))
    return SKY * glow[..., None] + core[..., None]


def grown(seconds):
    """How far island's own spring has come, one as good as critically damped."""
    speed = 7.75
    return 1 - exp(-speed * seconds) * (1 + speed * seconds)


class Screen:
    def __init__(self, width, height):
        self.scale = min(width / LAYOUT[0], height / LAYOUT[1])
        middle = [
            side / 2 + (at - whole / 2) * self.scale
            for side, at, whole in zip((width, height), MIDDLE, LAYOUT)
        ]
        reach = (HALF + REACH) * self.scale
        self.corner = [int(at - reach) for at in middle]
        across, down = (
            np.arange(first, ceil(at + reach) + 1) + 0.5 for first, at in zip(self.corner, middle)
        )
        spots = np.meshgrid(across, down)
        self.x, self.y = ((spot - at) / self.scale for spot, at in zip(spots, middle))
        noise = 52.9829189 * ((spots[0] * 0.06711056 + spots[1] * 0.00583715) % 1)
        self.grain = noise[..., None] % 1 - 0.5

    def draw(self, path, seconds=None):
        if seconds is None:
            color = glass(self.x, self.y, HALF, 1 / self.scale)
        else:
            half = HALF * (GROWS_FROM + (1 - GROWS_FROM) * grown(seconds))
            color = glass(self.x, self.y, half, 1 / self.scale)
            busy = smoothstep(0, 1, (seconds - 0.2) / 0.3)
            color += light(self.x, self.y, half, START + seconds / LAP) * busy
            color = np.minimum(color, 1) * smoothstep(0, 1, seconds / 0.35)
        shown = np.clip(np.rint(color * 255 + self.grain), 0, 255).astype(np.uint8)
        Image.fromarray(shown).save(path, optimize=True)


def draw(job):
    size, name, seconds, folder = job
    Screen(*size).draw(folder / f"{name}.png", seconds)


def main(out, *sizes):
    jobs = []
    enters, lap = round(ENTERS * RATE), round(LAP * RATE)
    for size in sizes:
        folder = Path(out) / size
        folder.mkdir(parents=True)
        screen = tuple(int(side) for side in size.split("x"))
        jobs.append((screen, "still", None, folder))
        jobs += [(screen, f"enter-{at}", at / RATE, folder) for at in range(enters)]
        jobs += [(screen, f"lap-{at}", ENTERS + at / RATE, folder) for at in range(lap)]
    with ProcessPoolExecutor() as pool:
        list(pool.map(draw, jobs, chunksize=4))


if __name__ == "__main__":
    main(*sys.argv[1:])

"""Redraw the eye emoji (U+1F441, and its Private Use twin U+E171) in crates/app/pkg/appfont-emoji.ttf
as a plain outline eye with a solid pupil: the mark in front of a video card's view count
("👁 24M"), where Noto Emoji's detailed eye read as a blot at the card's 20 px.

    python tools/simple-eye.py

Run once on the shipped font (running it again draws the same glyph). Needs fontTools.
"""
import math
import os

from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FONT = os.path.join(ROOT, 'crates', 'app', 'pkg', 'appfont-emoji.ttf')

# Noto Emoji's own box for the eye (units per em 2048): advance 2600, ink 140..2460 x -140..1540.
LEFT, RIGHT, MID = 160, 2440, 700
CX = (LEFT + RIGHT) // 2
HALF = 600          # how far the lids reach above and below the middle line
STROKE = 150        # the lids' thickness, about 1.5 px at 20 px
CORNER = 230        # the inner outline starts this far in from each corner
PUPIL = 330         # the pupil's radius


def almond(pen, left, right, half, clockwise):
    # A quadratic's peak is half way to its control point.
    top, bottom = (CX, MID + 2 * half), (CX, MID - 2 * half)
    pen.moveTo((left, MID))
    if clockwise:
        pen.qCurveTo(top, (right, MID))
        pen.qCurveTo(bottom, (left, MID))
    else:
        pen.qCurveTo(bottom, (right, MID))
        pen.qCurveTo(top, (left, MID))
    pen.closePath()


def circle(pen, cx, cy, r, clockwise):
    # Eight off-curve points on a circle of r / cos(22.5°): their midpoints lie on the circle.
    k = r / math.cos(math.pi / 8)
    angles = [i * math.pi / 4 for i in range(8)]
    if clockwise:
        angles = [-a for a in angles]
    pen.qCurveTo(*[(round(cx + k * math.cos(a)), round(cy + k * math.sin(a))) for a in angles], None)
    pen.closePath()


def main():
    font = TTFont(FONT)
    name = font.getBestCmap()[0x1F441]
    pen = TTGlyphPen(font.getGlyphSet())
    almond(pen, LEFT, RIGHT, HALF, clockwise=True)
    almond(pen, LEFT + CORNER, RIGHT - CORNER, HALF - STROKE, clockwise=False)
    circle(pen, CX, MID, PUPIL, clockwise=True)
    glyph = pen.glyph()
    font['glyf'][name] = glyph
    glyph.recalcBounds(font['glyf'])
    adv, _ = font['hmtx'][name]
    font['hmtx'][name] = (adv, glyph.xMin)
    font.save(FONT)
    print(f'redrew {name} in {FONT}')


if __name__ == '__main__':
    main()

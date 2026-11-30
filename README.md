# slicy-drawer

A tiny terminal editor for unicode-art built from half-cell "slice" glyphs
([Symbols for Legacy Computing](https://en.wikipedia.org/wiki/Symbols_for_Legacy_Computing)).
The canvas is infinite; the glyph set is strict and generated at build time.

![editor](assets/main.png)

## Usage

```bash
slicy-drawer [file]   # open a file or start an empty sheet
```

Art is saved as a strict rectangle (content bounds + padding) either in ANSI
with truecolor, or as a single-line JSON string for a
[fastfetch](https://github.com/fastfetch-cli/fastfetch) config
(`logo.type = "data-raw"`). Requires a truecolor terminal.

## Controls

| Keys | Action |
|---|---|
| `←↑↓→` | move the cursor |
| `Shift+←↑↓→` | jump by a third of the screen |
| `Q` / `Z` | left slice −1 / +1 |
| `E` / `C` | right slice −1 / +1 |
| `S` | flip the baseline (b ↔ u) |
| `R` | reset the glyph under the cursor |
| `G` | color: custom RGB + palette of used colors |
| `F` | paint the glyph under the cursor |
| `P` | blank padding on save |
| `Esc` | menu: save / load / quit |
| `?` | this help |
| `Ctrl+C` | quit without saving |

![help](assets/help.png)

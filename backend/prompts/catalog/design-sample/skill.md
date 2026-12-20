---
name: design-sample
description: Use when the user asks for a design, a mockup or a sample of a screen, or when a task gives the app a new look that the user did not describe.
---

# Showing a design first

The aim: the user sees what they will get while it is still cheap to change. So the sample has to look like the real app.

1. Find the code of the screen and the theme with `search`, and use their colours, sizes, fonts and texts.
2. Draw an SVG file outside the source folders, for example in `.build/`. For a change, put "now" and "new" side by side.
3. Include the states that could change the user's mind: often empty, many, selected, error, light and dark.
4. Show it with `![what it is](path)`, say in a few lines what changes, and ask with `ask` whether to build it.
5. Their yes settles the design: build it as shown, then build, test and look at the result.

To look at the SVG yourself, make a PNG with headless Chrome at the SVG's own size (`--window-size=W,H --screenshot`). `qlmanage` makes square thumbnails, which cut off wide pictures.

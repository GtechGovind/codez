---
name: design-sample
description: Use when the user asks for a design, a mockup or a sample of a screen before it is built, or when a change alters how the app looks.
---

# Showing a design first

1. Read the code that draws the screen and the theme (colours, sizes, fonts), so the sample looks like the real app.
2. Draw the sample as an SVG file outside the source folders, for example in `.build/`. Use the real colours and text of the app, at real size.
   Show that SVG file itself: the chat draws it whole. If you need a PNG, to look at it yourself, make it with headless
   Chrome at the SVG's own width and height (`--window-size=W,H --screenshot`), and check that both sizes are equal.
   Never use `qlmanage`: it makes square thumbnails and cuts the sides off a wide picture.
3. Show it next to what is there now when it is a change: "now" and "new", side by side, with a few short notes on what changes and why.
4. Cover the states that matter: empty, one item, many, selected, hover, error, light and dark if the app has both.
5. Show the picture in your reply with `![what it is](path)`, say in a few lines what you propose, and ask whether to build it. Stop there.
6. After the user agrees, build it as shown, and follow the changes they asked for. Then check it for real: build, test, and if you can, look at it.

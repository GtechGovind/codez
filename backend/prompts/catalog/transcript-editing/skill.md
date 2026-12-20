---
name: transcript-editing
description: Use when the context is getting full, or the user asks to shorten, clean or change this conversation's transcript.
---

# Editing your transcript

The aim: a shorter conversation that still holds everything the work needs. It is the JSON file named at the end of your prompt, and the next request sends your version of it.

1. Read it with a small script (python3 or jq), because it can be larger than your context.
2. Shorten what is finished: long outputs, old file contents, reports. Put a short summary of what mattered in their place, so that the thread stays clear.
3. Leave the user's messages, the decisions, what is still open and the last few turns as they are.
4. Keep the format, or the provider refuses the file: the structure of `messages`, the value of `revision`, and one output after each id in `tool_calls`.
5. Write a new file and move it over the old one, so that a half-written file is never read.

If the provider refuses your version, Codez goes back to the last good one and tells you why.

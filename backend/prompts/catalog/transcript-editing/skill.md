---
name: transcript-editing
description: Use when the context is getting full, or the user asks to shorten, clean or change this conversation's transcript.
---

# Editing your transcript

Your conversation is the JSON file named in the prompt. The next request sends your version of it.

1. Read it with a small script (python3 or jq), not with cat: it can be large.
2. Keep its JSON structure: `revision` and `messages`. Do not change `revision`.
3. Keep every tool call together with its output: an assistant message with `tool_calls` must be followed by one output for each call id. A call without its output makes the provider refuse every request.
4. Good to remove or shorten: long command outputs that are done with, old file contents, reports that are already summed up. Replace a long text with a short summary of what mattered, rather than dropping the message.
5. Keep: the user's messages, decisions, what is still open, and the last few turns as they are.
6. Write the file in one step (write a new file, then move it over the old one).

If the provider refuses the edited transcript, Codez goes back to the last good one and tells you why.

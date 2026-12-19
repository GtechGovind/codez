# How it works

Codez is one loop and five small tools, built around `bash`.

```mermaid
flowchart LR
    You -->|task| Loop
    Loop -->|transcript| AI
    AI -->|commands| Bash
    Bash -->|output| Loop
    AI -->|answer| You
```

## One task, step by step

1. Your message is added to the transcript.
2. The session is saved. If the transcript was edited, the edit is taken in first.
3. The transcript goes to the model, and the reply streams in.
4. If the reply has no commands and no message of yours is waiting, it is the answer, and the task is done.
5. Otherwise each command runs in your folder, and its output is added to the transcript. Commands that only
   read run up to 4 at a time.
6. A message you sent while it worked is added now, so the model reads it at this step.
7. Back to step 2.

If you stop a task, the running commands are stopped and keep what they printed, its servers in the background
are stopped too, and a message that was still waiting goes back into the box.

## Why so few tools

`bash` can already read, write, search, build and test, with every program you have installed. Next to it there
are only `search` (the project index), `remember` (notes for later sessions), `process` (servers in the background)
and `agent` (subchats). Few tools mean a short prompt: 2,102 tokens before your message. The rest of the window is
for your code.

## Skills

A skill is a file with the know-how for one kind of work, such as writing a commit. The prompt only lists the
skills, one line each, and the agent reads the whole file when a task needs it. So the prompt stays short, and you
can teach the agent your own ways of working.

- The built-in skills are written to `catalog/<name>/skill.md` in the Codez folder (`.codez` in your home
  folder). Add a folder with a `skill.md` there for a skill of your own.
- A project can have its own in `.codez/catalog/<name>/skill.md` inside the project. They are listed first.

## The project index

Each folder gets a small index on disk, built with no AI: the code, its links, the text of documents, and the
notes the agent keeps. Every session starts with a map of it. See [The project index](Project-Index).

## Why it is cheap

- The conversation is cached at the provider, so each turn pays the full price only for what is new.
- Long output is cut to the output limit before it reaches the model. The rest stays in a file.
- The model can drop what it no longer needs from its own transcript.

## The code

| Part | What it does |
|---|---|
| `backend/` | The agent as a library with no user interface: loop, sessions, providers, tools, project index |
| `frontend/` | The window, built with [GPUI](https://gpui.rs). It only shows what the backend does |
| `.context/` | The domain model, the architecture, and a story with its tests for every feature |

The window depends on the backend, never the other way around. The backend starts a task and sends events
(text, commands, output, usage) that the window shows.

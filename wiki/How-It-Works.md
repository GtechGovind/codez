# How it works

Codez is one loop and five small tools, built around `bash`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GtechGovind/codez/main/docs/images/architecture-dark.svg">
  <img src="https://raw.githubusercontent.com/GtechGovind/codez/main/docs/images/architecture-light.svg" alt="The architecture of Codez: the GPUI window calls the codez-backend library and shows its events. The backend runs the agent loop, schedules the tools, keeps the project index and the sessions, and talks to AI providers, Ollama, your machine and your disk.">
</picture>

Codez is two Rust crates in one process. `codez-app` is the window, built with [GPUI](https://gpui.rs): it only
shows things. `codez-backend` is the whole agent as a library with no user interface. The window calls `Backend`
(send, add to the task, take back, stop, retry, sessions, settings, keys), and the backend answers with a stream of
events (text, commands, their output, usage, messages read, subchats, and the end of the task).

```mermaid
sequenceDiagram
    autonumber
    actor You
    participant App as Window (GPUI)
    participant Agent as Agent loop
    participant AI as Model provider
    participant Tools as Tools (bash, search, process, agent)
    You->>App: task, pictures, files
    App->>Agent: Backend::send
    loop until a reply has no tool calls
        Agent->>Agent: save, take in transcript edits and waiting messages
        Agent->>AI: prompt + transcript (cached)
        AI-->>App: text streams in
        AI-->>Agent: tool calls
        Agent->>Tools: reads 4 at a time, writes one by one
        opt a big task
            Tools-)Tools: agent starts up to 6 subchats, each with its own loop
        end
        Tools-->>App: live output
        Tools-->>Agent: output, start and end within 16 KB
        You-)Agent: a message sent while it works waits for the next step
    end
    Agent-->>App: Done, with the answer and its usage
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

Every step and branch, with the function that does it, is drawn in [Task flow](Task-Flow).

## Under the hood

| Part | Where | What it does |
|---|---|---|
| `Backend` | `backend/src/backend.rs` | One task per session, each with its stop token. Messages sent while it works wait in a queue. A panic still ends the task as failed |
| Agent loop | `backend/src/agent.rs` | Save, take in edits and waiting messages, stream the reply, run the tools, repeat |
| Tool scheduler | `backend/src/tools/read_only.rs` | A `bash` command runs beside others only if every part is a known reading program, with nothing redirected or sent to the background |
| `bash` | `backend/src/tools/bash.rs` | Its own process group (a Job Object on Windows). Output goes to a file, never a pipe, and a timeout kills the whole tree |
| Output | `backend/src/tools/output.rs` | The model reads the start and the end within 16 KB. The middle is never loaded, so gigabytes are safe |
| `process` | `backend/src/tools/background.rs` | Up to 8 servers or watchers per session, which outlive the task |
| `agent` | `backend/src/tools/team.rs` | Up to 6 subchats at once, each a session with its own loop. Only the parent leads them |
| LLM layer | `backend/src/llm/` | One client for every provider through genai. Streams, retries from 1 to 16 seconds and honours `retry-after`, plans the prompt cache, loads the models of each provider, and counts every turn |
| Project index | `backend/src/project/` | Symbol chunks without a parser, imports and links, document text, in one SQLite file. BM25 search that follows the code graph |
| Sessions | `backend/src/session/` | Plain JSON. A transcript edit is on trial until the provider accepts it, and rolls back if refused |
| Bridge | `frontend/src/bridge.rs` | Between GPUI and tokio. Events arrive in batches: one redraw per batch |

## Why so few tools

`bash` can already read, write, search, build and test, with every program you have installed. Next to it there
are only `search` (the project index), `remember` (notes for later sessions), `process` (servers in the background)
`agent` (subchats) and `ask` (a question with choices, which ends the task until you answer). Few tools mean a
short prompt: about 2,600 tokens before your message. The rest of the window is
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

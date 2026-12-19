# Domain model

The code for these lives in `backend/src/domain/`. It is plain data with simple rules: no files, no
network, no AI library.

| Word | Meaning |
|---|---|
| **Session** | One conversation about one project folder |
| **Transcript** | The messages of a session, in order. This is all the AI sees |
| **Message** | One entry in the transcript: from the **user**, from the **assistant** (the AI), or the **output** of a tool call |
| **Tool call** | A request from the assistant to run a tool: `bash`, `search` or `remember` |
| **Project index** | The chunks of a project's files, kept on disk for `search` and the project map. Built with no AI |
| **Task** | Everything that happens from one user message to the final answer |
| **Turn** | One request to the AI and the tool calls it asked for. A task is one or more turns |
| **Task end** | How the last task ended: done, stopped or failed, and what it took |
| **Usage** | Turns, commands, tokens, cost and time of a session so far, also for each model |
| **Event** | Something the app can show while a task runs |
| **Settings** | What the user can change: model, endpoint, limits |

```
Session
├─ SessionInfo     id, folder, title, model, marks (pinned, archived), parent (of a subchat), dates, last TaskEnd, Usage
└─ Transcript
   └─ Message      User | Assistant (text + ToolCalls) | Output
```

## One task, step by step

1. The user's message is added to the transcript.
2. The session is saved. If the transcript file was edited, the edit is taken in first.
3. The transcript is sent to the AI. Its reply streams to the app as events.
4. No tool calls in the reply: save, and the task is done.
5. Otherwise each tool call runs and its output is added to the transcript, with a status line.
6. Back to step 2.

However the task ends, the session is saved with its task end. If the user stops it, the running command is
killed and keeps what it printed, and the commands after it get a note that they did not run.

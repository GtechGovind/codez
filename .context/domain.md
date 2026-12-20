# Domain model

The code for these lives in `backend/src/domain/`. It is plain data with simple rules: no files, no
network, no AI library. The project index, documents and library folders are in `backend/src/project/`, and
skills in `backend/src/catalog.rs`.

| Word | Meaning |
|---|---|
| **Session** | One conversation about one project folder |
| **Transcript** | The messages of a session, in order. This is all the AI sees |
| **Subchat** | A session that the agent started with the `agent` tool to do part of a task. It has a **parent**, works at the same time as the others, and gives its answer back to the parent |
| **Message** | One entry in the transcript: from the **user**, from the **assistant** (the AI), or the **output** of a tool call |
| **Attachment** | What the user adds to a message: a picture, a file or folder, a long paste or a web page. Pictures and PDFs are kept in the session's `attachments` folder, the rest as the text the AI saw |
| **Waiting message** | A message sent while a task runs. It waits and is read at the next step, without stopping the task |
| **Tool call** | A request from the assistant to run a tool: `bash`, `search`, `remember`, `process`, `agent` or `ask`. Calls that only read run at the same time |
| **Background process** | A command started with `bash` and `background: true`, such as a server. It belongs to the session and keeps running until it ends, the user stops it, or the app quits |
| **Project index** | The chunks of a project's files, the links between them, and the text of its documents, kept in `.codez/index.db` for `search` and the project map. Built with no AI |
| **Document** | A PDF, Word, PowerPoint or spreadsheet file, read as text into `.codez/docs/` so that `search` finds it |
| **Library folder** | A folder outside the project, listed in `.codez/library.txt`, that `search` covers too |
| **Question** | What the agent asks with the `ask` tool: 2 to 4 choices, the recommended one first, and why. It ends the task, and the user's next message is the answer |
| **Plan** | `plan.md` in the folder of a session: the goal, the decisions and the steps of a large task. Its subchats read it too |
| **Skill** | A `skill.md` with the know-how for one kind of work. The prompt only lists skills, and the agent reads one when a task needs it |
| **Task** | Everything that happens from one user message to the final answer |
| **Turn** | One request to the AI and the tool calls it asked for. A task is one or more turns |
| **Task end** | How the last task ended: done, stopped or failed, and what it took |
| **Custom provider** | A server the user added: a name, an address, a models endpoint, and the models they chose |
| **Model list** | The models a provider offers, as it told them last |
| **Balance** | What is left to use at a provider, as the provider tells it |
| **Usage** | Turns, commands, tokens, time and reported cost of a session so far, also for each model |
| **Event** | Something the app can show while a task runs |
| **Settings** | What the user can change: model, custom providers, chosen models, limits |

```
Session
├─ SessionInfo     id, folder, title, model, marks (pinned, archived), parent (of a subchat), dates, last TaskEnd, Usage
└─ Transcript
   └─ Message      User (text + Attached) | Assistant (text + ToolCalls) | Output
```

## One task, step by step

1. The user's message is added to the transcript.
2. The session is saved. If the transcript file was edited, the edit is taken in first.
3. The transcript is sent to the AI. Its reply streams to the app as events.
4. No tool calls in the reply and no waiting message: save, and the task is done.
5. Otherwise the tool calls run: reads in a row together, every other call alone. Their outputs are added
   to the transcript in order, with a status line.
6. Waiting messages, if any, are added to the transcript.
7. Back to step 2.

However the task ends, the session is saved with its task end. If the user stops it, the running commands
are killed and keep what they printed, the commands that did not start get a note, and the background
processes of the session are killed too. A waiting message that was not read yet goes back into the message box.

Every step and branch, with the function that does it, is drawn in [flow.md](flow.md).

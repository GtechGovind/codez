# Models and providers

Codez works with Anthropic, OpenAI, Gemini, Groq, xAI, DeepSeek, OpenRouter, local models with Ollama, and any
server that speaks OpenAI's chat format.

## Choosing a model

Press <kbd>⌘</kbd> <kbd>M</kbd> (<kbd>Ctrl</kbd> <kbd>M</kbd>) to switch the model. The new model takes over from
the next task, with the whole transcript. The default for new sessions is in **Settings → Models**.

The providers are on the left and their models on the right. The search goes through all of them. Codez loads the
models from each provider when you save its key, and again after a day. **Refresh** in **Settings → Providers and
keys** does it now, and **Models** there chooses which ones show.
Models that cost nothing at OpenRouter say **Free**; type "free" to see them all.

## Model names

The name selects the provider too:

| Name | Provider |
|---|---|
| `gpt-6-sol` | OpenAI |
| `gemini-4-carbon` | Gemini |
| `groq::<model>` | Groq |
| `ollama::<model>` | Ollama, on your computer |

A name with `provider::` in front works for every provider.

## How much the model thinks

Pick the effort in the model list, or add an ending to the name: `-low`, `-medium`, `-high`, `-xhigh` or `-max`.
Higher effort is slower and costs more, and often gives better results on hard tasks. Ollama models have no effort.

## API keys

Add a key in **Settings → Providers and keys**. It is kept in the credential store of your system, under the name
of the provider. If none is saved, Codez uses a variable such as `OPENAI_API_KEY`. The terminal chat
(`cargo run -p codez-backend --example chat`) uses the same store and the same variables.

## Local models with Ollama

1. Install [Ollama](https://ollama.com) and pull a model, for example `ollama pull qwen3-coder:30b`.
2. In Codez, choose **Ollama**. The models that are running show up by themselves.

A local model costs nothing and your code never leaves your computer.

## Your own provider

Use this for a gateway or a server of your own that speaks OpenAI's chat format:

1. In **Settings → Providers and keys**, choose **Add**, then **Custom**.
2. Type a name, the address with its version, such as `http://localhost:8000/v1`, and the key if it needs one.
3. The models endpoint is filled in from the address. Change it if yours is different.
4. Choose **Load models** and tick the ones to use. If the server has no list, choose **Type names**.

**Edit** changes any of this later, or removes the provider. Pick models that can use tools, because Codez works with
them.

A **Custom address** from an older version keeps working. It shows in **Settings → Models** until you clear it. While
it is set, the models of the known providers are not loaded.

## Cost and what is left

Codez counts tokens and never estimates money. A cost shows only where the provider reports it with each reply, such as
OpenRouter. The usage page shows what is left to use at OpenRouter and DeepSeek. The other providers do not tell it
to a normal key.

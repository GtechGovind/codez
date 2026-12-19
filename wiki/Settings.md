# Settings

Open the settings with <kbd>⌘</kbd> <kbd>,</kbd> (<kbd>Ctrl</kbd> <kbd>,</kbd>).

## Providers and keys

Add, replace or remove the API key of each provider, add another provider such as Groq, xAI, DeepSeek or
OpenRouter, and see whether Ollama is running and how many models it has.

## Models and prices

| Setting | What it does |
|---|---|
| Default model | The model for new sessions |
| Custom address | Another address for the provider, for a gateway or a local server |
| Price table | Dollars per million tokens, used for the cost you see |

## Agent and commands

| Setting | What it does | Default |
|---|---|---|
| Shell | The `bash` program. Found by itself if empty | |
| Stop a command after | For commands where the model sets no time limit | 120 s |
| Output the AI sees per command | The rest stays in a file | 16 KB |

## Appearance

The theme (light, dark, or follow the system) and the text size.

## Keyboard shortcuts

The list of [shortcuts](Keyboard-Shortcuts).

## Data and storage

Where your sessions are. See [Your data](Your-Data).

## The settings file

The settings are in `.codez/settings.json` in your home folder. A field that is missing gets its default, so the
file can be short:

```json
{
  "model": "gpt-6-sol",
  "command_timeout_s": 300
}
```

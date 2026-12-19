# Security

## Supported versions

Security fixes go into the latest release. Please update to it before you report a problem.

## Reporting a vulnerability

Please report it privately, not in a public issue:

1. Open the [Security tab](https://github.com/GtechGovind/codez/security) of the repository.
2. Choose **Report a vulnerability** and describe what you found, how to reproduce it, and what it affects.

You get an answer within a few days. Once a fix is released, you are credited in the advisory, if you like.

## How Codez handles your data

- **API keys** are kept in the credential store of your system, such as the Keychain on macOS and the Credential
  Manager on Windows. Codez never writes them to a file.
- **Sessions** are plain JSON in `.codez` in your home folder. Your messages and code go only to the AI provider you
  choose.
- **Web pages and pictures.** Codez fetches a web page only when you add its link to a message. A picture in a reply
  is loaded from the web only from a public address, never from this computer or the local network.
- **Commands** run on your machine with your own permissions, the same as in your terminal. Work in a folder under
  version control, so every change is easy to review and undo.

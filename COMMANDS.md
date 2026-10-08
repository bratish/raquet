# Commands

Press `:` from the main interface to open the command bar. It is prefilled with the current method and URL. `Ctrl+U` clears it, `Enter` executes it, and `Esc` closes it.

These commands run inside Raquet, not in your shell.

| Command | Aliases | Effect |
| --- | --- | --- |
| `get <url>` | `g` | Send a GET request |
| `post <url>` | `p` | Send a POST request |
| `put <url>` | | Send a PUT request |
| `patch <url>` | | Send a PATCH request |
| `delete <url>` | `del`, `d` | Send a DELETE request |
| `head <url>` | | Send a HEAD request |
| `options <url>` | | Send an OPTIONS request |
| `header <key>=<value>` | `h` | Add or replace a header |
| `removeheader <key>` | `rmheader`, `rh` | Remove a header |
| `save <collection>` | `s` | Save the current request in an existing collection |
| `load <collection>` | `l` | Load the first request in a collection |
| `import <path>` | | Detect and import a collection format |
| `import <format> <path>` | | Import `postman`, `insomnia`, `bruno`, `yaak`, or `openapi` explicitly |
| `importpostman <path>` | `importpm`, `ipm` | Import a Postman JSON collection |
| `environment <name>` | `env`, `e` | Activate an existing environment |
| `history` | `hist` | Open request history |
| `clear` | `c` | Clear the current request and response |
| `help` | `?` | Show command help in the response panel |
| `quit` | `q` | Exit |

HTTP commands send immediately using the current headers and body. They accept one URL and do not parse curl flags. Only one request or collection run can be active at a time.

Collection and environment names are case sensitive and may contain spaces. `load` selects the first request; use the Collections panel to choose another. Create collections and environments in their respective panels before using `save` or `environment`.

## Examples

Set a header and send a request as two separate commands:

```text
:header Authorization=Bearer {{token}}
:get https://api.example.com/users
```

Load a saved request for inspection:

```text
:load Default Collection
```

Import a collection and switch environments:

```text
:import ~/Downloads/my-api.postman_collection.json
:environment Staging
```

Bruno accepts a `.bru` file or collection directory. OpenAPI accepts JSON or YAML. Paths can contain spaces and matching quotes. Existing collections and environments are preserved with numbered import names. See the [compatibility limits](README.md#compatibility-limits) before importing. Importing does not send requests or execute scripts.

In the command bar, Left/Right move the cursor, Home/End move to the ends, and Backspace/Delete remove characters. Up/Down browse the last 100 commands from the current session. Command history is not saved between sessions. Tab completion, command chaining, and scripts are not implemented.

Use your terminal's paste shortcut to insert command text without submitting it;
with bracketed paste, embedded newlines cannot execute it. Review the result,
then press `Enter` yourself. See [copy and paste](README.md#copy-and-paste) for
desktop/SSH behavior and clipboard modes.

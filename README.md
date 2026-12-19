# <img src="https://raquet.in/mark.svg" width="38" height="38" alt=""> Raquet

Raquet is an HTTP client for your terminal, written in Rust and distributed as a single binary. If a request works on your laptop but fails inside a VM, SSH into the VM and try it there. Change a header, send the request again, and save it for next time.

You can start with a URL or import requests from Postman, Insomnia, Bruno, Yaak and OpenAPI. The [compatibility table](#compatibility-limits) lists what carries over.

[raquet.in](https://raquet.in/) · [Install](#install) · [Send your first request](#send-your-first-request) · [Import a collection](#import-collections)

| If you want to… | Which tool fits? |
| --- | --- |
| Send a one-off request or run checks in CI | Use curl, HTTPie or [xh](https://github.com/ducaale/xh) for shell commands, or [Hurl](https://hurl.dev/) for tests. Raquet needs an interactive terminal. |
| Edit requests in a terminal | [Posting](https://posting.sh/), originally a Python TUI, uses `.posting.yaml` files you can keep alongside your code. Raquet keeps its collections in a local `collections.json`. |
| Choose between Rust TUIs | [post-tui](https://github.com/raufendro-dev/post-tui#collection-import) imports collection JSON. Raquet supports the [formats below](#compatibility-limits) and lets you switch environments or run just one folder. |
| Work from `.http` files across protocols | [resterm](https://github.com/unkn0wn-root/resterm) works with request files and protocols such as HTTP, gRPC and WebSocket. Raquet works with saved HTTP requests. |
| Keep a team's collection in Bruno, Insomnia or Postman | Keep editing the original there. Raquet imports a local copy of supported requests; changes don't sync back. |

## Install

On **Debian or Ubuntu (amd64)**, download the package and install it from the current directory. No extra repository is needed:

```sh
curl -fLO https://bratish.github.io/raquet-apt/pool/main/r/raquet/raquet_0.2.0-1_amd64.deb
sudo apt install ./raquet_0.2.0-1_amd64.deb
```

Keep the `./`: it tells APT to use the downloaded file. For future versions, download a new package or [set up Raquet's signed repository](https://github.com/bratish/raquet-apt#apt-updates) to get updates through APT.

On **Apple Silicon Macs**, the [Homebrew tap](https://github.com/bratish/homebrew-tap) has a prebuilt package for compatible systems running macOS 15 or newer. If Homebrew asks for Rust or LLVM, it has selected the source build. This tap doesn't support Intel Macs.

```sh
brew install bratish/tap/raquet
```

With Rust and your platform's build tools, install the [published crate](https://crates.io/crates/raquet/0.2.0):

```sh
cargo install --locked --version 0.2.0 raquet
```

Or build from a checkout:

```sh
git clone https://github.com/bratish/raquet.git
cd raquet
cargo install --path . --locked
```

## Send your first request

1. Open an interactive terminal on the machine that should make the request. Start Raquet there:

   ```sh
   raquet
   ```

2. On a fresh install, the URL field has focus and the method is GET. Press `Enter` and type `https://example.com/`, or use a read-only endpoint on your own service.
3. Press `Esc` to finish editing the URL. The single-letter shortcuts now act on the request instead of typing into it.
4. Press `g` for **Go**. Read the status and response body. To use the button instead, press `Tab` from the URL field to focus Go, then `Enter`.
5. Press `a` for **Add**. Choose `Default Collection` with the arrow keys and press `Enter`. The saved request's name is its method and URL.
6. From the URL field, press `Shift+Tab` to focus the left navigation. Select **Collections** and press `Enter`, then open `Default Collection` with `Enter`. On the saved request, `Enter` loads it without sending; lowercase `r` sends it again.

GET, POST, PUT, DELETE, PATCH, HEAD and OPTIONS are available in the method selector. To try the walkthrough entirely on loopback, start the [test server](tests/testbed/README.md) on the same machine and use `http://127.0.0.1:8765/health`. Its GET response contains `{"ok": true}`.

### Send JSON with POST

With the test server still running, press `r` on the main screen to edit the request body. Type `{"name":"Ada"}`, then press `Esc`. The default request headers already include `Content-Type: application/json`.

Press `:` to open the command bar, then `Ctrl+U` to clear the prefilled line. Type the following **inside Raquet** and press `Enter`:

```text
post http://127.0.0.1:8765/users
```

This sends the current body immediately. The test server echoes the name under `received`; it doesn’t create a user.

## Import collections

In the Collections list, press `i`, enter the path to an export and press `Enter`. Importing creates a local collection without sending anything. Open it with `Enter` and inspect a request before running it. Supported source variables are imported as environments; select the one you want before sending. If a collection or environment name already exists, Raquet keeps the original and numbers the new copy.

To use `:import`, press `:` on the main screen, then `Ctrl+U` to clear the prefilled method and URL. Type one of these lines and press `Enter`. Raquet reads files on the machine where it’s running. The first example uses a file in this checkout; run it from the project root.

```text
import tests/testbed/packs/postman.json
import bruno "~/Projects/My API"
import openapi ~/Downloads/openapi.yaml
```

### Compatibility limits

These are converters, not full runtimes. Raquet doesn't execute scripts or assertions, handle OAuth login, or import local file uploads. The body editor accepts text; editing a structured body changes it to raw text. There is no form-table editor, WebSocket client or binary response download.

| Format | What to export | What to watch for |
| --- | --- | --- |
| Postman | v2-style collection JSON | Supports inherited Basic, Bearer and API-key auth and explicit `noauth`. Some values, including Basic credentials and encoded query values, must be available at import. |
| Insomnia | JSON export with a `resources` array | Export one environment at a time. Put auth and headers on each request; inherited settings are rejected. |
| Bruno | A `.bru` request or a collection directory | For a collection, give Raquet the directory, not `bruno.json`. Nested folders become request-name prefixes such as `Users/Create`. |
| Yaak | JSON with `resources.httpRequests`, one workspace at a time | Make auth and headers explicit. Simple `${[ name ]}` tokens work in URLs, header values and raw bodies. Child environments inherit workspace base values. Plugin expressions and folder-scoped environments aren't supported. |
| OpenAPI / Swagger | OpenAPI 3.0.x or 3.1.x in JSON or YAML; a subset of Swagger 2.0 | Use one absolute HTTP(S) server (Swagger: one host and scheme). Local references and scalar path, query and header parameters work. External references, per-operation servers and complex parameter encodings don't. |

<details>
<summary>Body formats, variables and run order</summary>

- Depending on the format, imports can carry raw text, URL-encoded fields, text multipart parts or GraphQL bodies. Native Yaak forms need an enabled, matching `Content-Type` header. A disabled body stays empty. Native Yaak binary and GraphQL modes aren't supported; a JSON GraphQL payload can be imported as raw text.
- OpenAPI request bodies need a concrete example or schema default. Swagger body parameters need an explicit JSON media type. OpenAPI imports use the document's headers, without adding your configured default credentials. Use unescaped path and query values; Raquet encodes them. HTTP Basic security variables must already contain the base64-encoded `username:password`.
- Imported folders appear as request-name prefixes. Folder and collection runs send real requests, one at a time. A Yaak folder run visits child folders before direct requests; running the whole collection keeps export order. The summary counts final 2xx and 3xx responses as successes. A redirect to a different scheme, host or port is shown rather than followed.
- If you imported Yaak or OpenAPI files with an early 0.2 development build, reimport the originals before sending. Old saved copies may not preserve body state, variable scope or parameter encoding.
- Import files must be regular files, not symlinks, and are limited to 16 MiB each. Bruno directory traversal and OpenAPI reference expansion have additional bounds. Try the [local examples for all five formats](tests/testbed/packs).

</details>

## Keyboard reference

Shortcuts depend on focus. On the main screen, letters are shortcuts in normal mode; in a text field you're editing, they are input.

| Where | Key | Action |
| --- | --- | --- |
| Main screen | `Tab` / `Shift+Tab` | Move focus forward / back. |
| Main screen | `u` / `h` / `r` | Edit the URL / focus request headers / edit the request body. |
| URL or body editor | `Esc` | Finish editing. In the body, `Enter` inserts a newline. |
| Method selector | `↑` / `↓`, `Enter` | Choose a method. Open the selector with `Enter` on the Method field. |
| Main screen | `g` / `a` | Go (send) / Add the current request to a collection. |
| Headers | `n` / `Enter` / `Space` / `d` | Add / edit / toggle / delete a header. |
| Collections list | `n` / `i` / `Enter` | Create a collection / import a file or directory / open the selected collection. |
| Requests in a collection | `Enter` / `r` / `f` / `R` | Load without sending / send the selection / run its folder / run the whole collection. `Esc` returns to the collection list. |
| Main screen | `e` / `y` | Open environments / history. |
| Environments | `Tab` / `n` / `Enter` | Switch between names and variables / create an entry in the focused list / activate the selected environment or edit the selected variable. |
| Request or response field | `c` | Copy the focused field. In a headers, body or cookies panel, `m` toggles the enlarged view. |
| Main screen | `:` / `q` | Open the command bar / quit. |
| Command bar | `Ctrl+U`; `↑` / `↓` | Clear the line; browse this session's command history. |
| Command bar | `Enter` / `Esc` | Run the command / cancel. |

Use `{{name}}` in a URL, header value or body to substitute a value from the active environment. For example, set `base_url` in a Staging environment, activate it, then send `{{base_url}}/health`. In the command bar, HTTP commands send immediately. There is no command chaining or tab completion. See [the command reference](COMMANDS.md) for syntax and aliases.

### Copy and paste

On a desktop, Raquet uses the native clipboard; on Linux that requires X11 or XWayland. Over SSH, it asks your local terminal to copy via OSC 52. The terminal (and tmux, if present) must allow clipboard writes. Raquet doesn't read your clipboard over SSH in this mode. Paste with your terminal's usual shortcut while editing. Terminals that support bracketed paste insert text without executing it.

Set `RAQUET_CLIPBOARD` to `auto` (default), `native`, `terminal` or `off`. Terminal copies are limited to 64 KiB and individual paste events to 1 MiB. Turning clipboard access off doesn't disable text pasted by the terminal.

## Configuration and data safety

Raquet uses `~/.raquet/` by default. Set `RAQUET_DATA_DIR` to use another directory. **Saved data is unencrypted.** Headers, environment values and recorded responses can contain credentials. Keep the directory and its backups private. Avoid running two instances against the same directory; writes aren't coordinated between processes.

| File | Contents |
| --- | --- |
| `config.toml` | Request defaults and theme. |
| `collections.json` | Saved and imported requests. |
| `environments.json` | Named variables and the active environment. |
| `history.json` | Recorded requests and responses. |

Raquet creates a config on first launch. This minimal `config.toml` uses the 0.2.0 defaults, including the built-in request headers (inherited when `app.default_headers` is omitted):

```toml
[app]
timeout_seconds = 30
max_response_size = 10485760
history_size = 100
default_url = ""

[theme]
active_theme = "Dark Modern"
use_nerd_fonts = false
```

The 10 MiB limit applies after decompression. Set `history_size = 0` to stop recording new requests without deleting old history. Session cookies aren't saved between launches. File logging is off unless you set `RUST_LOG`. See the [header and theme example](config.example.toml) or [theme settings](THEMING.md).

Upgrading from 0.1.0? Quit Raquet and back up the whole data directory. Point `RAQUET_DATA_DIR` at a copy and check a saved request before using it. The next save writes the newer format. To roll back, restore the untouched backup.

## Development

The TUI key handlers live in [src/app/input.rs](src/app/input.rs), HTTP execution in [src/app/actions.rs](src/app/actions.rs), and format converters in [src/data/importers/](src/data/importers/). [tests/](tests/) contains the importer fixtures, loopback HTTP tests and terminal snapshots.

```sh
cargo run --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 -m unittest discover -s tests -p 'test_*.py' -v
```

See [UI_TESTING.md](UI_TESTING.md) for terminal checks, static Linux builds and Debian packaging. The static Linux executable still needs the system CA store, even for plain HTTP. The Debian package depends on `ca-certificates`.

## License

Raquet is licensed under the [MIT License](LICENSE). Dependencies retain their own licenses. The [third-party bundle](third-party/README.md) includes dependency notices and the MPL-licensed source for `option-ext`.

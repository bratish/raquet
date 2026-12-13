# Raquet

Raquet is an HTTP client for your terminal. I wrote it because I wanted to debug an API from inside a VM: send a request from that machine, see the response, change one header and try again. Over SSH, you get the same editor and the request goes out from the server.

If you already have a Postman collection, you can open it in Raquet and send just the request that’s failing. It also reads Insomnia, Bruno, Yaak and OpenAPI files. [See which parts of each format carry over](#import-collections).

[Watch a request from import to response](https://raquet.in/#demo) · [Install](#install) · [Try a request](#send-your-first-request) · [Commands](COMMANDS.md)

## What you can do

- Edit URLs, headers, and raw request bodies. Toggle individual headers without losing their values.
- Inspect response status, duration, size, headers, cookies, and body.
- Save requests in collections, switch environments, and return to requests through history.
- Bring requests from Postman, Insomnia, Bruno, Yaak, or an OpenAPI document. Run a request, folder, or collection in order.

You can keep editing or browsing while a request is in flight. Raquet verifies HTTPS certificates and lets you set a timeout and a response-size limit.

## Install

On an Apple Silicon Mac, install from the [Homebrew tap](https://github.com/bratish/homebrew-tap):

```sh
brew install bratish/tap/raquet
raquet --version
```

Homebrew uses a prebuilt package on compatible Apple Silicon Macs running macOS 15 or newer. You don’t need Rust or LLVM for that install. If Homebrew proposes installing either, it has selected the source build instead. This tap does not support Intel Macs.

If you already have [Rust](https://www.rust-lang.org/tools/install) and your platform’s native build tools, you can install [Raquet 0.2.0 from crates.io](https://crates.io/crates/raquet/0.2.0):

```sh
cargo install --locked --version 0.2.0 raquet
```

On Debian or Ubuntu amd64, [add Raquet’s signed APT source](https://github.com/bratish/raquet-apt#install) once, then run `sudo apt install raquet`. No Rust toolchain is needed.

To build from a checkout instead:

```sh
git clone https://github.com/bratish/raquet.git
cd raquet
cargo install --path . --locked
raquet
```

To run directly from a checkout:

```sh
cargo run --locked
```

Use `raquet --help` for startup options and `raquet --version` for the installed version. Raquet needs an interactive terminal; it does not currently have a headless runner for shell scripts or CI jobs.

### Linux release builds

The Linux x86_64 release target is `x86_64-unknown-linux-musl`. Its executable is
statically linked: it does not require an installed Rust runtime, OpenSSL, musl,
or a particular glibc version.

The request client still needs a CA certificate store, including when sending
plain HTTP: trust is initialized when the shared client is created. Raquet uses
the system trust store; minimal Linux images may need their distribution's
`ca-certificates` package. Without any roots, requests fail with a builder error.
For private APIs, install the organization's CA through the system's normal
trust mechanism. On Linux, `SSL_CERT_FILE` and `SSL_CERT_DIR` can explicitly
select certificate locations; these override the default store. Raquet does
not disable verification when certificates are missing.

See [Testing](UI_TESTING.md#static-linux-release-builds) for build commands and
the compiler-free runtime checks.

### Debian and Ubuntu packages

The [Raquet APT repository](https://github.com/bratish/raquet-apt#install) supplies the amd64 package and updates. Its signing fingerprint is `3509 9045 C246 90C7 E073 E096 C4F3 711C D91D 965B`. The package installs `raquet` in `/usr/bin` and depends on `ca-certificates`. If you're installing a local package instead, run these commands from the directory containing the reviewed package and matching checksum file:

```sh
sha256sum -c SHA256SUMS
sudo apt install ./raquet_0.2.0-1_amd64.deb
raquet --version
raquet
```

Checksums detect changed downloads; obtain them from a trusted release source.
To make a package from this checkout, follow the [Debian build instructions](UI_TESTING.md#debian-packages).

Use `sudo apt remove raquet` to uninstall. Removal and purge leave your saved
collections, environments, configuration and history in your data directory.
The package includes `man raquet` and documentation in `/usr/share/doc/raquet/`;
it does not install a global configuration or start a service.

### Working in a remote shell

Run Raquet on the machine you want to send requests from, in an interactive terminal session. Use a UTF-8 terminal with support for Unicode box drawing.

Review saved requests before sending them, especially on production machines. Running a collection sends its requests; it is not a dry run.

### Copy and paste

Press `c` on a focused request/response field in normal mode to copy it. Text
selection also supports copying. On a local desktop Raquet uses the native
clipboard and keeps its connection alive for the session. On Linux this backend
requires X11/XWayland; clipboard persistence after exiting depends on a clipboard
manager. Native Wayland data-control support is not enabled in this build.

Over SSH, copying sends an **OSC 52** request to your local terminal instead of
trying to use the server's desktop clipboard. The terminal must support and allow
clipboard writes. A “copy requested” message confirms the request was sent, not
that the terminal accepted it. In tmux, its clipboard policy and outer-terminal
capabilities also apply; see [tmux's clipboard guide](https://github.com/tmux/tmux/wiki/Clipboard).
Raquet never queries your local clipboard through terminal escape sequences.

For pasting, enter a text editor with `Enter`, or open the command bar with `:`,
then use your terminal's paste shortcut (often `Ctrl+Shift+V` or `Cmd+V`). Bracketed
paste is inserted as data and does not execute commands, send requests or save
dialogs. Body pastes preserve newlines and tabs; single-line fields strip control
characters. Terminals without bracketed-paste support send ordinary keystrokes,
so do not assume that same protection there. `Ctrl+V`/`Cmd+V` received by Raquet
can read the native clipboard locally; remote mode instead asks you to use your
terminal's shortcut.

`RAQUET_CLIPBOARD` selects the copy backend: `auto` (default: terminal when SSH
markers are present, otherwise native with terminal fallback), `native`,
`terminal`, or `off`. Set `terminal` explicitly when remote-session detection is
not available. `off` disables application clipboard access, not text pasted by
your terminal. Terminal copy rejects selections over 64 KiB; individual paste
events over 1 MiB are rejected without editing the field. Terminals may impose
smaller clipboard limits. These controls do not change terminal or tmux settings.

## Send your first request

1. Try the [local test server](tests/testbed/README.md), or use an API you have permission to test. Press `Enter` in the URL field, type the address (for the test server, `http://127.0.0.1:8765/health`), then press `Esc`.
2. Choose a method. GET, POST, PUT, DELETE, PATCH, HEAD, and OPTIONS are available.
3. Add any headers or raw body before sending. In the headers panel, `n` adds a header, `Enter` edits it, and `Space` toggles it. In the body panel, `Enter` starts editing and `Esc` finishes; newlines are supported.
4. Tab to Go and press `Enter`. Inspect the response panels and scroll with the arrow keys.
5. Open Collections from the left navigation. Create a collection with `n` if you want to save the request for later.

Prefer commands? Press `:`, then `Ctrl+U` to clear the prefilled method and URL. For example:

```text
:get https://httpbin.org/get
:save Default Collection
:history
:quit
```

The collection must exist before `save` can use it. HTTP commands send immediately with the current headers and body. They run inside Raquet, not in your shell, and do not accept curl flags. See [COMMANDS.md](COMMANDS.md) for the full reference.

## Import collections

Open Collections and press `i`, or enter this command:

```text
:import ~/Downloads/my-api.postman_collection.json
:import bruno "~/Projects/My API"
:import openapi ~/Downloads/openapi.yaml
```

Paths can contain spaces; matching quotes are accepted. Importing a collection with an existing name creates a numbered copy, such as `My API (2)`, without overwriting your saved collection.

Raquet detects the format, or you can name it explicitly:

| Format | Input |
| --- | --- |
| Postman | v2-style collection JSON |
| Insomnia | JSON export with a `resources` array |
| Bruno | A `.bru` request or collection directory |
| Yaak | JSON export with `resources.httpRequests` |
| OpenAPI | OpenAPI 3.0.x or 3.1.x in JSON or YAML, plus a subset of Swagger 2.0 |

The converters support a subset of each format. Imported requests can carry raw, URL-encoded form, text multipart, or GraphQL bodies. Folder paths become request-name prefixes such as `Users/Create`. The older `:importpostman` command still works.

Supported source variables are imported as environments. Select the appropriate environment before sending. Existing collection and environment names get numbered copies rather than being overwritten. Some formats also resolve variables during conversion; Basic-auth credentials and encoded query values need their values then. Unresolved `{{variables}}` in URLs, headers, and bodies can use the active environment at send time.

Inside a collection:

| Key | Action |
| --- | --- |
| `Enter` | Load the selected request for editing |
| `r` | Send the selected request |
| `f` | Run its folder |
| `R` | Run the whole collection |
| `Esc` | Return to the collection list |

Collection and folder runs are sequential. Their summaries count final 2xx/3xx responses as successes and 4xx/5xx responses or transport errors as failures. Completed requests enter history when history recording is enabled.

### Compatibility limits

These are request converters, not replacements for the source applications' runtimes. Review imported requests before running them.

- Scripts, assertions, OAuth login, external OpenAPI references, and imported local file uploads are not supported. Recognized unsupported execution settings are rejected. Nothing is sent during import.
- Postman supports inherited Basic/Bearer/API-key auth and explicit `noauth`. Make authentication and headers explicit on Insomnia and Yaak requests; inherited settings are rejected. Import one Insomnia environment and one Yaak workspace at a time.
- Native Yaak form and multipart requests need an enabled matching Content-Type header. Headerless or overridden form encoding, binary bodies, and native GraphQL body modes are rejected; plain JSON GraphQL payloads can be imported as raw requests. Requests cannot silently disappear because their link to the exported workspace is missing or mismatched.
- For native Yaak exports, simple `${[ name ]}` variables work in URLs, header values and raw text bodies. Select the imported environment with `:environment <name>`; each supported child includes the workspace base values it inherits. A missing value stops the request. Computed/plugin expressions, folder-scoped environments and explicit transport overrides aren't supported. A disabled body stays empty, even if Yaak retained old text in the editor. A folder run visits child folders before direct requests; a collection run keeps export order.
- If you imported Yaak collections using an earlier **development build** of 0.2.0, re-import the original exports before sending. Saved copies lack the information needed to reconstruct disabled bodies and scope. Importing again keeps the old collection under its existing name.
- For OpenAPI, choose one absolute HTTP(S) server in the document. Raquet uses scalar path, query and header parameters. An operation can override a shared parameter. Supply a concrete example or schema default for a request body; Raquet won't invent one from its type. Complex parameter serialization, per-operation servers and external references are not supported. For Swagger 2.0, specify a host and one scheme; body parameters require an explicit JSON media type.
- OpenAPI requests use the document's headers, without adding your configured default credentials. Supply the selected security scheme's named variable before sending; HTTP Basic expects an already base64-encoded `username:password`. Supply ordinary, **unescaped** path and query values: Raquet encodes each value separately. If you used an earlier 0.2 development build, reimport the original OpenAPI file to get these rules.
- The body editor is a text editor. Editing an imported structured body converts it to raw text; there is no form-table or GraphQL-specific editor.
- WebSockets, a headless collection runner, and binary response download/export are not implemented.

Import files are limited to 16 MiB. Bruno directory traversal and OpenAPI reference expansion are also bounded; symlinked import files are rejected. Synthetic examples for all five formats are in [the example collections](tests/testbed/packs), with a [local test server](tests/testbed/README.md).

## Environments and cookies

Create an environment from the Environments panel with `n`. Press `Enter` on its name to activate it, or use `:environment Staging`. Use `Tab` to move between environments and their variables.

Variables use `{{name}}` in URLs, headers, and bodies. For example, `:header Authorization=Bearer {{token}}` adds a header whose token is supplied by the active environment.

Header names are case insensitive. In the headers panel, `d` or `Delete` removes a header. The HTTP client calculates Host and Content-Length when sending.

Cookies are held in memory and sent to matching URLs. You can inspect, edit, and delete them from the response cookies panel. Cookies are not saved between launches, and cookies received during redirects may lack the path/domain details needed for editing.

Raquet follows redirects within the same scheme, host and port. If any of those change, it shows the redirect response instead. Inspect its `Location` header before sending a new request; don't copy credentials to a different service unless you intend to. A 3xx in a batch isn't proof that the destination was reached.

## Keyboard reference

| Key | Action |
| --- | --- |
| `Tab` / `Shift+Tab` | Move between panels |
| `Enter` | Edit or activate the selected item |
| `Esc` | Finish editing or close a dialog |
| Arrow keys | Navigate lists, move the cursor, or scroll |
| `:` | Open the command bar |
| `Ctrl+U` in the command bar | Clear the command |
| Up / Down in the command bar | Browse this session's command history |
| `c` on a focused panel | Copy its contents |
| `m` on a headers/body/cookies panel | Toggle the enlarged view |
| `:quit` | Exit |

Mouse clicks can focus panels and activate navigation, Go, and Add controls. Command history lasts for the current session. Tab completion and command chaining are not implemented.

## Configuration and data safety

Raquet stores its data locally in `~/.raquet/`. Set `RAQUET_DATA_DIR` to use another directory.

| File | Contents |
| --- | --- |
| `config.toml` | Request defaults and theme settings |
| `collections.json` | Saved and imported requests |
| `environments.json` | Environments, variables, and active selection |
| `history.json` | Previous requests and responses |

**Saved data is unencrypted and can contain credentials.** Keep it out of public repositories, avoid sharing unsanitized logs or exports, and back up the data directory before upgrading. Avoid running multiple instances against the same data directory because writes are not coordinated across processes.

Upgrading from 0.1.0? Quit Raquet and copy the whole data directory somewhere private. Start 0.2.0 with `RAQUET_DATA_DIR` pointing to a **copy** and check a saved request and its headers. Opening an existing collection or config doesn’t rewrite it; the next save uses the new format. Old saved requests and history replay use their stored headers, without adding new configured defaults. If you need to go back to 0.1.0, quit and restore the untouched backup. Don’t open the converted files in 0.1.0.

The default configuration is created on first launch:

```toml
[app]
timeout_seconds = 30
max_response_size = 10485760
history_size = 100
default_url = ""

[app.default_headers]
Accept = "*/*"
Content-Type = "application/json"

[theme]
active_theme = "Dark Modern"
use_nerd_fonts = false
```

The response-size limit covers streamed and decompressed bodies. Gzip, Brotli, and deflate responses are decoded automatically. Set `history_size = 0` to stop recording new history; existing history is not erased.

Logging is off by default. Set `RUST_LOG=raquet=debug` to enable file logging in the data directory.

See [config.example.toml](config.example.toml) and [THEMING.md](THEMING.md) for settings and theme limitations. Disabling special font symbols does not make every widget ASCII-only.

## Development and contributions

Raquet is written in Rust with Ratatui/Crossterm, Tokio, and Reqwest. Source lives in `src/`; integration tests and terminal snapshots live in `tests/`.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 -m unittest discover -s tests -p 'test_*.py' -v
cargo build --release --locked
```

Tests use isolated data and local HTTP servers. [UI_TESTING.md](UI_TESTING.md) explains the snapshot workflow and release checks. CI is configured for Linux, macOS, and Windows; real-terminal checks are also needed for platform-dependent behavior.

If something breaks, [open an issue](https://github.com/bratish/raquet/issues) with your Raquet version, OS, terminal and the steps that triggered it. For an import bug, a small collection with fake credentials is usually enough to reproduce it. Pull requests are welcome.

## License

Raquet is [MIT-licensed](LICENSE). Dependencies retain their own licences;
see the [bundled MPL source and licence](third-party/README.md) for `option-ext`.

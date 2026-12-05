# Test collection imports locally

The files in [packs/](packs/) describe the same six requests in Postman, Insomnia, OpenAPI, Bruno and Yaak formats. Run them against the local server to see what Raquet sends after an import.

The server handles:

- `GET /health`
- `GET /users?page=1`
- `POST /users` with JSON body
- `POST /login` with `application/x-www-form-urlencoded`
- `POST /upload` with `multipart/form-data`
- `POST /graphql` with JSON GraphQL body

From the root of this checkout, start the server:

```sh
python3 tests/testbed/server.py
```

Leave it running and open Raquet from the same directory in another terminal. Try `:import tests/testbed/packs/postman.json`. Open the imported collection, select Health, and press `r` to send it to `http://127.0.0.1:8765`.

For the Bruno pack, run `:import tests/testbed/packs/bruno`. Point Raquet at the directory containing the `.bru` requests, not the `bruno.json` metadata file.

Use synthetic credentials only: the test server echoes authorization and cookie headers. It binds to loopback and is a development fixture, not a production service. For OpenAPI's generated Bearer header, set the `bearerAuth` environment variable in Raquet to `testbed-token` before sending.

The automated tests in `tests/testbed_execution_tests.rs` start their own local servers on spare ports. That’s why the packs ship in the Cargo package; you don’t need to start this server for `cargo test`. A passing fixture checks the request it contains, not every export from that client. See [UI_TESTING.md](../../UI_TESTING.md) for the test commands.

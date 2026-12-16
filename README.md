# Elsewire Protocol

[Awakening 0.1.0](awakening.proto) defines the Protobuf messages that clients and [Core](https://github.com/elsewire/server-core) exchange for accounts, profiles and direct text. This early release supports conversations on one instance. The instance operator can read messages.

## Build and inspect

Use Rust 1.100.1, a system linker and `protoc` 3.21.12. Cargo generates the Rust bindings from [the schema](awakening.proto) during the build.

```sh
cargo build --locked
cargo test --locked
```

To inspect a request without contacting a server, round-trip a synthetic email challenge through `protoc`. The output should contain version 1 and the original address.

```sh
printf '%s\n' 'version: 1 request_code { email: "alice@example.test" }' |
  protoc --encode=elsewire.v1.Request awakening.proto |
  protoc --decode=elsewire.v1.Request awakening.proto
```

The [wire tests](tests/wire.rs) cover the request and response variants, a fixed retry vector, truncation and an unknown operation. The retry fixture deliberately omits authentication. Use [Standalone](https://github.com/elsewire/standalone) for end-to-end checks.

## Request lifecycle

1. Send one version 1 `Request` to `POST /v1` over HTTPS with content type `application/x-protobuf`. Reserve HTTP for loopback development.
2. On HTTP 200, decode `Response` and inspect `result`. An `error` is an application failure. Respect `retry_after_seconds` and reject missing operations or results. Never log the payload.
3. Request an email code before signup. Signup and login return a `Session`. Keep its 32-byte token private and send it in `Request.token` for all authenticated operations. Identify accounts by instance and numeric ID. Usernames can change.

## Direct messages

Persist a random 16-byte `request_id`, recipient and text before sending. If the connection drops, retry with those same values. A conflicting reuse fails. An `accepted` result identifies a durable message. Delivery requires a later confirmation from the recipient client. Neither event tells you whether someone read the message.

Set `catch_up.after` to the last committed inbox cursor. Apply each event by server message ID and advance the cursor in the same local transaction. A replay can update an existing message with a delivery confirmation. Continue while `more` is true. Keep cursors and tokens separate across accounts and instances.

## Contributing

Open a focused pull request with the checks you ran. Include a wire fixture for schema changes and explain how older clients handle the new fields.

For vulnerabilities, use **Security → Report a vulnerability** on GitHub if available. Otherwise, request a private contact from the maintainers without disclosing details publicly.

## License

The schema and Rust bindings use [Apache-2.0](LICENSE). Documentation uses [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Elsewire branding is reserved.

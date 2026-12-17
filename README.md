# Elsewire Protocol

The [Elsewire 0.7.0 schema](awakening.proto) defines the Protobuf messages that clients and [Core](https://github.com/elsewire/server-core) exchange for accounts, profiles, direct messages, file transfers, groups, channels, Secret Chats and voice calls. Conversations stay on one instance. The operator can read cloud messages and attachments.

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
3. For email signup, request a verification code. A completed sign-in returns a `Session`. Keep its 32-byte token private and send it in `Request.token` for all authenticated operations. Identify accounts by instance and numeric ID. Usernames can change.

## Authentication

Version 1 adds `Request.auth` and `Response.auth`. Check the outer response first. A completed login returns a session at the top level, while a challenge or second factor arrives in `AuthResult`.

1. Fetch capabilities. Match the instance and canonical origin to the selected server before submitting proofs or credentials. An empty `rp_id` disables passkeys.
2. Start an operation with `AuthBegin`, a fresh random 16-byte request ID and the device public key. Sign [the transcript](src/lib.rs) with the P-256 device key. Key signup, login and replacement also require an Ed25519 account signature over the same bytes. The [schema](awakening.proto) specifies the byte order and field encoding.
3. Return `AuthFinish` with the challenge nonce and required proofs. If Identity returns `TotpRequired`, submit the ticket and a fresh six-digit code via `VerifyTotp`. Restart sign-in after a rejected code.
4. Poll security events with a separate cursor. For recovery, use the start request ID as `target_id` when cancelling or completing the reset. Respect the server's readiness and expiry times.

## Direct messages

Persist a random 16-byte `request_id`, recipient and text before sending. If the connection drops, retry with those same values. A conflicting reuse fails. An `accepted` result identifies a durable message. Delivery requires a later confirmation from the recipient client. Neither event tells you whether someone read the message.

Start each new session at cursor zero. Set `catch_up.after` to the last committed inbox cursor for that session. Apply each event by server message ID and advance the cursor in the same local transaction. A replay can update an existing message with a delivery confirmation. Continue while `more` is true. Keep cursors and tokens separate across sessions, accounts and instances.

## Secret Chats

Elsewire 0.6.0 keeps wire version 1 and adds `Request.secret` (field 24) and `Response.secret` (field 19). This preview supports direct text between two logins on different accounts. Keep the cloud and Secret Chats paths separate, including after a failed send.

### Pairing and encryption

Each login generates its own key. Both participants exchange public cards in person or through an independently authenticated channel. Match the origin, instance and account ID from exact username lookup, then pin the full verified card. The server cannot authenticate a peer's public key for you.

- Compute the mailbox as SHA-256 over ASCII `elsewire/secret-mailbox/v1`, one zero byte and the raw 32-byte session token. Never share the token.
- A card starts with `ewsc1.` followed by unpadded base64url of the binary card. In order, encode the origin and instance as UTF-8 strings each prefixed by its byte count, then the account ID, 32-byte mailbox and 32-byte X25519 public key. Counts and ID are unsigned 64-bit big-endian integers. See [libelsewire](https://github.com/elsewire/libelsewire/blob/v0.7.0/src/secret_chat/crypto.rs) for canonical encoding and key validation.
- Encrypt each nonblank message of up to 4,096 UTF-8 bytes without NULs in a fresh HPKE Auth context using DHKEM(X25519, HKDF-SHA256), HKDF-SHA256 and ChaCha20-Poly1305. Use ASCII `elsewire/secret-chat/v1` for `info`. Authenticate the binary sender card, binary recipient card and 16 raw UUIDv4 request bytes concatenated in that order as associated data. Prefix the sealed text and tag with the 32-byte encapsulated key.

### Relay

1. Leave `actor_mailbox` empty. Core derives it from the authenticated login. Persist the request ID, recipient account, recipient mailbox and ciphertext before sending. The relay accepts 1–8,192 ciphertext bytes. Retry unchanged from the same login. An empty `SecretResult` acknowledges storage only. A changed retry returns `conflict`.
2. Poll from `after = 0` with a separate cursor. Each page has up to 50 envelopes in ascending ID order within 512 KiB. Continue while `more` is true. Authenticate each envelope against its pinned sender and reject duplicate sender and request ID pairs. Commit the last processed ID with local history, including progress past discarded envelopes.

The operator sees account IDs, mailboxes, lengths, request IDs and timing. It can drop, reorder or replay data and accept mail for inactive logins. A fresh login cannot retrieve the former mailbox. Envelopes can outlive sessions. This preview has no external audit, forward secrecy, rollback protection or secure erasure guarantee.

## Voice calls

Version 1 adds `Request.voice` (field 25) and `Response.voice` (field 20) in 0.7.0. Use the same authenticated `POST /v1` endpoint. One exchange can send a packet and drain the caller’s inbox.

- Poll with an empty `VoiceRequest`. To send, set `destination` to the paired login’s 32-byte mailbox and `packet` to 1–1,400 bytes. Core derives `source` from the authenticated login. The `media` flag is an untrusted retention hint.
- Expect up to 16 packets in `VoiceResult`. Core keeps control for up to 35 seconds and media for up to two seconds in a lossy, process-local queue. An empty result says nothing about the destination’s availability.
- Check the source against the pinned card and authenticate each packet. [Call setup](https://github.com/elsewire/libelsewire/blob/v0.7.0/src/secret_chat/voice/signal.rs) uses HPKE Auth with separate `elsewire/voice/v1` context. A fresh call UUID binds the offer and answer to a `Noise_NNpsk0_25519_ChaChaPoly_SHA256` handshake. Both roles and contact choices are authenticated.

[Encrypted media](https://github.com/elsewire/libelsewire/blob/v0.7.0/src/secret_chat/voice/media.rs) starts on the relay. Only mutual contact consent permits exchanging local endpoints and probing direct UDP. Require authenticated round trips before switching, fall back on loss of proof and continue checking the relay session. The operator sees traffic metadata. Direct peers learn each other’s local endpoint. This preview has no independent security audit.

## Groups and channels

Version 1 adds `Request.community` (field 23) and `Response.community` (field 18). These actions require server 0.4.0 or later. Room activity does not advance the direct inbox cursor or generate receipts.

- `list` returns the caller's active `rooms` in descending ID order. To leave as a member or admin, send `set_member` with your own account as `target` and role `REMOVED`. Success returns the remaining rooms. Owners cannot leave.
- `open`, `create`, `post`, `delete_post` and changes to other accounts return `detail` with the caller's role, active roster and up to 64 recent visible posts in ascending ID order.
- Use a fresh 16-byte request ID for each creation or post. Retry with the same ID and payload after a lost reply. The server checks current access before returning an updated view. Reusing an ID with changed content can return `conflict`.

Refresh after `forbidden`. An inaccessible room returns `not_found`. Discard stale detail on access loss. See [Messaging](https://github.com/elsewire/server-messaging#groups-and-channels) for posting rights, moderation and limits.

## Attachments

Elsewire 0.2.0 keeps wire version 1 and adds `upload`, `download` and an optional `Message.attachment`. **Upgrade every session before sending files.** The 0.1.0 client ignores unknown fields and rejects messages with empty text, which can block catch-up.

1. Choose a new 16-byte request ID. Prepare an `Attachment` with the total size in bytes, raw 32-byte SHA-256 digest, filename and MIME type. Send one file per message. A caption in `Upload.text` is optional and limited to 4,096 UTF-8 bytes without NULs.
2. Upload sequentially from offset zero. Each request carries the same metadata, request ID, recipient and caption. Use 262,144-byte chunks and the exact remainder for the last chunk. Wait for `ok` before advancing. The final chunk returns `accepted`. Retry an uncertain chunk unchanged. A skipped offset or conflicting replay returns `conflict`.
3. Both participants receive attachment metadata through normal catch-up. A delivery event does not imply a download. Each authenticated `Download` names the message ID and an aligned offset. Verify each returned chunk length and compare the complete digest before opening a file. Treat filenames, MIME types and contents as untrusted. Never use a supplied filename as a path.

Files must be 1–2,000,000,000 bytes. By default the sender has 50,000,000,000 bytes across pending and accepted uploads. Operators may reduce these limits. Handle `file_too_large` and `quota_exceeded` separately. Incomplete uploads may expire after 24 hours of inactivity. Restart an expired transfer from zero. A missing attachment or a request by another account returns `not_found`. An object store failure returns `unavailable`.

Use filenames of at most 255 UTF-8 bytes without path separators or control characters. Empty names, `.` and `..` are invalid after trimming. MIME types are limited to 127 bytes and consist of two slash-separated tokens matching `[A-Za-z0-9][A-Za-z0-9!#$&^_.+-]*`. Use `application/octet-stream` for unknown types.

## Contributing

Open a focused pull request with the checks you ran. Include a wire fixture for schema changes and explain how older clients handle the new fields.

For vulnerabilities, use **Security → Report a vulnerability** on GitHub if available. Otherwise, request a private contact from the maintainers without disclosing details publicly.

## License

The schema and Rust bindings use [Apache-2.0](LICENSE). Documentation uses [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Elsewire branding is reserved.

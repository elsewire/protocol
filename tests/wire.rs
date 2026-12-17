use elsewire_protocol::{request::Op, response::Result as Outcome, *};
use prost::Message as Wire;

fn roundtrip<T: Wire + Default + PartialEq + std::fmt::Debug>(input: T) {
    let bytes = input.encode_to_vec();
    assert_eq!(T::decode(bytes.as_slice()).unwrap(), input);
}

#[test]
fn signup_to_inbox() {
    let bob = AccountId {
        instance: "example.test".into(),
        id: 2,
    };
    let alice = AccountId {
        id: 1,
        ..bob.clone()
    };
    let profile = Profile {
        account: Some(alice.clone()),
        username: "alice".into(),
        display_name: "Alice".into(),
        bio: "🐾".into(),
    };
    for op in [
        Op::RequestCode(RequestCode {
            email: "a@example.test".into(),
        }),
        Op::Signup(Signup {
            username: profile.username.clone(),
            code: "012345".into(),
            ..Default::default()
        }),
        Op::Login(Login {
            email: "a@example.test".into(),
            ..Default::default()
        }),
        Op::Me(Empty {}),
        Op::UpdateProfile(UpdateProfile {
            bio: profile.bio.clone(),
            ..Default::default()
        }),
        Op::Lookup(Lookup {
            username: "@bob".into(),
        }),
        Op::Upload(Upload {
            recipient: Some(bob.clone()),
            request_id: vec![42; 16],
            attachment: Some(attachment()),
            offset: 0,
            data: b"abc".to_vec(),
            text: "Notes".into(),
        }),
        Op::CatchUp(CatchUp {
            after: 12,
            limit: 50,
        }),
        Op::Delivered(Delivered {
            message_id: u64::MAX,
        }),
        Op::Logout(Empty {}),
    ] {
        roundtrip(Request {
            version: 1,
            op: Some(op),
            ..Default::default()
        });
    }
    let accepted = Message {
        sender: Some(alice),
        recipient: Some(bob),
        text: "🐾".into(),
        message_id: u64::MAX,
        request_id: vec![7; 16],
        ..Default::default()
    };
    for result in [
        Outcome::Ok(Empty {}),
        Outcome::Chunk(Chunk {
            data: b"abc".to_vec(),
        }),
        Outcome::Session(Session {
            device: None,
            profile: Some(profile.clone()),
            token: vec![8; 32],
            expires_at_ms: 2_000_000_000_000,
        }),
        Outcome::Profile(profile),
        Outcome::Accepted(accepted.clone()),
        Outcome::Batch(Batch {
            events: vec![Event {
                cursor: 13,
                message: Some(Message {
                    delivered: true,
                    ..accepted
                }),
            }],
            more: false,
        }),
        Outcome::Error(Failure {
            code: "rate_limited".into(),
            retry_after_seconds: 30,
        }),
    ] {
        roundtrip(Response {
            result: Some(result),
        });
    }
}

#[test]
fn retried_send_matches_v1_fixture() {
    // Hand-encoded wire fixture prevents a field renumbering from passing a self round-trip.
    let mut bytes = vec![
        8, 1, 0x8a, 1, 30, 10, 7, 10, 3, b'e', b'.', b'w', 16, 2, 18, 1, b'x', 26, 16,
    ];
    bytes.extend(0..16);
    let req = Request {
        version: 1,
        token: vec![],
        op: Some(Op::Send(Send {
            recipient: Some(AccountId {
                instance: "e.w".into(),
                id: 2,
            }),
            text: "x".into(),
            request_id: (0..16).collect(),
        })),
    };
    assert_eq!(req.encode_to_vec(), bytes);
    let retry = Request::decode(bytes.as_slice()).unwrap();
    assert_eq!(retry, req);
    assert_eq!(retry.encode_to_vec(), bytes);
    assert!(Request::decode(&bytes[..bytes.len() - 1]).is_err());
}

#[test]
fn unknown_operation_has_no_fallback() {
    let req = Request::decode(&[8, 1, 0xf2, 7, 0][..]).unwrap();
    assert_eq!(req.op, None);
}

#[test]
fn second_download_chunk_matches_v1_fixture() {
    let bytes = [8, 1, 0xaa, 1, 6, 8, 1, 16, 0x80, 0x80, 16];
    let request = Request::decode(bytes.as_slice()).unwrap();
    assert_eq!(
        request.op,
        Some(Op::Download(Download {
            message_id: 1,
            offset: 256 * 1024,
        }))
    );
    assert_eq!(request.encode_to_vec(), bytes);
}

fn attachment() -> Attachment {
    Attachment {
        filename: "notes.txt".into(),
        mime: "text/plain".into(),
        size: 3,
        // SHA-256 of b"abc".
        sha256: vec![
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ],
    }
}

#[test]
fn message_attachment_matches_v1_fixture() {
    // Field 10 follows a legacy message ID. The attachment occupies 59 bytes.
    let mut bytes = b"\x08\x01\x52\x3b\x0a\x09notes.txt\x12\x0atext/plain\x18\x03\x22\x20".to_vec();
    let file = attachment();
    bytes.extend_from_slice(&file.sha256);
    let message = Message::decode(bytes.as_slice()).unwrap();
    assert_eq!(message.message_id, 1);
    assert_eq!(message.attachment, Some(file));
    assert_eq!(message.encode_to_vec(), bytes);
    assert!(Message::decode(&bytes[..bytes.len() - 1]).is_err());
}

#[test]
fn auth_is_additive_and_rejects_truncation() {
    let request = Request {
        version: 1,
        token: vec![],
        op: Some(Op::Auth(AuthRequest {
            action: Some(auth_request::Action::Capabilities(Empty {})),
        })),
    };
    assert_eq!(request.encode_to_vec(), [8, 1, 0xb2, 1, 2, 10, 0]);
    assert!(Request::decode(&request.encode_to_vec()[..6]).is_err());
    roundtrip(request);
    let response = Response {
        result: Some(Outcome::Auth(AuthResult {
            step: Some(auth_result::Step::Challenge(AuthChallenge {
                nonce: vec![5; 32],
                ..Default::default()
            })),
        })),
    };
    assert_eq!(&response.encode_to_vec()[..2], &[0x8a, 1]);
    roundtrip(response);
}

#[test]
fn proof_binds_origin_purpose_keys_and_utf8_bytes() {
    let begin = AuthBegin {
        purpose: AuthPurpose::KeySignup as i32,
        request_id: vec![2],
        device_key: vec![3],
        account_key: vec![4],
        username: "u".into(),
        display_name: "Δ".into(),
        ..Default::default()
    };
    let challenge = AuthChallenge {
        nonce: vec![1],
        expires_at_ms: 258,
        options_json: String::new(),
    };
    let proof = auth_transcript("i", "o", &begin, &challenge);
    let expected = b"Elsewire/auth/v1\0\0\0\x01i\0\0\0\x01o\0\0\0\x01\x01\
        \0\0\0\0\0\0\x01\x02\0\0\0\x01\0\0\0\x01\x02\0\0\0\x01\x03\0\0\0\x01\x04\
        \0\0\0\x01u\0\0\0\x02\xce\x94\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";
    assert_eq!(proof, expected);
    assert_ne!(proof, auth_transcript("o", "i", &begin, &challenge));
}

#[test]
fn unknown_auth_steps_have_no_fallback() {
    // Field 6 is unknown inside either nested oneof.
    let request = Request::decode(&[8, 1, 0xb2, 1, 2, 0x32, 0][..]).unwrap();
    let response = Response::decode(&[0x8a, 1, 2, 0x32, 0][..]).unwrap();
    assert_eq!(request.op, Some(Op::Auth(AuthRequest { action: None })));
    assert_eq!(
        response.result,
        Some(Outcome::Auth(AuthResult { step: None }))
    );
}

#[test]
fn recovery_proof_binds_reset_and_request_target() {
    let begin = AuthBegin {
        purpose: AuthPurpose::RecoveryFinish as i32,
        reset: ResetTarget::Key as i32,
        request_id: vec![1; 16],
        device_key: vec![4; 65],
        account_key: vec![3; 32],
        target_id: vec![2; 16],
        ..Default::default()
    };
    let challenge = AuthChallenge {
        nonce: vec![9; 32],
        expires_at_ms: 123,
        options_json: String::new(),
    };
    let proof = auth_transcript("i", "o", &begin, &challenge);
    let mut expected = vec![0, 0, 0, 3, 0, 0, 0, 16];
    expected.extend([2; 16]);
    expected.extend([0; 4]);
    assert!(proof.ends_with(&expected));
    let mut swapped = begin.clone();
    std::mem::swap(&mut swapped.request_id, &mut swapped.target_id);
    assert_ne!(proof, auth_transcript("i", "o", &swapped, &challenge));
    let changed = AuthBegin {
        reset: ResetTarget::Totp as i32,
        ..begin
    };
    assert_ne!(proof, auth_transcript("i", "o", &changed, &challenge));
}

#[test]
fn community_tags_and_membership_values_are_stable() {
    use community_request::Action;
    let list = Request {
        version: 1,
        op: Some(Op::Community(CommunityRequest {
            action: Some(Action::List(Empty {})),
        })),
        ..Default::default()
    };
    assert_eq!(list.encode_to_vec(), [8, 1, 0xba, 1, 2, 10, 0]);
    let response = Response {
        result: Some(Outcome::Community(CommunityResult::default())),
    };
    assert_eq!(response.encode_to_vec(), [0x92, 1, 0]);
    for (role, number) in [
        (RoomRole::Owner, 1),
        (RoomRole::Admin, 2),
        (RoomRole::Member, 3),
        (RoomRole::Removed, 4),
    ] {
        assert_eq!(role as i32, number);
        roundtrip(CommunityRequest {
            action: Some(Action::SetMember(SetMember {
                room_id: 7,
                target: Some(AccountId {
                    instance: "test.invalid".into(),
                    id: 8,
                }),
                role: number,
            })),
        });
    }
}

#[test]
fn secret_poll_and_empty_ack_have_distinct_wire_tags() {
    // Field 24 carries a poll with after=42 and no caller assertion.
    let bytes = [8, 1, 0xc2, 1, 4, 0x1a, 2, 8, 42];
    let request = Request::decode(bytes.as_slice()).unwrap();
    assert_eq!(
        request.op,
        Some(Op::Secret(SecretRequest {
            actor_mailbox: vec![],
            action: Some(secret_request::Action::Poll(SecretPoll { after: 42 })),
        }))
    );
    assert_eq!(request.encode_to_vec(), bytes);
    let response = Response {
        result: Some(Outcome::Secret(SecretResult::default())),
    };
    assert_eq!(response.encode_to_vec(), [0x9a, 1, 0]);
}

#[test]
fn empty_voice_poll_and_reply_use_dedicated_wire_tags() {
    let request = Request::decode(&[8, 1, 0xca, 1, 0][..]).unwrap();
    assert_eq!(request.op, Some(Op::Voice(VoiceRequest::default())));
    let reply = Response::decode(&[0xa2, 1, 0][..]).unwrap();
    assert_eq!(reply.result, Some(Outcome::Voice(VoiceResult::default())));
}

#[test]
fn largest_voice_batch_preserves_sources_and_media_flags() {
    let packets = (1..=16)
        .map(|id| VoicePacket {
            source: vec![id; 32],
            packet: vec![id; 1400],
            media: true,
        })
        .collect();
    let reply = Response {
        result: Some(Outcome::Voice(VoiceResult { packets })),
    };
    // Five bytes for the outer field, then 1,442 per nested packet.
    assert_eq!(reply.encoded_len(), 23_077);
    roundtrip(reply);
}

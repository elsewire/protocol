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
        Outcome::Session(Session {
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
    let req = Request::decode(&[8, 1, 0xa2, 1, 0][..]).unwrap();
    assert_eq!(req.op, None);
}

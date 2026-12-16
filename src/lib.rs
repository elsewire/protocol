include!(concat!(env!("OUT_DIR"), "/elsewire.v1.rs"));

/// Canonical signature input shared by account keys and installation keys.
/// Use the exact validated begin fields. Protobuf encodings are not canonical.
pub fn auth_transcript(
    instance: &str,
    origin: &str,
    begin: &AuthBegin,
    challenge: &AuthChallenge,
) -> Vec<u8> {
    fn field(out: &mut Vec<u8>, data: &[u8]) {
        let size = u32::try_from(data.len()).expect("bounded authentication field");
        out.extend_from_slice(&size.to_be_bytes());
        out.extend_from_slice(data);
    }
    let mut out = b"Elsewire/auth/v1".to_vec();
    field(&mut out, instance.as_bytes());
    field(&mut out, origin.as_bytes());
    field(&mut out, &challenge.nonce);
    out.extend_from_slice(&challenge.expires_at_ms.to_be_bytes());
    out.extend_from_slice(&begin.purpose.to_be_bytes());
    field(&mut out, &begin.request_id);
    field(&mut out, &begin.device_key);
    field(&mut out, &begin.account_key);
    field(&mut out, begin.username.as_bytes());
    field(&mut out, begin.display_name.as_bytes());
    field(&mut out, begin.email.as_bytes());
    out.extend_from_slice(&begin.reset.to_be_bytes());
    field(&mut out, &begin.target_id);
    field(&mut out, challenge.options_json.as_bytes());
    out
}

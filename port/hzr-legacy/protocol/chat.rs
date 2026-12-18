//! 1.19 and 1.19.1/2 bind a key during login instead of opening a chat
//! session in play. Only the normal user-input path can request a signature.
//! The adapter stores public data and never retains a private key.
use super::*;
use crate::rsa::{RsaPrivateKey, SignatureHash};
use crate::secure_chat::{ProfileKey, Signature, signature};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

type Seen = Vec<(u128, Signature)>;

#[derive(Default)]
struct Chain {
    profile: Option<(u128, ProfileKey)>,
    proof: Option<(i64, Signature)>,
    previous: Option<Signature>,
    seen: Seen,
    pending: usize,
    // The writer runs on another thread. New incoming chat between signing
    // and publication must not change the exact list covered by a signature.
    prepared: VecDeque<(Signature, Seen)>,
}

pub struct Context {
    p: i32,
    state: Mutex<Chain>,
}

fn signed_payload(
    p: i32,
    uuid: u128,
    previous: Option<&Signature>,
    message: &str,
    timestamp: i64,
    salt: i64,
    seen: &Seen,
) -> Vec<u8> {
    let mut data = Writer::new();
    if p == 759 {
        data.i64(salt);
        data.uuid(uuid);
        data.i64(timestamp.div_euclid(1000));
        let json = serde_json::json!({"text":message}).to_string();
        data.bytes(
            json.replace('\u{2028}', "\\u2028")
                .replace('\u{2029}', "\\u2029")
                .as_bytes(),
        );
    } else {
        if let Some(last) = previous {
            data.bytes(last);
        }
        data.uuid(uuid);
        let mut hash = Sha256::new();
        hash.update(salt.to_be_bytes());
        hash.update(timestamp.div_euclid(1000).to_be_bytes());
        hash.update(message.as_bytes());
        hash.update([70]);
        for (sender, proof) in seen {
            hash.update([70]);
            hash.update(sender.to_be_bytes());
            hash.update(proof);
        }
        data.bytes(&hash.finalize());
    }
    data.data
}

fn acknowledge(w: &mut Writer, seen: &Seen) {
    w.varint(seen.len() as i32);
    for (sender, proof) in seen {
        w.uuid(*sender);
        w.byte_array(proof);
    }
    w.bool(false);
}

impl Context {
    pub(super) fn new(p: i32) -> Option<Arc<Self>> {
        matches!(p, 759 | 760).then(|| {
            Arc::new(Self {
                p,
                state: Default::default(),
            })
        })
    }

    /// The v1 service certificate is different from its UUID-bound v2 variant.
    pub fn set_profile(&self, uuid: u128, public: &ProfileKey, v1: Option<&[u8]>) -> bool {
        let mut key = public.clone();
        if self.p == 759 {
            let Some(sig) = v1 else { return false };
            key.signature = sig.to_owned();
        }
        if key.key.is_empty()
            || key.key.len() > 4096
            || key.signature.is_empty()
            || key.signature.len() > 4096
        {
            return false;
        }
        let mut state = self.state.lock().unwrap();
        if state.profile.is_some() {
            return false;
        }
        state.profile = Some((uuid, key));
        true
    }

    pub fn matches(&self, uuid: u128, public: &ProfileKey) -> bool {
        self.state
            .lock()
            .unwrap()
            .profile
            .as_ref()
            .is_some_and(|(id, key)| {
                *id == uuid && key.key == public.key && key.expires_at == public.expires_at
            })
    }

    pub(super) fn hello(&self, w: &mut Writer, uuid: u128) {
        let state = self.state.lock().unwrap();
        let profile = state.profile.as_ref().filter(|(id, _)| *id == uuid);
        w.bool(profile.is_some());
        if let Some((_, key)) = profile {
            w.i64(key.expires_at);
            w.byte_array(&key.key);
            w.byte_array(&key.signature);
        }
    }

    /// A 4-byte challenge is signed only after the normal session join succeeds.
    pub fn prove(&self, uuid: u128, key: &RsaPrivateKey, challenge: &[u8]) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        if challenge.len() != 4
            || !state
                .profile
                .as_ref()
                .is_some_and(|(id, k)| *id == uuid && k.key == key.public_der())
        {
            return Err(fail("invalid login challenge or profile"));
        }
        let mut salt = [0u8; 8];
        crate::crypto::random_bytes(&mut salt)?;
        let mut proof = challenge.to_vec();
        proof.extend_from_slice(&salt);
        let signed = key.sign(SignatureHash::Sha256, &proof)?;
        state.proof = Some((
            i64::from_be_bytes(salt),
            signature(&signed).ok_or_else(|| fail("wrong profile key size"))?,
        ));
        Ok(())
    }
    pub(super) fn key(&self, w: &mut Writer, token: &[u8]) {
        if let Some((salt, signed)) = self.state.lock().unwrap().proof.take() {
            w.bool(false);
            w.i64(salt);
            w.byte_array(&signed);
        } else {
            w.bool(true);
            w.byte_array(token);
        }
    }

    /// Sign only a manually submitted message (or the signable arguments
    /// parsed from a command). Publish a whole command as one chain change.
    pub fn sign(
        &self,
        uuid: u128,
        key: &RsaPrivateKey,
        values: &[&str],
        timestamp: i64,
        salt: i64,
    ) -> Option<Vec<Signature>> {
        if values.is_empty() || values.len() > 8 {
            return None;
        }
        let mut state = self.state.lock().unwrap();
        let (id, public) = state.profile.as_ref()?;
        if *id != uuid || public.has_expired(timestamp) || public.key != key.public_der() {
            return None;
        }
        let mut last = state.previous;
        let mut signatures = Vec::new();
        for text in values {
            let data = signed_payload(
                self.p,
                uuid,
                last.as_ref(),
                text,
                timestamp,
                salt,
                &state.seen,
            );
            let sig = signature(&key.sign(SignatureHash::Sha256, &data).ok()?)?;
            signatures.push(sig);
            last = Some(sig);
        }
        // A mod can cancel a packet. Keep the handoff bounded even in that case.
        let snapshot = state.seen.clone();
        if state.prepared.len() >= 64 {
            state.prepared.pop_front();
        }
        state.prepared.push_back((signatures[0], snapshot));
        state.previous = last;
        Some(signatures)
    }

    pub(super) fn received(&self, sender: u128, bytes: &[u8]) -> Option<Vec<u8>> {
        if self.p != 760 {
            return None;
        }
        let sig = signature(bytes)?;
        let mut state = self.state.lock().unwrap();
        if state.seen.iter().any(|(id, s)| *id == sender && *s == sig) {
            return None;
        }
        state.seen.retain(|(id, _)| *id != sender);
        state.seen.insert(0, (sender, sig));
        state.seen.truncate(5);
        state.pending += 1;
        if state.pending <= 64 || !state.prepared.is_empty() {
            return None;
        }
        let mut w = Writer::new();
        acknowledge(&mut w, &state.seen);
        state.pending = 0;
        Some(w.data)
    }

    pub(super) fn write(&self, command: bool, r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
        w.string(&r.string(256)?);
        w.i64(r.i64()?);
        w.i64(r.i64()?);
        let n = if command {
            r.count(8)?
        } else {
            usize::from(r.bool()?)
        };
        let mut args = Vec::new();
        for _ in 0..n {
            let name = if command {
                r.string(16)?
            } else {
                String::new()
            };
            args.push((name, r.bytes(256)?));
        }
        let mut state = self.state.lock().unwrap();
        // Never reuse a signature generated for 26.3, or sign mod-provided bytes.
        let snapshot = args.first().and_then(|(_, sig)| {
            let i = state
                .prepared
                .iter()
                .position(|(s, _)| s.as_slice() == *sig)?;
            state.prepared.remove(i).map(|(_, seen)| seen)
        });
        if snapshot.is_none() {
            args.clear();
        }
        if command {
            w.varint(args.len() as i32);
            for (name, sig) in args {
                w.string(&name);
                w.byte_array(sig);
            }
        } else {
            w.byte_array(args.first().map_or(&[], |(_, s)| *s));
        }
        w.bool(false); // no chat preview requested
        if self.p == 760 {
            let seen = snapshot.as_ref().unwrap_or(&state.seen);
            acknowledge(w, seen);
            if *seen == state.seen {
                state.pending = 0;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rsa::tests::{CHAT_KEY_PKCS8, hex};
    const ID: u128 = 0x00112233445566778899aabbccddeeff;
    const TIME: i64 = 1700000123456;
    const TEXT: &str = "你好 \"world\"";

    #[test]
    fn separate_domains_and_the_previous_message_link() {
        let data = signed_payload(759, ID, None, TEXT, TIME, -9001, &vec![]);
        assert_eq!(
            data,
            hex(
                "ffffffffffffdcd700112233445566778899aabbccddeeff000000006553f17b7b2274657874223a22e4bda0e5a5bd205c22776f726c645c22227d"
            )
        );
        assert_eq!(&data[32..], r#"{"text":"你好 \"world\""}"#.as_bytes());
        let data = signed_payload(760, ID, None, TEXT, TIME, -9001, &vec![]);
        assert_eq!(
            data,
            hex(
                "00112233445566778899aabbccddeeff0d2566202896348404416a9634f2dabc2623365fcbaa653f9234331e047cc8e9"
            )
        );
        let data = signed_payload(
            760,
            ID,
            Some(&[0x23; 256]),
            TEXT,
            TIME,
            -9001,
            &vec![(ID, [0x42; 256])],
        );
        assert_eq!(data[..256], [0x23; 256]);
        assert_eq!(
            data[256..],
            hex(
                "00112233445566778899aabbccddeeffb403b21dedfe1a34d8fa9edceecbaf76c29fc0b0ccb18db16f5d2fb19a10062d"
            )
        );
    }

    #[test]
    fn profile_nonce_and_chat_match_the_bound_key_only() {
        let key = RsaPrivateKey::from_der(&hex(CHAT_KEY_PKCS8)).unwrap();
        let public = ProfileKey {
            expires_at: TIME + 100,
            key: key.public_der(),
            signature: vec![2; 64],
        };
        for p in [759, 760] {
            let c = Context::new(p).unwrap();
            if p == 759 {
                assert!(!c.set_profile(ID, &public, None));
            }
            assert!(c.set_profile(ID, &public, Some(&[1; 64])));
            assert!(!c.matches(ID + 1, &public));
            let mut w = Writer::new();
            c.hello(&mut w, ID);
            let mut r = Reader::new(&w.data);
            assert!(r.bool().unwrap());
            assert_eq!(r.i64().unwrap(), TIME + 100);
            assert_eq!(r.byte_array(4096).unwrap(), public.key);
            assert_eq!(
                r.byte_array(4096).unwrap(),
                vec![if p == 759 { 1 } else { 2 }; 64]
            );
            let challenge = [8, 9, 10, 11];
            assert!(c.prove(ID + 1, &key, &challenge).is_err());
            assert!(c.prove(ID, &key, &[0; 8]).is_err());
            c.prove(ID, &key, &challenge).unwrap();
            let mut w = Writer::new();
            c.key(&mut w, &[]);
            let mut r = Reader::new(&w.data);
            assert!(!r.bool().unwrap());
            let mut proof = challenge.to_vec();
            proof.extend_from_slice(r.bytes(8).unwrap());
            assert!(
                key.public
                    .verify(SignatureHash::Sha256, &proof, &r.byte_array(4096).unwrap())
            );
            assert!(r.rest().is_empty());
            assert!(c.sign(ID + 1, &key, &[TEXT], TIME, -9001).is_none());
            assert!(c.sign(ID, &key, &[TEXT], TIME + 101, -9001).is_none());
            let sig = c.sign(ID, &key, &[TEXT], TIME, -9001).unwrap()[0];
            let input = signed_payload(p, ID, None, TEXT, TIME, -9001, &vec![]);
            assert!(key.public.verify(SignatureHash::Sha256, &input, &sig));
            let _ = c.received(ID, &[0x42; 256]);
            let mut old = Writer::new();
            let mut packet = Writer::new();
            packet.string(TEXT);
            packet.i64(TIME);
            packet.i64(-9001);
            packet.bool(true);
            packet.bytes(&sig);
            c.write(false, &mut Reader::new(&packet.data), &mut old)
                .unwrap();
            let mut r = Reader::new(&old.data);
            assert_eq!(r.string(256).unwrap(), TEXT);
            assert_eq!(r.i64().unwrap(), TIME);
            assert_eq!(r.i64().unwrap(), -9001);
            assert_eq!(r.byte_array(256).unwrap(), sig);
            assert!(!r.bool().unwrap());
            if p == 760 {
                assert_eq!(r.varint().unwrap(), 0);
                assert!(!r.bool().unwrap());
            }
            assert!(r.rest().is_empty());
            // Unrecognised or replayed signatures are not reused.
            let mut unsigned = Writer::new();
            c.write(false, &mut Reader::new(&packet.data), &mut unsigned)
                .unwrap();
            let mut r = Reader::new(&unsigned.data);
            r.string(256).unwrap();
            r.bytes(16).unwrap();
            assert_eq!(r.varint().unwrap(), 0);
            let args = c.sign(ID, &key, &["one", "two"], TIME, 23).unwrap();
            let mut cmd = Writer::new();
            cmd.string("example one two");
            cmd.i64(TIME);
            cmd.i64(23);
            cmd.varint(2);
            cmd.string("first");
            cmd.bytes(&args[0]);
            cmd.string("second");
            cmd.bytes(&args[1]);
            let mut w = Writer::new();
            c.write(true, &mut Reader::new(&cmd.data), &mut w).unwrap();
            let mut r = Reader::new(&w.data);
            r.string(256).unwrap();
            r.bytes(16).unwrap();
            assert_eq!(r.varint().unwrap(), 2);
            for (name, signature) in ["first", "second"].into_iter().zip(args) {
                assert_eq!(r.string(16).unwrap(), name);
                assert_eq!(r.byte_array(256).unwrap(), signature);
            }
            assert!(!r.bool().unwrap());
            if p == 760 {
                assert_eq!(r.varint().unwrap(), 1);
                assert_eq!(r.uuid().unwrap(), ID);
                assert_eq!(r.byte_array(256).unwrap(), [0x42; 256]);
                assert!(!r.bool().unwrap());
            }
            assert!(r.rest().is_empty());
        }
    }

    #[test]
    fn last_seen_is_newest_first_and_has_one_entry_per_sender() {
        let c = Context::new(760).unwrap();
        assert!(c.received(7, &[]).is_none());
        for n in 0..64 {
            assert!(c.received(n % 7, &[n as u8; 256]).is_none());
        }
        let ack = c.received(0, &[64; 256]).unwrap();
        let mut r = Reader::new(&ack);
        assert_eq!(r.varint().unwrap(), 5);
        for (sender, value) in [(0, 64), (6, 62), (5, 61), (4, 60), (3, 59)] {
            assert_eq!(r.uuid().unwrap(), sender);
            assert_eq!(r.byte_array(256).unwrap(), [value; 256]);
        }
        assert!(!r.bool().unwrap());
        assert!(r.rest().is_empty());
    }
}

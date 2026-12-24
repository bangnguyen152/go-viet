//! Signs the description of a release.
//!
//! `sign_update keygen <secret file> <public file>`
//! `sign_update sign <file> <public file>` writes `<file>.minisig`, with the
//! secret key from the environment variable GO_VIET_SIGNING_KEY.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;

use minisign::{KeyAlgorithm, KeyPair, PublicKeyBox, SecretKeyBox};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match &args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["keygen", secret, public] => {
            let keys = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)?;
            // Never replace a key: installed copies trust only the old one.
            let create = |path| OpenOptions::new().write(true).create_new(true).open(path);
            create(secret)?.write_all(keys.sk.to_box(None)?.into_string().as_bytes())?;
            create(public)?.write_all(keys.pk.to_box()?.into_string().as_bytes())?;
        }
        ["sign", file, public] => {
            let secret = std::env::var("GO_VIET_SIGNING_KEY")?;
            let secret = SecretKeyBox::from_string(&secret)?.into_unencrypted_secret_key()?;
            let public = PublicKeyBox::from_string(&fs::read_to_string(public)?)?;
            let data = fs::read(file)?;
            // Fails if the two keys do not belong together.
            let signature = minisign::sign(
                Some(&public.into_public_key()?),
                &secret,
                &data[..],
                None,
                None,
            )?;
            fs::write(format!("{file}.minisig"), signature.into_string())?;
        }
        _ => return Err("usage: sign_update keygen|sign ...".into()),
    }
    Ok(())
}

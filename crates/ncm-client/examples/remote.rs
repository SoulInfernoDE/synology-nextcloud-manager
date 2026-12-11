//! Tries the remote access of a NAS from the command line:
//!
//!   NCM_BASE=https://nas.example.com:5001 NCM_USER=admin NCM_PASSWORD=… \
//!     cargo run -p ncm-client --example remote
//!
//! Signs in with the DSM account (accepting the certificate shown, like a
//! user would after checking it), reads the API, switches remote access on,
//! pairs a fresh device key and repeats the call with signed requests.

use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = std::env::var("NCM_BASE")?;
    let user = std::env::var("NCM_USER")?;
    let password = std::env::var("NCM_PASSWORD")?;
    let mut pin = std::env::var("NCM_PIN").ok();
    let client = loop {
        match ncm_client::Client::sign_in(&base, pin.clone(), &user, &password, None).await {
            Ok(c) => break c,
            Err(ncm_client::Error::UnknownCertificate(f)) if pin.is_none() => {
                println!("certificate {f} (accepted for this test)");
                pin = Some(f);
            }
            Err(e) => return Err(e.into()),
        }
    };
    let info = client.info().await?;
    println!(
        "signed in as {} ({:?}), helper {:?}, remote access {}",
        info.session.user, info.session.mode, info.helper.state, info.settings.remote_access
    );
    // Remote access and pairing need the password confirmed.
    client.json::<serde_json::Value>("POST", "/api/v1/auth/step-up", Some(serde_json::json!({ "password": password }))).await?;
    let offer: ncm_api::PairingOffer = client.json("POST", "/api/v1/devices/pairing", None).await?;
    println!("pairing code valid until {}", offer.expires_at);
    let key: Arc<dyn ncm_client::Signer> = Arc::new(ncm_client::SoftwareKey::generate());
    let (device, answer) = ncm_client::Client::pair(&offer.qr, "Test device", key.clone()).await?;
    println!("paired as device {} for {}", answer.device_id, answer.user);
    let signed = device.info().await?;
    println!("signed request: user {} mode {:?}", signed.session.user, signed.session.mode);
    let again = ncm_client::Client::pair(&offer.qr, "Second try", key.clone()).await;
    println!("pairing code used twice: {}", again.err().map_or("accepted (wrong)".into(), |e| e.to_string()));
    client.json::<serde_json::Value>("DELETE", &format!("/api/v1/devices/{}", answer.device_id), None).await?;
    let revoked = device.info().await;
    println!("after revoking: {}", revoked.err().map_or("still works (wrong)".into(), |e| e.to_string()));
    Ok(())
}

//! The pairing against a real Vizamba Activity service: `VIZAMBA_TEST_ACTIVITY=http://127.0.0.1:4541 cargo test -p vizamba-core --test pairing_live -- --ignored`.

use vizamba_core::activity::ActivityClient;
use vizamba_core::pairing::{parse_link, Login, Pairing};

#[tokio::test]
#[ignore]
async fn a_login_travels_through_the_service_sealed() {
    let service = std::env::var("VIZAMBA_TEST_ACTIVITY").expect("set VIZAMBA_TEST_ACTIVITY to a running service");
    let client = ActivityClient::new(&service).unwrap();
    // The computer shows the code and waits; nothing is there yet.
    let pairing = Pairing::new();
    assert_eq!(client.pair_get(&pairing.id).await.unwrap(), None);
    // The phone reads the code and leaves the sealed login.
    let link = parse_link(&pairing.link(&service)).unwrap();
    let login = Login { server: "https://music.example.com".into(), user: "alice".into(), password: "p&ss=w0rd?#ü".into(), activity: Some(service.clone()) };
    client.pair_put(&link.id, link.seal(&login)).await.unwrap();
    // The computer picks it up, once, and opens it.
    let sealed = client.pair_get(&pairing.id).await.unwrap().expect("it is there now");
    assert_eq!(pairing.open(&sealed), Some(login));
    assert_eq!(client.pair_get(&pairing.id).await.unwrap(), None);
}

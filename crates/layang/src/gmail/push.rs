// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! A `UnifiedPush` delivery only wakes history replay. Neither the distributor nor the relay
//! supplies mail, notification text, or a cursor.
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use ashpd::zbus::{
    self, Connection, Proxy,
    message::Header,
    wire::{OwnedVariant, Variant},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use engine::oauth::DesktopEvent;
use engine::sync::Request;
use futures_util::StreamExt;
use zeroize::Zeroizing;

use super::{Gmail, Session, err, now_ms};

const SERVICE: &str = "io.github.maman.Layang";
const DISTRIBUTOR: &str = "org.unifiedpush.Distributor.kde";
const INSTANCE: &str = "unifiedpush/instance";
const REGISTRATION: &str = "push/registration";
const HOUR: i64 = 3_600_000;
type Args = HashMap<String, OwnedVariant>;

struct Keys {
    id: String,
    pair: Box<dyn ece::LocalKeyPair>,
    auth: Zeroizing<[u8; 16]>,
}

// Cross-host clock differences are estimates. Ignore skew and implausible timestamps
// rather than printing a negative duration or an epoch value as a latency.
pub(super) fn elapsed_ms(end: i64, start: i64) -> Option<i64> {
    end.checked_sub(start).filter(|ms| (0..=24 * HOUR).contains(ms))
}

#[derive(serde::Serialize)]
pub(super) struct WakeTiming {
    #[serde(skip)]
    pub(super) arrival: Instant,
    pubsub_ms: Option<i64>,
    relay_prepare_ms: Option<i64>,
    transport_ms: Option<i64>,
    decrypt_us: u128,
}

impl Keys {
    fn accept(&self, data: &[u8]) -> Option<WakeTiming> {
        #[derive(serde::Deserialize)]
        struct Wake {
            v: u8,
            r: Vec<String>,
            #[serde(default)]
            timing: serde_json::Value,
        }
        let arrival = Instant::now();
        let now = now_ms();
        // ece allocates a buffer of the sender's declared record size before authentication.
        let rs = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
        if data.len() > 4096 || !(18..=4096).contains(&rs) {
            return None;
        }
        let key = self.pair.raw_components().ok()?;
        let body = ece::decrypt(&key, &*self.auth, data).ok()?;
        let wake: Wake = serde_json::from_slice(&body).ok()?;
        if wake.v != 1 || !wake.r.contains(&self.id) {
            return None;
        }
        let published = wake.timing["published"].as_i64();
        let received = wake.timing["received"].as_i64();
        let prepared = wake.timing["prepared"].as_i64();
        Some(WakeTiming {
            arrival,
            pubsub_ms: received.zip(published).and_then(|(end, start)| elapsed_ms(end, start)),
            relay_prepare_ms: prepared.zip(received).and_then(|(end, start)| elapsed_ms(end, start)),
            transport_ms: prepared.and_then(|start| elapsed_ms(now, start)),
            decrypt_us: arrival.elapsed().as_micros(),
        })
    }
}

enum Event {
    Endpoint(String),
    Gone,
    Wake(WakeTiming),
}

struct Connector {
    token: String,
    owner: String,
    keys: Arc<Keys>,
    events: Sender<Event>,
    desktop: Sender<DesktopEvent>,
}

impl Connector {
    fn valid(&self, header: &Header<'_>, args: &Args) -> bool {
        header.sender().is_some_and(|s| s.as_str() == self.owner)
            && args.get("token").and_then(|v| <&str>::try_from(v).ok()) == Some(&self.token)
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
        let _ = self.desktop.send(DesktopEvent::Push);
    }
}

#[allow(clippy::needless_pass_by_value)] // zbus dispatches owned headers and dictionaries.
#[zbus::interface(name = "org.unifiedpush.Connector2", crate = "ashpd::zbus")]
impl Connector {
    fn new_endpoint(&self, mut args: Args, #[zbus(header)] header: Header<'_>) -> Args {
        if self.valid(&header, &args)
            && let Some(endpoint) = args.remove("endpoint").and_then(|v| String::try_from(v).ok())
            && endpoint.starts_with("https://")
            && endpoint.len() <= 1000
        {
            self.emit(Event::Endpoint(endpoint));
        }
        Args::new()
    }

    fn unregistered(&self, args: Args, #[zbus(header)] header: Header<'_>) -> Args {
        if self.valid(&header, &args) {
            self.emit(Event::Gone);
        }
        Args::new()
    }

    fn message(&self, mut args: Args, #[zbus(header)] header: Header<'_>) -> Args {
        if !self.valid(&header, &args) {
            return Args::new();
        }
        if let Some(data) = args.remove("message").and_then(|v| Vec::<u8>::try_from(v).ok())
            && let Some(timing) = self.keys.accept(&data)
        {
            self.emit(Event::Wake(timing));
        }
        args.retain(|key, _| key == "id");
        args
    }
}

async fn distributor(bus: &Connection) -> zbus::Result<Proxy<'_>> {
    Proxy::new(bus, DISTRIBUTOR, "/org/unifiedpush/Distributor", "org.unifiedpush.Distributor2").await
}

pub(super) fn unregister(mut session: Session) -> Result<(), String> {
    let Some(id) = session.reader.setting(REGISTRATION).map_err(err)? else { return Ok(()) };
    let relay = std::env::var("LAYANG_PUSH_RELAY").map_err(|_| "set LAYANG_PUSH_RELAY to the original relay")?;
    if !relay.starts_with("https://") {
        return Err("the relay must use HTTPS".into());
    }
    let gmail = &mut session.gmail;
    let identity = gmail.access.identity(&gmail.http, &gmail.client, &gmail.sub).map_err(err)?;
    let url = format!("{}/register", relay.trim_end_matches('/'));
    let body = serde_json::json!({"reg_id": id}).to_string();
    let res = gmail.http.delete_json(&url, &identity, body).map_err(err)?;
    drop(identity);
    if res.status != 204 {
        return Err(format!("relay returned {}", res.status));
    }
    // Gmail's users.stop would also revoke delivery to the account's other devices.
    if let Some(token) = session.reader.setting(INSTANCE).map_err(err)? {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(err)?;
        let result: zbus::Result<Args> = rt.block_on(async {
            let bus = Connection::session().await?;
            let args = HashMap::from([("token", Variant::from(token.as_str()))]);
            distributor(&bus).await?.call("Unregister", &(args,)).await
        });
        if result.is_err() {
            return Err("removed from relay; KDE distributor did not confirm removal".into());
        }
    }
    Ok(())
}

async fn listen(
    token: &str,
    keys: Arc<Keys>,
    events: Sender<Event>,
    desktop: Sender<DesktopEvent>,
) -> Result<(), Box<dyn std::error::Error>> {
    let bus = Connection::session().await?;
    let proxy = distributor(&bus).await?;
    let mut changes = proxy.receive_owner_changed().await?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await?;
    let owner = dbus.get_name_owner(DISTRIBUTOR.try_into()?).await?.to_string();
    let connector = Connector { token: token.to_owned(), owner, keys, events, desktop };
    bus.object_server().at("/org/unifiedpush/Connector", connector).await?;
    bus.request_name(SERVICE).await?;
    let args = HashMap::from([
        ("service", Variant::from(SERVICE)),
        ("token", Variant::from(token)),
        ("description", Variant::from("Layang")),
    ]);
    let result: Args = proxy.call("Register", &(args,)).await?;
    if result.get("success").and_then(|v| <&str>::try_from(v).ok()) == Some("REGISTRATION_SUCCEEDED") {
        changes.next().await;
    }
    Ok(())
}

#[derive(Default)]
struct Health {
    first_miss: Option<i64>,
    degraded_until: i64,
}

impl Health {
    fn observe(&mut self, now: i64, received: i64) {
        if now < self.degraded_until || now.saturating_sub(received) <= 120_000 {
            return;
        }
        if self.first_miss.is_some_and(|t| now - t < HOUR) {
            self.degraded_until = now + HOUR;
            self.first_miss = None;
        } else {
            self.first_miss = Some(now);
        }
    }
}

enum Watch {
    Inactive,
    AwaitingWake,
    Active,
}

pub(super) struct Channel {
    relay: String,
    topic: String,
    keys: Arc<Keys>,
    events: Receiver<Event>,
    endpoint: Option<String>,
    renew_at: i64,
    watch: Watch,
    health: Health,
}

impl Channel {
    pub(super) fn start(
        session: &Session,
        handle: &tokio::runtime::Handle,
        desktop: Sender<DesktopEvent>,
    ) -> Result<Option<Self>, String> {
        let (Ok(relay), Ok(topic)) = (std::env::var("LAYANG_PUSH_RELAY"), std::env::var("LAYANG_PUSH_TOPIC")) else {
            return Ok(None);
        };
        if !relay.starts_with("https://") || !topic.starts_with("projects/") || !topic.contains("/topics/") {
            return Err("invalid push configuration".into());
        }
        // Stable opaque identifiers, independent of the account address. Rotate encryption keys on startup.
        let identifier = |name| -> Result<String, String> {
            if let Some(id) = session.reader.setting(name).map_err(err)? {
                return Ok(id);
            }
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes).map_err(err)?;
            let id = B64.encode(bytes);
            session.store.set_setting(name, &id).map_err(err)?;
            Ok(id)
        };
        let token = identifier(INSTANCE)?;
        let (pair, auth) = ece::generate_keypair_and_auth_secret().map_err(err)?;
        let keys = Arc::new(Keys { id: identifier(REGISTRATION)?, pair, auth: Zeroizing::new(auth) });
        let (tx, events) = mpsc::channel();
        let receiver = keys.clone();
        handle.spawn(async move {
            loop {
                let _ = listen(&token, receiver.clone(), tx.clone(), desktop.clone()).await;
                if tx.send(Event::Gone).is_err() {
                    break;
                }
                let _ = desktop.send(DesktopEvent::Push);
                tokio::time::sleep(Duration::from_mins(5)).await;
            }
        });
        Ok(Some(Self {
            relay,
            topic,
            keys,
            events,
            endpoint: None,
            renew_at: 0,
            watch: Watch::Inactive,
            health: Health::default(),
        }))
    }

    fn register(&self, gmail: &mut Gmail, endpoint: &str) -> Result<i64, String> {
        let identity = gmail.access.identity(&gmail.http, &gmail.client, &gmail.sub).map_err(err)?;
        let body = serde_json::json!({"reg_id": self.keys.id, "endpoint": endpoint,
            "p256dh": B64.encode(self.keys.pair.pub_as_raw().map_err(err)?), "auth": B64.encode(*self.keys.auth),
            "timing": gmail.timing.is_some()});
        let url = format!("{}/register", self.relay.trim_end_matches('/'));
        let res = gmail.http.post_json(&url, &identity, body.to_string()).map_err(err)?;
        drop(identity);
        if res.status != 204 {
            return Err(format!("relay returned {}", res.status));
        }
        let response = gmail.fetch(&Request::Watch { topic: self.topic.clone() }).map_err(err)?;
        let watch: serde_json::Value = serde_json::from_str(&response).map_err(err)?;
        let expiry =
            watch["expiration"].as_str().and_then(|s| s.parse::<i64>().ok()).ok_or("missing watch expiration")?;
        let now = now_ms();
        if expiry <= now + 60_000 {
            return Err("watch expired".into());
        }
        Ok((now + 24 * HOUR).min(expiry - 60_000))
    }

    pub(super) fn update(&mut self, gmail: &mut Gmail) -> Option<WakeTiming> {
        let mut latest = None;
        for event in self.events.try_iter() {
            match event {
                Event::Wake(timing) => {
                    latest = Some(timing);
                    if matches!(self.watch, Watch::AwaitingWake) {
                        self.watch = Watch::Active;
                        println!("private push active");
                    }
                }
                Event::Endpoint(endpoint) if self.endpoint.as_ref() != Some(&endpoint) => {
                    self.endpoint = Some(endpoint);
                    self.renew_at = 0;
                    self.watch = Watch::Inactive;
                }
                Event::Endpoint(_) => (),
                Event::Gone => {
                    self.endpoint = None;
                    self.watch = Watch::Inactive;
                }
            }
        }
        if let Some(endpoint) = &self.endpoint
            && now_ms() >= self.renew_at
        {
            match self.register(gmail, endpoint) {
                Ok(next) => {
                    // A successful watch does not prove that Pub/Sub reaches this device.
                    self.watch = Watch::AwaitingWake;
                    self.renew_at = next;
                    println!("Gmail watch registered; polling until the first encrypted wake");
                }
                Err(error) => {
                    eprintln!("push: {error}; polling");
                    self.watch = Watch::Inactive;
                    self.renew_at = now_ms() + 300_000;
                }
            }
        }
        latest
    }

    pub(super) fn interval(&mut self, woke: bool, incoming: Option<i64>) -> Duration {
        let now = now_ms();
        if !matches!(self.watch, Watch::Active) {
            return Duration::from_mins(1);
        }
        if !woke && let Some(ts) = incoming {
            self.health.observe(now, ts);
        }
        let minutes = if now < self.health.degraded_until { 1 } else { 15 };
        Duration::from_mins(minutes).min(Duration::from_millis(self.renew_at.max(now).abs_diff(now)))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_an_authenticated_wake_for_this_registration_is_accepted() {
        let (pair, auth) = ece::generate_keypair_and_auth_secret().unwrap();
        let public = pair.pub_as_raw().unwrap();
        let keys = Keys { id: "here".into(), pair, auth: Zeroizing::new(auth) };
        let mut data = ece::encrypt(&public, &auth, br#"{"v":1,"r":["here"]}"#).unwrap();
        assert!(keys.accept(&data).unwrap().pubsub_ms.is_none());
        assert!(keys.accept(&ece::encrypt(&public, &auth, br#"{"v":1,"r":["elsewhere"]}"#).unwrap()).is_none());
        data[96] ^= 1;
        assert!(keys.accept(&data).is_none());
        data[16..20].fill(255);
        assert!(keys.accept(&data).is_none());
    }

    #[test]
    fn wake_reports_only_durations_even_with_clock_skew() {
        let (pair, auth) = ece::generate_keypair_and_auth_secret().unwrap();
        let public = pair.pub_as_raw().unwrap();
        let keys = Keys { id: "private".into(), pair, auth: Zeroizing::new(auth) };
        let body = br#"{"v":1,"r":["private"],"timing":{"published":1700000000000,"received":1700000000123,"prepared":1700000000168}}"#;
        let wake = keys.accept(&ece::encrypt(&public, &auth, body).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(&wake).unwrap(),
            serde_json::json!({
                "pubsub_ms":123,"relay_prepare_ms":45,"transport_ms":null,"decrypt_us":wake.decrypt_us
            })
        );
        assert_eq!(elapsed_ms(10, 11), None);
    }

    #[test]
    fn two_late_polls_within_an_hour_degrade_for_one_hour() {
        let mut health = Health::default();
        health.observe(HOUR, HOUR - 120_000);
        health.observe(HOUR + 1, 0);
        health.observe(2 * HOUR + 1, 0);
        assert_eq!(health.degraded_until, 0);
        health.observe(2 * HOUR + 2, 0);
        assert_eq!(health.degraded_until, 3 * HOUR + 2);
    }
}

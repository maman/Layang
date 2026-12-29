//! Linux desktop adapter. Keep D-Bus responsive while the account worker blocks on HTTPS or the vault.
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant, SystemTime};

use ashpd::desktop::inhibit::{CreateMonitorOptions, InhibitProxy, SessionState};
use ashpd::desktop::notification::{Notification, NotificationProxy};
use ashpd::zbus::{Connection, Proxy};
use futures_util::StreamExt;

use super::{AccountAccess, Session, engine_heap, err, push::Channel};
use engine::oauth::DesktopEvent;

pub(super) fn run() -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    // A failed desktop monitor must disconnect the worker even before push starts.
    let tx = Arc::new(tx);
    let push_events = Arc::downgrade(&tx);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(err)?;
    let handle = runtime.handle().clone();
    std::thread::spawn(move || {
        engine_heap::tag_thread();
        if let Err(error) = runtime.block_on(monitor((*tx).clone())) {
            eprintln!("desktop monitor: {error}");
        }
    });

    let access = AccountAccess::watch(rx).map_err(err)?;
    let mut session = Session::open()?;
    session.gmail.access = access;
    let sender = (*push_events.upgrade().ok_or("desktop monitor stopped")?).clone();
    let mut push = Channel::start(&session, &handle, sender).unwrap_or_else(|error| {
        eprintln!("push: {error}; polling");
        None
    });
    loop {
        let woke = push.as_mut().is_some_and(|channel| channel.update(&mut session.gmail));
        let sync = session.sync(50);
        if let Err(error) = &sync {
            eprintln!("sync: {error}");
        }
        let access = &mut session.gmail.access;
        if access.update_desktop().map_err(err)? {
            continue;
        }
        let interval = match &mut push {
            Some(channel) if sync.is_ok() => channel.interval(woke, session.new_mail),
            _ => Duration::from_mins(1),
        };
        if !access.paused() && session.new_mail.take().is_some() {
            handle.spawn(async {
                if let Err(error) = notify().await {
                    eprintln!("notification: {error}");
                }
            });
        }
        access.wait(interval).map_err(err)?;
    }
}

async fn monitor(tx: Sender<DesktopEvent>) -> Result<(), Box<dyn std::error::Error>> {
    let portal = InhibitProxy::with_connection(Connection::session().await?).await?;
    let mut states = portal.receive_state_changed().await?;
    let session = portal.create_monitor(None, CreateMonitorOptions::default()).await?;
    let mut closed = session.receive_closed().await?;
    let sleep = watch_sleep(tx.clone());
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            () = &mut sleep => break,
            _ = closed.next() => break,
            state = states.next() => {
                let Some(state) = state else { break };
                match state.session_state() {
                    SessionState::Ending => break,
                    SessionState::QueryEnd => portal.query_end_response(&session).await?,
                    SessionState::Running => tx.send(if state.screensaver_active() {
                        DesktopEvent::Locked
                    } else {
                        DesktopEvent::Unlocked
                    })?,
                }
            }
        }
    }
    Ok(())
}

async fn watch_sleep(tx: Sender<DesktopEvent>) {
    if let Err(error) = logind(&tx).await {
        eprintln!("sleep monitor: {error}; detecting resume by clock gap");
    }
    // Flatpak may hide logind. Linux monotonic time excludes sleep, wall time includes it.
    loop {
        let wall = SystemTime::now();
        let start = Instant::now();
        tokio::time::sleep(Duration::from_secs(2)).await;
        if wall.elapsed().unwrap_or_default() > start.elapsed() + Duration::from_secs(1)
            && (tx.send(DesktopEvent::Suspend).is_err() || tx.send(DesktopEvent::Resume).is_err())
        {
            break;
        }
    }
}

async fn logind(tx: &Sender<DesktopEvent>) -> Result<(), Box<dyn std::error::Error>> {
    let bus = Connection::system().await?;
    let manager =
        Proxy::new(&bus, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager").await?;
    let mut signals = manager.receive_signal("PrepareForSleep").await?;
    // A filtered system bus may accept match rules but hide the service itself.
    if manager.get_property::<bool>("PreparingForSleep").await? {
        tx.send(DesktopEvent::Suspend)?;
    }
    while let Some(signal) = signals.next().await {
        tx.send(if signal.body().deserialize::<bool>()? { DesktopEvent::Suspend } else { DesktopEvent::Resume })?;
    }
    Ok(())
}

async fn notify() -> Result<(), ashpd::Error> {
    NotificationProxy::with_connection(Connection::session().await?)
        .await?
        .add_notification("new-mail", Notification::new("New mail in Layang"))
        .await
}

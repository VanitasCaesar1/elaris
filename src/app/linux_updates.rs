// SPDX-License-Identifier: GPL-3.0-only

//! Application-wide Linux updates. Network and staging work run on one worker.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, mpsc};
use std::time::{Duration, SystemTime};

use elaris_updater::linux::{self, AvailableUpdate, Installation, PreparedUpdate, Trust};
use elaris_updater::{Channel, Service, State, Version};

const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

enum Request {
    Check,
    Download,
}

struct Shared {
    service: Service,
    send: mpsc::SyncSender<Request>,
    checks: bool,
    downloads: bool,
    restart: bool,
    approved: bool,
    last_check: Option<SystemTime>,
    prepared: Option<(Installation, PreparedUpdate)>,
}

static UPDATER: OnceLock<Mutex<Shared>> = OnceLock::new();
static REVISION: AtomicU64 = AtomicU64::new(0);

fn lock() -> Option<MutexGuard<'static, Shared>> {
    UPDATER.get().map(|slot| {
        slot.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    })
}

#[cfg(elaris_linux_update_trust)]
fn trust() -> Option<Trust<'static>> {
    Some(Trust {
        root: include_bytes!(env!("ELARIS_LINUX_ROOT_PATH")),
        repository: env!("ELARIS_LINUX_REPOSITORY"),
    })
}

#[cfg(not(elaris_linux_update_trust))]
fn trust() -> Option<Trust<'static>> {
    None
}

pub(crate) fn start(checks: bool, downloads: bool) {
    static START: OnceLock<()> = OnceLock::new();
    START.get_or_init(|| {
        if env!("ELARIS_CHANNEL") == "alpha"
            && !cfg!(all(debug_assertions, feature = "linux-updates-test-feed"))
        {
            return;
        }
        let Some(trust) = trust() else { return };
        let channel = match env!("ELARIS_CHANNEL") {
            "alpha" => Channel::Alpha,
            "beta" => Channel::Beta,
            "stable" => Channel::Stable,
            _ => return,
        };
        let Ok(version) = env!("ELARIS_BUILD_VERSION").parse::<Version>() else {
            return;
        };
        let (send, receive) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let Ok(installation) = Installation::discover() else {
                return;
            };
            let Ok(paths) = crate::storage::Paths::resolve() else {
                return;
            };
            let directory = paths.application_dir.join(format!(
                "updates-{}-{}",
                env!("ELARIS_CHANNEL"),
                std::env::consts::ARCH
            ));
            let _ = UPDATER.set(Mutex::new(Shared {
                service: Service::new(version.clone(), channel, true),
                send,
                checks,
                downloads,
                restart: false,
                approved: false,
                last_check: None,
                prepared: None,
            }));
            wake();
            run_worker(installation, trust, &directory, version, channel, receive);
        });
    });
}

fn run_worker(
    installation: Installation,
    trust: Trust<'_>,
    directory: &Path,
    installed: Version,
    channel: Channel,
    receive: mpsc::Receiver<Request>,
) {
    let mut interval = Duration::from_secs(10);
    let mut available: Option<AvailableUpdate> = None;
    loop {
        match receive.recv_timeout(interval) {
            event @ (Ok(Request::Check) | Err(mpsc::RecvTimeoutError::Timeout)) => {
                let Some(mut shared) = lock() else { return };
                if event.is_err() && !shared.checks {
                    interval = CHECK_INTERVAL;
                    continue;
                }
                let op = shared.service.check();
                if let Some(op) = op {
                    drop(shared);
                    wake();
                    let result = linux::check(
                        Trust {
                            root: trust.root,
                            repository: trust.repository,
                        },
                        directory,
                        &installed,
                        channel,
                    );
                    let mut shared = lock().expect("running updater");
                    if result.is_ok() {
                        shared.last_check = Some(SystemTime::now());
                    }
                    shared.service.checked(
                        op,
                        result
                            .as_ref()
                            .map(|release| {
                                release.as_ref().map(|release| release.release().clone())
                            })
                            .map_err(|error| *error),
                    );
                    available = result.ok().flatten();
                    if shared.downloads && available.is_some() {
                        let _ = shared.send.try_send(Request::Download);
                    }
                }
                interval = CHECK_INTERVAL;
            }
            Ok(Request::Download) => {
                let Some(update) = available.take() else {
                    continue;
                };
                let Some(mut shared) = lock() else { return };
                let restart = shared.restart;
                let Some(op) = shared.service.download(restart) else {
                    continue;
                };
                drop(shared);
                wake();
                let total = update.release().size;
                let result = update.prepare(
                    &installation,
                    &AtomicBool::new(false),
                    |bytes| {
                        if let Some(mut shared) = lock() {
                            shared.service.progress(op, bytes);
                            if Some(bytes) == total {
                                shared.service.downloaded(op);
                            }
                        }
                        wake();
                    },
                    || {
                        if let Some(mut shared) = lock() {
                            shared.service.verified(op, Ok(()));
                        }
                        wake();
                    },
                );
                let mut shared = lock().expect("running updater");
                match result {
                    Ok(prepared) => {
                        shared.service.prepared(op, Ok(()));
                        shared.prepared = Some((installation, prepared));
                        drop(shared);
                        wake();
                        return;
                    }
                    Err(error) => {
                        shared.restart = false;
                        match shared.service.state() {
                            State::Verifying(_) => shared.service.verified(op, Err(error)),
                            State::Preparing(_) => shared.service.prepared(op, Err(error)),
                            _ => shared.service.download_failed(op, error),
                        }
                    }
                }
                drop(shared);
                wake();
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

pub(crate) fn state() -> State {
    lock().map_or(State::Unsupported, |shared| shared.service.state().clone())
}

pub(crate) fn revision() -> u64 {
    REVISION.load(Ordering::Acquire)
}

pub(crate) fn last_check() -> Option<SystemTime> {
    lock().and_then(|shared| shared.last_check)
}

pub(crate) fn preferences() -> (bool, bool) {
    lock().map_or((false, false), |shared| (shared.checks, shared.downloads))
}

pub(crate) fn toggle(checks: bool) {
    if let Some(mut shared) = lock() {
        if checks {
            shared.checks = !shared.checks;
        } else {
            shared.downloads = !shared.downloads;
            if shared.downloads && matches!(shared.service.state(), State::Available(_)) {
                let _ = shared.send.try_send(Request::Download);
            }
        }
    }
    wake();
}

pub(crate) fn activate() {
    let Some(mut shared) = lock() else { return };
    match shared.service.state() {
        State::Available(_) => {
            shared.restart = true;
            let _ = shared.send.try_send(Request::Download);
        }
        State::Ready(_) => {
            shared.restart = true;
        }
        State::Idle | State::UpToDate | State::Failed(_) => {
            let _ = shared.send.try_send(Request::Check);
        }
        _ => return,
    }
    drop(shared);
    wake();
}

pub(crate) fn request_restart() -> bool {
    let Some(mut shared) = lock() else {
        return false;
    };
    matches!(shared.service.state(), State::Ready(_)) && std::mem::take(&mut shared.restart)
}

pub(crate) fn approve_restart() -> bool {
    let Some(mut shared) = lock() else {
        return false;
    };
    if shared.service.install().is_none() {
        return false;
    }
    shared.approved = true;
    true
}

pub(crate) fn cancel_install() {
    if let Some(mut shared) = lock() {
        shared.approved = false;
    }
}

pub(crate) fn finish() {
    let prepared = lock().and_then(|mut shared| {
        let staged = shared.prepared.take();
        if shared.approved { staged } else { None }
    });
    if let Some((installation, prepared)) = prepared {
        match linux::replace_after_shutdown(installation, prepared) {
            Ok(installed) => eprintln!(
                "Elaris update installed. Relaunch failed: {}",
                installed.relaunch()
            ),
            Err(error) => eprintln!("Elaris update could not be installed: {error:?}"),
        }
    }
}

fn wake() {
    REVISION.fetch_add(1, Ordering::Release);
    crate::engine::wake_all_windows();
}

thread_local! {
    static QUIT_WINDOWS: std::cell::RefCell<std::collections::HashMap<u64, elaris_ui::AppHandle<super::AppState>>> = Default::default();
    static QUIT_PENDING: std::cell::RefCell<Option<std::collections::HashSet<u64>>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn register_window(id: u64, handle: elaris_ui::AppHandle<super::AppState>) {
    cancel_preflight();
    QUIT_WINDOWS.with(|windows| windows.borrow_mut().insert(id, handle));
}

pub(crate) fn unregister_window(id: u64) {
    QUIT_WINDOWS.with(|windows| windows.borrow_mut().remove(&id));
    if QUIT_PENDING.with(|pending| {
        pending
            .borrow()
            .as_ref()
            .is_some_and(|ids| ids.contains(&id))
    }) {
        cancel_preflight();
    }
}

pub(super) fn preflight_restart() {
    if QUIT_PENDING.with(|pending| pending.borrow().is_some()) {
        return;
    }
    let windows = QUIT_WINDOWS.with(|windows| windows.borrow().clone());
    if windows.is_empty() {
        return;
    }
    QUIT_PENDING.with(|pending| *pending.borrow_mut() = Some(windows.keys().copied().collect()));
    for handle in windows.into_values() {
        handle.update(|state, tx| {
            if QUIT_PENDING.with(|pending| pending.borrow().is_some()) {
                state.request_quit_close(tx);
            }
        });
    }
}

pub(super) fn window_approved(id: u64, tx: &mut elaris_ui::Tx) {
    let finished = QUIT_PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        let Some(windows) = pending.as_mut() else {
            return false;
        };
        let finished = windows.remove(&id) && windows.is_empty();
        if finished {
            *pending = None;
        }
        finished
    });
    if finished && approve_restart() {
        tx.quit();
    }
}

pub(super) fn cancel_preflight() {
    QUIT_PENDING.with(|pending| *pending.borrow_mut() = None);
}

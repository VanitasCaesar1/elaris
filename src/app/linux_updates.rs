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

pub(crate) fn start() {
    static START: OnceLock<()> = OnceLock::new();
    START.get_or_init(|| {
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
                checks: true,
                downloads: true,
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

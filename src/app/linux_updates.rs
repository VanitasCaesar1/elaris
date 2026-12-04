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

#[derive(Clone)]
struct RefreshContext {
    trust: Trust<'static>,
    datastore: std::path::PathBuf,
    installed: Version,
    channel: Channel,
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
    refresh: RefreshContext,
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
                refresh: RefreshContext {
                    trust,
                    datastore: directory.clone(),
                    installed: version.clone(),
                    channel,
                },
            }));
            wake();
            run_worker(installation, trust, &directory, version, channel, receive);
        });
    });
}

fn run_worker(
    installation: Installation,
    trust: Trust<'static>,
    directory: &Path,
    installed: Version,
    channel: Channel,
    receive: mpsc::Receiver<Request>,
) {
    let mut interval = Duration::from_secs(10);
    let mut available: Option<AvailableUpdate> = None;
    let mut installation = Some(installation);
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
                    let result = linux::check(trust, directory, &installed, channel);
                    let mut shared = lock().expect("running updater");
                    if result.is_ok() {
                        shared.last_check = Some(SystemTime::now());
                    }
                    if !result.as_ref().is_ok_and(Option::is_some) {
                        shared.restart = false;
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
                    if (shared.downloads || shared.restart) && available.is_some() {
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
                let installation_for_update = shared
                    .prepared
                    .take()
                    .map(|(installation, _)| installation)
                    .or_else(|| installation.take());
                let Some(installation_for_update) = installation_for_update else {
                    shared
                        .service
                        .download_failed(op, elaris_updater::Failure::Installation);
                    shared.restart = false;
                    drop(shared);
                    wake();
                    continue;
                };
                drop(shared);
                wake();
                let total = update.release().size;
                let result = update.prepare(
                    &installation_for_update,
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
                        shared.prepared = Some((installation_for_update, prepared));
                    }
                    Err(error) => {
                        installation = Some(installation_for_update);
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
        State::Failed(_) => {
            shared.restart = true;
            let _ = shared.send.try_send(Request::Check);
        }
        State::Idle | State::UpToDate => {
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
    if !shared.restart || !matches!(shared.service.state(), State::Ready(_)) {
        return false;
    }
    let metadata_expired = shared
        .prepared
        .as_ref()
        .is_none_or(|(_, prepared)| prepared.metadata_expired());
    if !metadata_expired {
        return std::mem::take(&mut shared.restart);
    }
    let Some(operation) = shared.service.refresh_prepared() else {
        return false;
    };
    let refresh = shared.refresh.clone();
    drop(shared);

    let thread = std::thread::Builder::new()
        .name("elaris-update-revalidate".to_owned())
        .spawn(move || refresh_staged_update(operation, refresh));
    if thread.is_err() {
        complete_prepared_refresh(operation, Err(elaris_updater::Failure::Check));
    }
    wake();
    false
}

fn refresh_staged_update(operation: elaris_updater::Operation, refresh: RefreshContext) {
    let result = linux::check(
        refresh.trust,
        &refresh.datastore,
        &refresh.installed,
        refresh.channel,
    )
    .and_then(|update| update.ok_or(elaris_updater::Failure::Verification));
    let result = result.and_then(|update| {
        let mut shared = lock().ok_or(elaris_updater::Failure::Installation)?;
        shared
            .prepared
            .as_mut()
            .map(|(_, prepared)| prepared.refresh_metadata(update))
            .unwrap_or(Err(elaris_updater::Failure::Installation))
    });
    complete_prepared_refresh(operation, result);
}

fn complete_prepared_refresh(
    operation: elaris_updater::Operation,
    result: Result<(), elaris_updater::Failure>,
) {
    if let Some(mut shared) = lock() {
        if result.is_err() {
            shared.restart = false;
        }
        shared.service.prepared(operation, result);
    }
    wake();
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
        if !shared.approved {
            return None;
        }
        shared
            .prepared
            .take()
            .map(|staged| (staged, shared.refresh.clone()))
    });
    if let Some(((installation, mut prepared), refresh)) = prepared {
        let current = linux::check(
            refresh.trust,
            &refresh.datastore,
            &refresh.installed,
            refresh.channel,
        )
        .and_then(|update| update.ok_or(elaris_updater::Failure::Verification))
        .and_then(|update| prepared.refresh_metadata(update));
        if let Err(error) = current {
            eprintln!("Elaris update metadata could not be revalidated: {error:?}");
            eprintln!("Elaris update was not installed; relaunching the current application.");
            eprintln!("Relaunch failed: {}", installation.relaunch());
            return;
        }
        match linux::replace_after_shutdown(&installation, prepared) {
            Ok(installed) => eprintln!(
                "Elaris update installed. Relaunch failed: {}",
                installed.relaunch()
            ),
            Err(error) => {
                eprintln!("Elaris update could not be installed: {error:?}");
                eprintln!("Relaunch failed: {}", installation.relaunch());
            }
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

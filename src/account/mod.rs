// SPDX-License-Identifier: GPL-3.0-only

//! Per-profile desktop accounts. One worker owns all credentials and serializes API calls.
mod oauth;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use elaris_core::passport::{
    PassportId,
    entitlement::{Entitlement, PRODUCTION_KEYS},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use url::Url;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Status {
    #[default]
    SignedOut,
    Restoring,
    SigningIn,
    SigningOut,
    SignedIn,
    Offline,
    Reauthenticate,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct Profile {
    pub user_id: String,
    pub name: String,
    pub email: String,
    pub passport_id: Option<String>,
    #[serde(default)]
    pub passport_link_available: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct View {
    pub status: Status,
    pub profile: Option<Profile>,
    pub message: Option<&'static str>,
    pub revision: u64,
    pub cleanup_required: bool,
    pub entitlements: Vec<Entitlement>,
    pub linking: bool,
}

struct Config {
    issuer: Url,
    api: Url,
    manage: Url,
    client: String,
}

impl Config {
    fn load() -> Option<Self> {
        fn https(value: &str) -> Option<Url> {
            let url = Url::parse(value).ok()?;
            (url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none())
            .then_some(url)
        }
        let issuer = https(option_env!("ELARIS_CLERK_ISSUER")?)?;
        let api = https(option_env!("ELARIS_ACCOUNT_API_ORIGIN")?)?;
        let manage = https(option_env!("ELARIS_CLERK_MANAGE_URL")?)?;
        let client = option_env!("ELARIS_CLERK_CLIENT_ID")?.trim();
        if issuer.path() != "/" || api.path() != "/" || client.is_empty() {
            return None;
        }
        Some(Self {
            issuer,
            api,
            manage,
            client: client.into(),
        })
    }
}

enum Command {
    SignIn,
    SignOut,
    Link(String),
}

pub(crate) struct Account {
    view: Arc<Mutex<View>>,
    cancel: Arc<AtomicBool>,
    commands: mpsc::Sender<Command>,
    manage: Url,
}

impl Account {
    pub(crate) fn for_profile(path: &Path) -> Option<Arc<Self>> {
        static ACCOUNTS: OnceLock<Mutex<HashMap<String, Arc<Account>>>> = OnceLock::new();
        let config = Config::load()?;
        let mut namespace = Sha256::new();
        for part in [
            env!("ELARIS_CHANNEL"),
            config.issuer.as_str(),
            &config.client,
            config.api.as_str(),
        ] {
            namespace.update(part.as_bytes());
            namespace.update([0]);
        }
        namespace.update(path.as_os_str().as_encoded_bytes());
        let key = format!("{:x}", namespace.finalize());
        let mut accounts = ACCOUNTS.get_or_init(Default::default).lock().unwrap();
        if let Some(account) = accounts.get(&key) {
            return Some(account.clone());
        }
        let (commands, receiver) = mpsc::channel();
        let account = Arc::new(Self {
            view: Arc::new(Mutex::new(View {
                status: Status::Restoring,
                ..View::default()
            })),
            cancel: Arc::default(),
            commands,
            manage: config.manage.clone(),
        });
        let view = account.view.clone();
        let cancel = account.cancel.clone();
        let worker_key = key.clone();
        std::thread::Builder::new()
            .name("elaris-account".into())
            .spawn(move || Worker::new(config, &worker_key, view).run(receiver, &cancel))
            .ok()?;
        accounts.insert(key, account.clone());
        Some(account)
    }

    pub(crate) fn view(&self) -> View {
        self.view.lock().unwrap().clone()
    }

    pub(crate) fn sign_in(&self) {
        let mut view = self.view.lock().unwrap();
        if matches!(view.status, Status::SignedOut | Status::Reauthenticate)
            && !view.cleanup_required
            && self.commands.send(Command::SignIn).is_ok()
        {
            self.cancel.store(false, Ordering::Relaxed);
            view.status = Status::SigningIn;
            view.message = None;
            view.revision += 1;
            crate::engine::wake_all_windows();
        }
    }

    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub(crate) fn sign_out(&self) {
        let mut view = self.view.lock().unwrap();
        if (matches!(view.status, Status::SignedIn | Status::Offline) || view.cleanup_required)
            && self.commands.send(Command::SignOut).is_ok()
        {
            *view = View {
                status: Status::SigningOut,
                revision: view.revision + 1,
                ..View::default()
            };
            crate::engine::wake_all_windows();
        }
    }
    pub(crate) fn link(&self, id: String) {
        let mut view = self.view.lock().unwrap();
        if view.status == Status::SignedIn
            && !view.linking
            && self.commands.send(Command::Link(id)).is_ok()
        {
            view.linking = true;
            view.revision += 1;
            crate::engine::wake_all_windows();
        }
    }
    pub(crate) fn manage_url(&self) -> &str {
        self.manage.as_str()
    }
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
    token_type: String,
}

#[derive(Deserialize, Serialize)]
struct Saved {
    refresh: String,
    profile: Option<Profile>,
    #[serde(default)]
    entitlements: Vec<Entitlement>,
}

#[derive(Deserialize)]
struct Stamps {
    entitlements: Vec<Entitlement>,
}

enum Failure {
    Rejected,
    Conflict,
    Offline,
    Other,
}

struct Worker {
    config: Config,
    http: ureq::Agent,
    entry: Option<keyring::Entry>,
    saved: Option<Saved>,
    access: Option<(String, Instant)>,
    view: Arc<Mutex<View>>,
    temporary: bool,
    pending_revoke: Option<String>,
}

impl Worker {
    fn new(config: Config, key: &str, view: Arc<Mutex<View>>) -> Self {
        let http = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            config,
            http,
            entry: keyring::Entry::new("com.elarisbrowser.desktop.account.v1", key).ok(),
            saved: None,
            access: None,
            view,
            temporary: false,
            pending_revoke: None,
        }
    }

    fn publish(&self, status: Status, message: Option<&'static str>) {
        let mut view = self.view.lock().unwrap();
        if view.status == Status::SigningOut && status != Status::SignedOut {
            return;
        }
        let next = View {
            status,
            message,
            linking: false,
            revision: view.revision,
            cleanup_required: self.pending_revoke.is_some(),
            profile: self.saved.as_ref().and_then(|saved| saved.profile.clone()),
            entitlements: self
                .saved
                .as_ref()
                .map(|saved| saved.entitlements.clone())
                .unwrap_or_default(),
        };
        if *view == next {
            return;
        }
        *view = View {
            revision: view.revision + 1,
            ..next
        };
        drop(view);
        crate::engine::wake_all_windows();
    }

    fn run(mut self, receiver: mpsc::Receiver<Command>, cancel: &AtomicBool) {
        self.restore();
        loop {
            let interval = if self.view.lock().unwrap().status == Status::SignedIn {
                120
            } else {
                30
            };
            match receiver.recv_timeout(Duration::from_secs(interval)) {
                Ok(Command::SignIn) => {
                    self.sign_in(cancel);
                }
                Ok(Command::SignOut) => self.sign_out(),
                Ok(Command::Link(id)) => self.link(&id),
                Err(mpsc::RecvTimeoutError::Timeout)
                    if self.saved.is_some() || self.access.is_some() =>
                {
                    self.check()
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn restore(&mut self) {
        self.saved = self
            .entry
            .as_ref()
            .and_then(|entry| entry.get_password().ok())
            .and_then(|value| serde_json::from_str(&value).ok());
        if self.saved.is_some() {
            self.check();
        } else {
            self.publish(Status::SignedOut, None);
        }
    }

    fn sign_in(&mut self, cancel: &AtomicBool) {
        let (code, verifier, redirect) =
            match oauth::authorize(&self.config.issuer, &self.config.client, cancel) {
                Ok(values) => values,
                Err(message) => return self.publish(Status::SignedOut, Some(message)),
            };
        let result = self.exchange([
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("code_verifier", &verifier),
            ("redirect_uri", &redirect),
        ]);
        if let Err(error) = result {
            return self.publish(
                Status::SignedOut,
                Some(match error {
                    Failure::Offline => "Could not reach Clerk. Please try again.",
                    _ => "The sign-in code could not be exchanged. Please try again.",
                }),
            );
        }
        if cancel.load(Ordering::Relaxed) {
            self.sign_out();
        } else {
            self.check();
            if cancel.load(Ordering::Relaxed) {
                self.sign_out();
            }
        }
    }

    fn exchange<const N: usize>(&mut self, params: [(&str, &str); N]) -> Result<(), Failure> {
        let endpoint = self
            .config
            .issuer
            .join("/oauth/token")
            .map_err(|_| Failure::Other)?;
        let response = self.http.post(endpoint.as_str()).send_form(
            params
                .into_iter()
                .chain([("client_id", self.config.client.as_str())]),
        );
        let token: Token = match response {
            Ok(mut response) if response.status() == 400 => {
                #[derive(Deserialize)]
                struct OAuthError {
                    error: String,
                }
                let error = response
                    .body_mut()
                    .with_config()
                    .limit(4096)
                    .read_json::<OAuthError>();
                return Err(if error.is_ok_and(|error| error.error == "invalid_grant") {
                    Failure::Rejected
                } else {
                    Failure::Other
                });
            }
            response => json(response)?,
        };
        if !token.token_type.eq_ignore_ascii_case("bearer")
            || token.access_token.is_empty()
            || token.expires_in == 0
            || token.expires_in > 86400
        {
            return Err(Failure::Other);
        }
        if self.saved.is_none() && token.refresh_token.as_ref().is_none_or(String::is_empty) {
            return Err(Failure::Other);
        }
        self.access = Some((
            token.access_token,
            Instant::now() + Duration::from_secs(token.expires_in),
        ));
        if let Some(refresh) = token.refresh_token.filter(|value| !value.is_empty()) {
            match &mut self.saved {
                Some(saved) => saved.refresh = refresh,
                None => {
                    self.saved = Some(Saved {
                        refresh,
                        profile: None,
                        entitlements: Vec::new(),
                    })
                }
            }
            self.persist();
        }
        Ok(())
    }

    fn persist(&mut self) {
        self.temporary = self.saved.as_ref().is_none_or(|saved| {
            self.entry.as_ref().is_none_or(|entry| {
                serde_json::to_string(saved)
                    .ok()
                    .is_none_or(|value| entry.set_password(&value).is_err())
            })
        });
    }

    fn refresh(&mut self) -> Result<(), Failure> {
        let refresh = self
            .saved
            .as_ref()
            .ok_or(Failure::Rejected)?
            .refresh
            .clone();
        self.exchange([("grant_type", "refresh_token"), ("refresh_token", &refresh)])
    }

    fn api<T: DeserializeOwned>(
        &mut self,
        path: &str,
        passport: Option<&str>,
    ) -> Result<T, Failure> {
        let endpoint = self.config.api.join(path).map_err(|_| Failure::Other)?;
        if self
            .access
            .as_ref()
            .is_none_or(|(_, expiry)| *expiry <= Instant::now() + Duration::from_secs(20))
        {
            self.refresh()?;
        }
        let request = |token: &str| {
            let auth = format!("Bearer {token}");
            match passport {
                Some(id) => self
                    .http
                    .post(endpoint.as_str())
                    .header("Authorization", &auth)
                    .send_json(serde_json::json!({ "passport_id": id })),
                None => self
                    .http
                    .get(endpoint.as_str())
                    .header("Authorization", &auth)
                    .call(),
            }
        };
        json(request(&self.access.as_ref().ok_or(Failure::Rejected)?.0))
    }

    fn check(&mut self) {
        let result = match self.api("/api/v1/account", None) {
            Err(Failure::Rejected) if self.access.take().is_some() => {
                self.api("/api/v1/account", None)
            }
            result => result,
        };
        match result {
            Ok(profile) => self.connected(profile),
            Err(Failure::Rejected) => {
                self.access = None;
                self.saved = None;
                self.delete();
                self.publish(
                    Status::Reauthenticate,
                    Some("Your session ended. Sign in again."),
                );
            }
            Err(_) => self.publish(
                Status::Offline,
                Some("Could not confirm your account connection."),
            ),
        }
    }

    fn connected(&mut self, profile: Profile) {
        let passport = profile.passport_id.as_deref().and_then(PassportId::parse);
        let stamps = passport.and_then(|id| {
            let response: Stamps = self.api("/api/v1/passport/stamps", None).ok()?;
            Some(
                response
                    .entitlements
                    .into_iter()
                    .filter(|entitlement| entitlement.verify(&id, PRODUCTION_KEYS).is_ok())
                    .collect::<Vec<_>>(),
            )
        });
        if let Some(saved) = self.saved.as_mut() {
            let same_owner = saved.profile.as_ref().is_some_and(|cached| {
                cached.user_id == profile.user_id && cached.passport_id == profile.passport_id
            });
            let mut changed = saved.profile.as_ref() != Some(&profile);
            if !same_owner {
                saved.entitlements.clear();
            }
            if let Some(stamps) = stamps
                && saved.entitlements != stamps
            {
                saved.entitlements = stamps;
                changed = true;
            }
            if changed {
                saved.profile = Some(profile);
                self.persist();
            }
        }
        self.publish(
            Status::SignedIn,
            self.temporary
                .then_some("This session is available for this launch only."),
        );
    }

    fn link(&mut self, id: &str) {
        if self.view.lock().unwrap().status != Status::SignedIn {
            return;
        }
        match self.api::<Profile>("/api/v1/passport/link", Some(id)) {
            Ok(profile)
                if self
                    .saved
                    .as_ref()
                    .and_then(|saved| saved.profile.as_ref())
                    .is_some_and(|cached| cached.user_id == profile.user_id)
                    && profile.passport_id.as_deref() == Some(id) =>
            {
                self.connected(profile)
            }
            Err(Failure::Rejected) => self.check(),
            Err(Failure::Conflict) => self.publish(
                Status::SignedIn,
                Some("This Passport or account already has a different association."),
            ),
            Err(Failure::Offline) => self.publish(
                Status::Offline,
                Some("Could not link this Passport. Check your connection and try again."),
            ),
            _ => self.publish(
                Status::SignedIn,
                Some("Passport linking is unavailable. Please try again later."),
            ),
        }
    }

    fn delete(&self) -> bool {
        self.entry.as_ref().is_none_or(|entry| {
            matches!(
                entry.delete_credential(),
                Ok(()) | Err(keyring::Error::NoEntry)
            )
        })
    }

    fn sign_out(&mut self) {
        let saved = self.saved.take();
        let access = self.access.take();
        let deleted = self.delete();
        let token = saved
            .map(|saved| saved.refresh)
            .or_else(|| access.map(|(token, _)| token))
            .or_else(|| self.pending_revoke.take());
        let revoked = token.as_ref().is_none_or(|token| {
            self.config
                .api
                .join("/api/v1/account/revoke")
                .ok()
                .is_some_and(|url| {
                    self.http
                        .post(url.as_str())
                        .header("Authorization", &format!("Bearer {token}"))
                        .send_empty()
                        .is_ok_and(|response| response.status().is_success())
                })
        });
        if !deleted && !revoked {
            self.pending_revoke = token;
        }
        let message = if self.pending_revoke.is_some() {
            Some("Could not remove or revoke the stored session. Retry sign-out.")
        } else if !revoked {
            Some("Signed out on this device. The server could not confirm revocation.")
        } else {
            None
        };
        self.publish(Status::SignedOut, message);
    }
}

fn json<T: DeserializeOwned>(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<T, Failure> {
    match response {
        Ok(mut response) if response.status().is_success() => response
            .body_mut()
            .with_config()
            .limit(128 * 1024)
            .read_json()
            .map_err(|_| Failure::Other),
        Ok(response) if matches!(response.status().as_u16(), 401 | 403) => Err(Failure::Rejected),
        Ok(response) if response.status() == 409 => Err(Failure::Conflict),
        Ok(response) if response.status().is_server_error() => Err(Failure::Offline),
        Ok(_) => Err(Failure::Other),
        Err(_) => Err(Failure::Offline),
    }
}

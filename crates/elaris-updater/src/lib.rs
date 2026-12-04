// SPDX-License-Identifier: GPL-3.0-only

//! Application-wide update state and release policy, independent of browser windows.

use semver::Version;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Channel {
    Alpha,
    Beta,
    Stable,
}

impl Channel {
    pub fn matches(self, version: &Version) -> bool {
        match version.pre.as_str().split('.').next() {
            Some("alpha") => self == Self::Alpha,
            Some("beta") => self == Self::Beta,
            Some("") => self == Self::Stable,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Release {
    pub version: Version,
    pub channel: Channel,
    pub notes: String,
    pub size: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Check,
    Download,
    Verification,
    Installation,
    ReadOnly,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum State {
    Unsupported,
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading { release: Release, bytes: u64 },
    Verifying(Release),
    Ready(Release),
    Installing,
    Failed(Failure),
}

/// The application executes backend operations outside the rendering path and
/// supplies the operation token when delivering completion events.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Operation(u64);

pub struct Service {
    installed: Version,
    channel: Channel,
    state: State,
    generation: u64,
}

impl Service {
    pub fn new(installed: Version, channel: Channel, supported: bool) -> Self {
        Self {
            installed,
            channel,
            state: if supported {
                State::Idle
            } else {
                State::Unsupported
            },
            generation: 0,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn check(&mut self) -> Option<Operation> {
        if !matches!(self.state, State::Idle | State::UpToDate | State::Failed(_)) {
            return None;
        }
        Some(self.begin(State::Checking))
    }

    pub fn checked(&mut self, operation: Operation, result: Result<Option<Release>, Failure>) {
        if !self.current(operation) || self.state != State::Checking {
            return;
        }
        self.state = match result {
            Ok(Some(release))
                if release.channel == self.channel
                    && self.channel.matches(&release.version)
                    && release.version.cmp_precedence(&self.installed).is_gt() =>
            {
                State::Available(release)
            }
            Ok(_) => State::UpToDate,
            Err(error) => State::Failed(error),
        };
    }

    pub fn download(&mut self) -> Option<Operation> {
        let State::Available(release) = &self.state else {
            return None;
        };
        Some(self.begin(State::Downloading {
            release: release.clone(),
            bytes: 0,
        }))
    }

    pub fn progress(&mut self, operation: Operation, bytes: u64) {
        if self.current(operation)
            && let State::Downloading {
                bytes: previous,
                release,
            } = &mut self.state
            && bytes >= *previous
            && release.size.is_none_or(|size| bytes <= size)
        {
            *previous = bytes;
        }
    }

    pub fn cancel_download(&mut self) -> bool {
        let State::Downloading { release, .. } = &self.state else {
            return false;
        };
        self.begin(State::Available(release.clone()));
        true
    }

    pub fn downloaded(&mut self, operation: Operation) {
        if self.current(operation)
            && let State::Downloading { release, .. } = &self.state
        {
            self.state = State::Verifying(release.clone());
        }
    }

    pub fn verified(&mut self, operation: Operation, result: Result<(), Failure>) {
        if self.current(operation)
            && let State::Verifying(release) = &self.state
        {
            self.state = match result {
                Ok(()) => State::Ready(release.clone()),
                Err(error) => State::Failed(error),
            };
        }
    }

    fn begin(&mut self, state: State) -> Operation {
        self.generation += 1;
        self.state = state;
        Operation(self.generation)
    }

    fn current(&self, operation: Operation) -> bool {
        operation.0 == self.generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(value: &str) -> Version {
        Version::parse(value).unwrap()
    }

    fn release(value: &str, channel: Channel) -> Release {
        Release {
            version: version(value),
            channel,
            notes: String::new(),
            size: Some(100),
        }
    }

    #[test]
    fn semantic_ordering() {
        let ordered = [
            "0.1.0-alpha.4",
            "0.1.0-alpha.10",
            "0.1.0-beta.1",
            "0.1.0",
            "0.2.0",
        ];
        assert!(
            ordered
                .windows(2)
                .all(|pair| version(pair[0]) < version(pair[1]))
        );
    }

    #[test]
    fn rejects_downgrades_and_channel_substitution() {
        let mut service = Service::new(version("0.1.0-beta.2"), Channel::Beta, true);
        for candidate in [
            release("0.1.0-beta.1", Channel::Beta),
            release("0.1.0", Channel::Stable),
            release("0.1.0", Channel::Beta),
        ] {
            let check = service.check().unwrap();
            service.checked(check, Ok(Some(candidate)));
            assert_eq!(service.state(), &State::UpToDate);
        }
    }

    #[test]
    fn serializes_operations_and_ignores_stale_callbacks() {
        let mut service = Service::new(version("0.1.0"), Channel::Stable, true);
        let check = service.check().unwrap();
        assert!(service.check().is_none());
        service.checked(check, Ok(Some(release("0.2.0", Channel::Stable))));
        let cancelled = service.download().unwrap();
        assert!(service.download().is_none());
        assert!(service.cancel_download());
        let download = service.download().unwrap();
        service.downloaded(cancelled);
        service.verified(download, Ok(()));
        assert!(matches!(service.state(), State::Downloading { .. }));
        service.downloaded(download);
        service.verified(download, Err(Failure::Verification));
        assert_eq!(service.state(), &State::Failed(Failure::Verification));
        assert!(service.check().is_some());
    }
}

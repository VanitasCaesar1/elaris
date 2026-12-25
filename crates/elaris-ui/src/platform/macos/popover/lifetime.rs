#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AfterClose {
    Dismiss,
    Hide,
    Reopen,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Phase {
    Hidden,
    WaitingForFrame,
    Visible,
    Closing(AfterClose),
}

impl Phase {
    pub(super) fn show(self) -> Self {
        match self {
            Self::Closing(_) => Self::Closing(AfterClose::Reopen),
            Self::Visible => self,
            _ => Self::WaitingForFrame,
        }
    }

    pub(super) fn hide(self) -> Self {
        match self {
            Self::Visible | Self::Closing(_) => Self::Closing(AfterClose::Hide),
            _ => Self::Hidden,
        }
    }

    pub(super) fn will_close(self) -> Self {
        if self == Self::Visible { Self::Closing(AfterClose::Dismiss) } else { self }
    }

    pub(super) fn closed(self) -> (Self, AfterClose) {
        match self {
            Self::Closing(AfterClose::Reopen) => (Self::WaitingForFrame, AfterClose::Reopen),
            Self::Closing(AfterClose::Hide) => (Self::Hidden, AfterClose::Hide),
            _ => (Self::Hidden, AfterClose::Dismiss),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AfterClose, Phase};

    #[test]
    fn reopen_waits_for_the_old_view_then_for_a_frame() {
        for closing in [Phase::Visible.hide().will_close(), Phase::Visible.will_close()] {
            let reopened = closing.show().show();
            assert_eq!(reopened.will_close(), Phase::Closing(AfterClose::Reopen));
            assert_eq!(reopened.closed(), (Phase::WaitingForFrame, AfterClose::Reopen));
            assert_eq!(reopened.hide().closed(), (Phase::Hidden, AfterClose::Hide));
        }
    }

    #[test]
    fn only_an_unrequested_close_dismisses_the_overlay() {
        assert_eq!(Phase::Visible.will_close().closed(), (Phase::Hidden, AfterClose::Dismiss));
        assert_eq!(Phase::Visible.hide().will_close().closed(), (Phase::Hidden, AfterClose::Hide));
        assert_eq!(Phase::Hidden.show().hide(), Phase::Hidden);
        assert_eq!(Phase::Visible.show(), Phase::Visible);
    }
}

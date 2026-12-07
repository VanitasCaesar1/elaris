// SPDX-License-Identifier: GPL-3.0-only

//! The card that page-driven prompts share, anchored to the top-left of the page: permission
//! requests, links that open another application, and the steps of a passkey ceremony.

use elaris_ui::tok::{space, type_};
use elaris_ui::{El, Icon, col, row, text};

use crate::ui::theme::{self, Theme};

/// What leads a card's title.
#[derive(Clone, Copy)]
pub(super) enum Mark {
    None,
    /// A muted glyph beside the title.
    Glyph(&'static Icon),
    /// An accent glyph on a tile, for a request the user is asked to grant.
    Tile(&'static Icon),
}

pub(super) struct PromptCard<'a> {
    key: &'static str,
    label: &'static str,
    mark: Mark,
    title: String,
    detail: Option<String>,
    body: Vec<El>,
    theme: &'a Theme,
    origin: [f32; 2],
}

impl<'a> PromptCard<'a> {
    /// `key` identifies the card between builds and `label` names it for assistive technology;
    /// `origin` is where the page starts.
    pub(super) fn new(
        key: &'static str,
        label: &'static str,
        theme: &'a Theme,
        origin: [f32; 2],
    ) -> Self {
        Self {
            key,
            label,
            mark: Mark::None,
            title: String::new(),
            detail: None,
            body: Vec::new(),
            theme,
            origin,
        }
    }

    pub(super) fn mark(mut self, mark: Mark) -> Self {
        self.mark = mark;
        self
    }

    pub(super) fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// A muted line of explanation under the title.
    pub(super) fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Content below the explanation, in order: options, fields, actions.
    pub(super) fn child(mut self, child: El) -> Self {
        self.body.push(child);
        self
    }

    pub(super) fn build(self) -> El {
        let theme = self.theme;
        let heading = text(self.title)
            .font(type_::BODY)
            .color(theme.text)
            .wrap()
            .w_full();
        // The detail sits under the title, beside the mark, so the mark leads both lines.
        let mut words = col().grow(1.0).min_w(0.0).gap(space::S1).child(heading);
        if let Some(detail) = self.detail {
            words = words.child(
                text(detail)
                    .font(type_::LABEL)
                    .color(theme.text_muted)
                    .wrap()
                    .w_full(),
            );
        }
        let header = row().w_full().gap(space::S3);
        let header = match self.mark {
            Mark::None => header.child(words),
            Mark::Glyph(glyph) => header
                .child(elaris_ui::icon(glyph, theme::ICON).color(theme.text_muted))
                .child(words),
            Mark::Tile(glyph) => header
                .child(
                    col()
                        .center()
                        .w(theme::ICON_TILE)
                        .h(theme::ICON_TILE)
                        .radius(theme::FIND_RADIUS)
                        .fill(theme.overlay_control)
                        .child(elaris_ui::icon(glyph, theme::ICON).color(theme.accent)),
                )
                .child(words),
        };
        let card = col()
            .key(self.key)
            .absolute(
                self.origin[0] + theme::FIND_INSET,
                self.origin[1] + theme::FIND_INSET,
            )
            .max_w(theme::FIND_WIDTH)
            .px(space::S3)
            .py(space::S3)
            .gap(space::S2)
            .radius(theme::FIND_RADIUS)
            .fill(theme.overlay_panel)
            .border(theme::OMNIBOX_BORDER_WIDTH, theme.overlay_border)
            .role("group")
            .label(self.label)
            .child(header);
        self.body.into_iter().fold(card, El::child)
    }
}

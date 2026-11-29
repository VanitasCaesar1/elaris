// SPDX-License-Identifier: GPL-3.0-only

//! The Passport on the About page, its share dialog, and its editor.

pub(crate) mod card;
pub(crate) mod export;

use elaris_core::passport::card::Card;
use elaris_core::passport::{Artwork, DEFAULT_NAME, Palette};
use rune::tok::{space, type_};
use rune::{El, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, SegmentedControl};

use crate::app::AppState;
use crate::ui::components::widgets;
use crate::ui::internal::PageContext;
use crate::ui::theme::{self};

pub(crate) use card::impression_seconds;

/// The card's width on the About page, in the expanded view and in the editor's preview.
const PREVIEW_WIDTH: f32 = 232.0;
const EXPANDED_WIDTH: f32 = 320.0;
const EXPANDED_COMPACT_WIDTH: f32 = 248.0;
const EDITOR_PREVIEW_WIDTH: f32 = 216.0;
/// Dialog widths for wide and compact settings layouts.
const VIEW_WIDTH: f32 = 416.0;
const VIEW_COMPACT_WIDTH: f32 = 380.0;
const EDITOR_WIDTH: f32 = 600.0;
const SWATCH: f32 = 28.0;
const SWATCH_RING: f32 = 2.0;
/// The id the compact and expanded cards share, so opening the view flies the card into it.
const MATCHED_CARD: &str = "passport-card";

/// The About page's "Your Passport" section, and the dialogs it opens.
pub(crate) fn section(cx: &mut PageContext) -> El {
    let state = cx.state;
    let theme = cx.theme;
    let card = state.passport_card();
    let fresh = if cx.reduced_motion {
        Vec::new()
    } else {
        state.fresh_stamps()
    };
    dialogs(cx, &card, &fresh);

    // While the expanded view is open its card stands in for this one, which leaves a space.
    let preview = if state.passport.sharing && !cx.reduced_motion {
        el().size(PREVIEW_WIDTH, PREVIEW_WIDTH * card::ASPECT)
    } else {
        let preview = card::card(&card, PREVIEW_WIDTH, &fresh);
        if cx.reduced_motion {
            preview
        } else {
            preview.matched(MATCHED_CARD)
        }
    };
    let editable = state.passport_editable();
    let actions = col()
        .gap(space::S2)
        .items_start()
        .child(
            Button::new("Edit Passport")
                .variant(ButtonVariant::Neutral)
                .disabled(!editable)
                .on_press(AppState::open_passport_editor)
                .build(&cx.kit)
                .key("passport-edit"),
        )
        .child(
            Button::new("Share Passport")
                .variant(ButtonVariant::Neutral)
                .disabled(state.passport.exporting())
                .on_press(AppState::open_passport_share)
                .build(&cx.kit)
                .key("passport-share"),
        );
    let mut copy = col().grow(1.0).min_w(0.0).gap(space::S3).child(actions);
    if !editable {
        copy = copy.child(
            text(if state.browser.private {
                "Your Passport can't be changed in a private window."
            } else {
                "This Passport was saved by a newer version of Elaris, so it can't be changed here."
            })
            .font(type_::BODY)
            .color(theme.text_muted)
            .wrap(),
        );
    }
    let content = if cx.compact {
        col()
            .w_full()
            .gap(theme::PAGE_ROW_GAP)
            .child(preview)
            .child(copy)
    } else {
        row()
            .w_full()
            .gap(theme::PAGE_SECTION_GAP)
            .child(preview)
            .child(copy)
    };
    widgets::section(
        "settings-section-Your Passport",
        "Your Passport",
        theme,
        widgets::group(theme)
            .padding(theme::PAGE_GROUP_PADDING)
            .child(content),
    )
}

fn dialogs(cx: &mut PageContext, card: &Card, fresh: &[&'static str]) {
    if cx.state.passport.sharing {
        share_dialog(cx, card, fresh);
    }
    if let Some(preview) = cx.state.passport_preview() {
        editor(cx, &preview);
    }
}

/// A larger presentation of the same card with the two image destinations.
fn share_dialog(cx: &mut PageContext, card: &Card, fresh: &[&'static str]) {
    let theme = cx.theme;
    let kit = theme.kit(theme.overlay_panel);
    let width = if cx.compact {
        EXPANDED_COMPACT_WIDTH
    } else {
        EXPANDED_WIDTH
    };
    let big = card::card(card, width, fresh);
    let big = if cx.reduced_motion {
        big
    } else {
        big.matched(MATCHED_CARD)
    };
    let exporting = cx.state.passport.exporting();
    let actions = row()
        .w_full()
        .gap(space::S2)
        .justify_end()
        .child(
            Button::new("Copy Image")
                .variant(ButtonVariant::Neutral)
                .disabled(exporting)
                .on_press(AppState::copy_passport_image)
                .build(&kit)
                .key("passport-copy"),
        )
        .child(
            Button::new("Save Image…")
                .variant(ButtonVariant::Submit)
                .disabled(exporting)
                .on_press_tx(AppState::save_passport_image)
                .build(&kit)
                .key("passport-save"),
        );
    Dialog::new("passport-share-dialog", "Share Passport")
        .open(true)
        .fit()
        .width(if cx.compact {
            VIEW_COMPACT_WIDTH
        } else {
            VIEW_WIDTH
        })
        .on_close(AppState::close_passport_share)
        .child(
            col()
                .w_full()
                .items_center()
                .px(theme::PAGE_SECTION_GAP)
                .pb(theme::PAGE_SECTION_GAP)
                .gap(theme::PAGE_SECTION_GAP)
                .child(big)
                .child(actions),
        )
        .build(&kit, cx.overlays);
}

/// Name, palette and artwork, previewed on the card as they change and saved together.
fn editor(cx: &mut PageContext, preview: &Card) {
    let theme = cx.theme;
    let kit = theme.kit(theme.overlay_panel);
    let Some(editor) = &cx.state.passport.editor else {
        return;
    };
    let label = |copy: &str| text(copy).font(theme::PAGE_ROW_TITLE).color(theme.text);
    let name = widgets::text_field(
        theme,
        &editor.name,
        "passport-name-field",
        "Display name",
        DEFAULT_NAME,
        AppState::passport_name_input,
        AppState::save_passport_editor,
    )
    .autofocus();
    let mut swatches = row().gap(space::S2).center_y();
    for palette in Palette::ALL {
        let selected = editor.appearance.palette == palette;
        swatches = swatches.child(
            row()
                .key(format!("passport-palette-{}", palette.label()))
                .size(SWATCH + 4.0 * SWATCH_RING, SWATCH + 4.0 * SWATCH_RING)
                .center()
                .radius(SWATCH / 2.0 + 2.0 * SWATCH_RING)
                .border(
                    SWATCH_RING,
                    if selected {
                        theme.focus
                    } else {
                        rune::Color::TRANSPARENT
                    },
                )
                .role("radio")
                .label(palette.label())
                .help(palette.label())
                .checked(selected)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |state: &mut AppState| state.preview_passport_palette(palette))
                .child(card::swatch(palette, SWATCH)),
        );
    }
    let artwork = SegmentedControl::new(
        &Artwork::ALL.map(Artwork::label),
        Artwork::ALL
            .iter()
            .position(|artwork| *artwork == editor.appearance.artwork),
    )
    .label("Artwork")
    .width(None)
    .on_pick(|state: &mut AppState, index, _| {
        state.preview_passport_artwork(Artwork::ALL[index]);
    })
    .build(&kit);
    let fields = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::S3 + space::S1)
        .child(
            col()
                .w_full()
                .gap(space::S2)
                .child(label("Name"))
                .child(name),
        )
        .child(col().gap(space::S2).child(label("Colour")).child(swatches))
        .child(col().gap(space::S2).child(label("Artwork")).child(artwork));
    let body = if cx.compact {
        col()
            .w_full()
            .gap(theme::PAGE_SECTION_GAP)
            .items_center()
            .child(card::card(preview, EDITOR_PREVIEW_WIDTH, &[]))
            .child(fields)
    } else {
        row()
            .w_full()
            .gap(theme::PAGE_SECTION_GAP)
            .child(card::card(preview, EDITOR_PREVIEW_WIDTH, &[]))
            .child(fields)
    };
    let actions = row()
        .w_full()
        .gap(space::S2)
        .justify_end()
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Neutral)
                .on_press(AppState::cancel_passport_editor)
                .build(&kit),
        )
        .child(
            Button::new("Save")
                .variant(ButtonVariant::Submit)
                .on_press(AppState::save_passport_editor)
                .build(&kit),
        );
    Dialog::new("passport-editor", "Edit Passport")
        .open(true)
        .fit()
        .width(if cx.compact {
            VIEW_COMPACT_WIDTH
        } else {
            EDITOR_WIDTH
        })
        .click_outside(false)
        .on_close(AppState::cancel_passport_editor)
        .child(
            col()
                .w_full()
                .px(theme::PAGE_SECTION_GAP)
                .pb(theme::PAGE_SECTION_GAP)
                .gap(theme::PAGE_SECTION_GAP)
                .child(body)
                .child(actions),
        )
        .build(&kit, cx.overlays);
}

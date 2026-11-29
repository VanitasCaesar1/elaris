// SPDX-License-Identifier: GPL-3.0-only

//! Elaris Passport in the interface: the section on the About page, the expanded view with every
//! stamp, and the editor. The card itself is drawn in [`card`]; [`export`] draws it as an image.

pub(crate) mod card;
pub(crate) mod export;

use elaris_core::passport::card::Card;
use elaris_core::passport::stamps::CATALOGUE;
use elaris_core::passport::{Artwork, DEFAULT_NAME, Palette};
use rune::tok::{space, type_};
use rune::{El, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, SegmentedControl};

use crate::app::AppState;
use crate::ui::components::widgets;
use crate::ui::internal::PageContext;
use crate::ui::theme::{self, Theme, passport_style};

pub(crate) use card::impression_seconds;

/// The card's width on the About page, in the expanded view and in the editor's preview.
const PREVIEW_WIDTH: f32 = 232.0;
const EXPANDED_WIDTH: f32 = 320.0;
const EXPANDED_COMPACT_WIDTH: f32 = 248.0;
const EDITOR_PREVIEW_WIDTH: f32 = 216.0;
/// The expanded view and the editor, side by side and stacked.
const VIEW_WIDTH: f32 = 720.0;
const VIEW_COMPACT_WIDTH: f32 = 380.0;
const EDITOR_WIDTH: f32 = 600.0;
/// Stamps in the expanded view's collection, and the palette swatches in the editor.
const COLLECTION_STAMP: f32 = 52.0;
const SWATCH: f32 = 28.0;
const SWATCH_RING: f32 = 2.0;
/// The id the compact and expanded cards share, so opening the view flies the card into it.
const MATCHED_CARD: &str = "passport-card";

/// The About page's "Your Passport" section, and the dialogs it opens.
pub(crate) fn section(cx: &mut PageContext) -> El {
    let state = cx.state;
    let theme = cx.theme;
    let card = state.passport_card();
    let fresh = state.fresh_stamps();
    dialogs(cx, &card, &fresh);

    // While the expanded view is open its card stands in for this one, which leaves a space.
    let preview = if state.passport.expanded {
        el().size(PREVIEW_WIDTH, PREVIEW_WIDTH * card::ASPECT)
    } else {
        card::card(&card, PREVIEW_WIDTH, &fresh)
            .matched(MATCHED_CARD)
            .cursor(rune::Cursor::Pointer)
            .help("View your Passport")
            .on_press(AppState::open_passport_view)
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
            Button::new("View Stamps")
                .variant(ButtonVariant::Neutral)
                .on_press(AppState::open_passport_view)
                .build(&cx.kit)
                .key("passport-view"),
        )
        .child(
            Button::new("Share Passport")
                .variant(ButtonVariant::Neutral)
                .disabled(state.passport.exporting())
                .help("Copy an image of your Passport")
                .on_press(AppState::copy_passport_image)
                .build(&cx.kit)
                .key("passport-share"),
        );
    let mut copy = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::S3)
        .child(
            text("A little piece of your Elaris journey.")
                .font(type_::BODY)
                .color(theme.text_muted)
                .wrap(),
        )
        .child(summary(&card, theme))
        .child(actions);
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

/// The designation, stamps and join date in a line, for the page and the expanded view.
fn summary(card: &Card, theme: &Theme) -> El {
    let stamps = match card.stamps.len() {
        0 => "No stamps yet".to_owned(),
        1 => "1 stamp".to_owned(),
        count => format!("{count} stamps"),
    };
    text(format!(
        "{} · {stamps} · Joined {}",
        card.designation,
        card.joined.long()
    ))
    .font(theme::PAGE_ROW_TITLE)
    .color(theme.text)
    .wrap()
}

fn dialogs(cx: &mut PageContext, card: &Card, fresh: &[&'static str]) {
    if cx.state.passport.expanded {
        expanded(cx, card, fresh);
    }
    if let Some(preview) = cx.state.passport_preview() {
        editor(cx, &preview);
    }
}

/// The larger card beside every stamp in the catalogue, collected or not.
fn expanded(cx: &mut PageContext, card: &Card, fresh: &[&'static str]) {
    let theme = cx.theme;
    let kit = theme.kit(theme.overlay_panel);
    let ink = passport_style(card.appearance.palette).stamp;
    let width = if cx.compact {
        EXPANDED_COMPACT_WIDTH
    } else {
        EXPANDED_WIDTH
    };
    let big = card::card(card, width, fresh).matched(MATCHED_CARD);

    let mut collection = col().w_full().gap(space::S3);
    for definition in CATALOGUE {
        let held = card
            .stamps
            .iter()
            .find(|stamp| stamp.definition.id == definition.id);
        let detail = match held {
            Some(stamp) => format!("Collected {}", stamp.earned.long()),
            None if definition.restricted() => "Confirmed by an Elaris account".to_owned(),
            None => "Not collected yet".to_owned(),
        };
        let artwork = card::stamp(
            definition,
            if held.is_some() {
                ink
            } else {
                theme.text_muted.alpha(0.3)
            },
            COLLECTION_STAMP,
        )
        .key(format!("passport-collection-{}", definition.id));
        collection = collection.child(
            row()
                .w_full()
                .gap(space::S3)
                .center_y()
                .child(artwork)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(definition.name).font(theme::PAGE_ROW_TITLE).color(
                            if held.is_some() {
                                theme.text
                            } else {
                                theme.text_muted
                            },
                        ))
                        .child(
                            text(definition.description)
                                .font(type_::BODY)
                                .color(theme.text_muted)
                                .wrap(),
                        )
                        .child(
                            text(detail)
                                .font(theme::PAGE_FOOTNOTE)
                                .color(theme.text_muted)
                                .wrap(),
                        ),
                ),
        );
    }
    let stamps = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::S3 + space::S1)
        .child(summary(card, theme))
        .child(collection);

    let editable = cx.state.passport_editable();
    let exporting = cx.state.passport.exporting();
    let actions = row()
        .w_full()
        .gap(space::S2)
        .justify_end()
        .child(
            Button::new("Edit")
                .variant(ButtonVariant::Neutral)
                .disabled(!editable)
                .on_press(AppState::open_passport_editor)
                .build(&kit),
        )
        .child(
            Button::new("Copy Image")
                .variant(ButtonVariant::Neutral)
                .disabled(exporting)
                .on_press(AppState::copy_passport_image)
                .build(&kit),
        )
        .child(
            Button::new("Save Image…")
                .variant(ButtonVariant::Submit)
                .disabled(exporting)
                .on_press_tx(AppState::save_passport_image)
                .build(&kit)
                .autofocus(),
        );
    let body = if cx.compact {
        col()
            .w_full()
            .gap(theme::PAGE_SECTION_GAP)
            .items_center()
            .child(big)
            .child(stamps)
    } else {
        row()
            .w_full()
            .gap(theme::PAGE_SECTION_GAP)
            .child(big)
            .child(stamps)
    };
    Dialog::new("passport-expanded", "Your Passport")
        .open(true)
        .fit()
        .width(if cx.compact {
            VIEW_COMPACT_WIDTH
        } else {
            VIEW_WIDTH
        })
        .on_close(AppState::close_passport_view)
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
        .child(col().gap(space::S2).child(label("Artwork")).child(artwork))
        .child(
            text(
                "Your designation and stamps come from your time with Elaris and can't be edited.",
            )
            .font(type_::BODY)
            .color(theme.text_muted)
            .wrap(),
        );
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

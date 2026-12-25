//! Shortcuts, account, linking, contact, and chat dialogs.

use egui::{Align, CornerRadius, Frame, Layout, Margin, Rect, Sense, Stroke, pos2, vec2};

use crate::app::App;
use crate::model::{Action, Dialog};
use crate::theme::{self, Icon};

/// Draws the active dialog and queues its actions for application after the frame.
pub fn show(app: &mut App, ctx: &egui::Context) {
    if ctx.data(|data| data.get_temp::<u64>(egui::Id::new("chat-info-docked-frame")))
        == Some(ctx.cumulative_frame_nr())
    {
        return;
    }
    let Some(dialog) = app.dialog.clone() else {
        return;
    };
    let palette = app.palette;
    let frame = Frame::new()
        .fill(palette.overlay)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(theme::RADIUS + 4))
        .inner_margin(Margin::same(if matches!(dialog, Dialog::Forward { .. }) {
            12
        } else {
            22
        }))
        .shadow(palette.modal_shadow());
    let response = egui::Modal::new(egui::Id::new("dialog"))
        .frame(frame)
        .backdrop_color(palette.shadow)
        .show(ctx, |ui| {
            let desired_width = match dialog {
                Dialog::Shortcuts => shortcuts_width(ui.ctx().content_rect().width()),
                Dialog::About => 380.0,
                Dialog::Statuses => {
                    400.0_f32.min((ui.ctx().content_rect().width() - 64.0).max(180.0))
                }
                Dialog::ArchiveBackup { .. }
                | Dialog::ResumeRestoredAccount(_)
                | Dialog::ConfirmBackupMerge => 420.0,
                Dialog::ConfirmUnlink => 380.0,
                Dialog::ConfirmRemoveAccount(_) => 380.0,
                Dialog::ConfirmLeaveGroup(_) => 380.0,
                Dialog::PairWithPhone => 380.0,
                Dialog::NewContact | Dialog::MessageNumber => 380.0,
                Dialog::NewChat => 420.0,
                Dialog::UnlockLockedChats | Dialog::ConfirmLockChat(_) => 380.0,
                Dialog::ConfirmBlock { .. } => 380.0,
                Dialog::BlockedContacts => {
                    420.0_f32.min((ui.ctx().content_rect().width() - 48.0).max(180.0))
                }
                Dialog::ChatInfo(_) if app.gallery.tab.is_some() => {
                    (ui.ctx().content_rect().width() - 64.0).clamp(180.0, 760.0)
                }
                Dialog::ChatInfo(_) => {
                    360.0_f32.min((ui.ctx().content_rect().width() - 80.0).max(180.0))
                }
                Dialog::ConfirmDeleteChat(_) | Dialog::JoinGroup | Dialog::ConfirmStartOver => {
                    380.0
                }
                Dialog::ConfirmClearChat(_) => 380.0,
                Dialog::ExportChat { .. } => {
                    380.0_f32.min((ui.ctx().content_rect().width() - 48.0).max(180.0))
                }
                Dialog::ConfirmDeleteMessage { .. } | Dialog::ConfirmDeleteSelection { .. } => {
                    380.0
                }
                Dialog::ConfirmRemoveStickerPack { .. } => 380.0,
                Dialog::StickerPack => 420.0,
                Dialog::StickerMaker => 400.0,
                Dialog::Forward { .. } => {
                    let width = ui.ctx().content_rect().width();
                    (width * 0.6)
                        .clamp(420.0, 760.0)
                        .min((width - 48.0).max(1.0))
                }
                Dialog::CreatePoll(_) => 420.0,
                Dialog::SendLocation(_) => 420.0,
                Dialog::PollResults { .. }
                | Dialog::Reactions { .. }
                | Dialog::InteractiveList { .. }
                | Dialog::MessageInfo { .. } => {
                    420.0_f32.min((ui.ctx().content_rect().width() - 64.0).max(180.0))
                }
                Dialog::Labels => 460.0,
            };
            // Reserve the frame and a scrolling gutter before the content's width.
            ui.set_width(desired_width.min((ctx.content_rect().width() - 72.0).max(1.0)));
            ui.spacing_mut().item_spacing.y = 8.0;
            let draw = |ui: &mut egui::Ui| match dialog {
                Dialog::CreatePoll(chat) => super::polls::create(app, ui, &chat),
                Dialog::SendLocation(chat) => super::locations::send(app, ui, &chat),
                Dialog::PollResults { chat, message } => {
                    super::polls::results(app, ui, &chat, &message)
                }
                Dialog::Reactions { chat, message } => reaction_results(app, ui, &chat, &message),
                Dialog::InteractiveList {
                    chat,
                    message,
                    button,
                } => interactive_list(app, ui, &chat, &message, button),
                Dialog::Labels => super::labels::manager(app, ui, &palette),
                Dialog::Shortcuts => shortcuts(app, ui),
                Dialog::About => about(app, ui),
                Dialog::Statuses => super::statuses::show(app, ui),
                Dialog::ArchiveBackup { restore } => super::archive_backup::show(app, ui, restore),
                Dialog::ConfirmBackupMerge => super::archive_backup::confirm_merge(app, ui),
                Dialog::ResumeRestoredAccount(id) => resume_restored_account(app, ui, id),
                Dialog::ConfirmUnlink => confirm_unlink(app, ui),
                Dialog::ConfirmRemoveAccount(id) => confirm_remove(app, ui, id),
                Dialog::ConfirmLeaveGroup(id) => confirm_leave_group(app, ui, &id),
                Dialog::PairWithPhone => pair_with_phone(app, ui),
                Dialog::NewContact => new_contact(app, ui),
                Dialog::MessageNumber => message_number(app, ui),
                Dialog::NewChat => new_chat(app, ui),
                Dialog::UnlockLockedChats => unlock_locked_chats(app, ui),
                Dialog::ConfirmLockChat(id) => confirm_lock_chat(app, ui, &id),
                Dialog::BlockedContacts => super::blocking::list(app, ui),
                Dialog::ConfirmBlock { chat, blocked, .. } => {
                    super::blocking::confirmation(app, ui, &chat, blocked)
                }
                Dialog::ChatInfo(id) => {
                    chat_info(app, ui, &id);
                }
                Dialog::ConfirmDeleteChat(id) => confirm_delete_chat(app, ui, &id),
                Dialog::ConfirmClearChat(id) => confirm_clear_chat(app, ui, &id),
                Dialog::ExportChat {
                    chat,
                    include_media,
                } => super::chat_export::show(app, ui, &chat, include_media),
                Dialog::ConfirmDeleteMessage {
                    chat,
                    message,
                    for_everyone,
                } => confirm_delete_message(app, ui, &chat, &message, for_everyone),
                Dialog::ConfirmDeleteSelection {
                    chat,
                    messages,
                    for_everyone,
                } => {
                    confirm_delete_messages(app, ui, &chat, &messages, for_everyone, true);
                }
                Dialog::ConfirmRemoveStickerPack { name, dir } => {
                    confirm_remove_sticker_pack(app, ui, &name, dir)
                }
                Dialog::Forward { messages, .. } => forward(app, ui, &messages),
                Dialog::JoinGroup => join_group(app, ui),
                Dialog::ConfirmStartOver => confirm_start_over(app, ui),
                Dialog::StickerPack => sticker_pack(app, ui),
                Dialog::StickerMaker => sticker_maker(app, ui),
                Dialog::MessageInfo { chat, message } => {
                    super::message_info::show(app, ui, &chat, &message)
                }
            };
            egui::ScrollArea::vertical()
                .id_salt("dialog-viewport")
                .max_height((ctx.content_rect().height() - 64.0).max(1.0))
                .min_scrolled_height((ctx.content_rect().height() - 64.0).max(1.0))
                .auto_shrink([false, true])
                .show(ui, draw);
        });
    #[cfg(any(test, feature = "demo"))]
    if matches!(app.dialog, Some(Dialog::Forward { .. })) {
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::new(("forward-layout", "modal")),
                response.response.rect,
            )
        });
    }
    if response.should_close() {
        if response.backdrop_response.clicked() {
            app.actions.push(Action::CloseDialog);
        } else if matches!(app.dialog, Some(Dialog::ChatInfo(_))) && app.gallery.tab.is_some() {
            app.actions.push(Action::GalleryTab(None));
        } else {
            app.actions.push(Action::CloseDialog);
        }
    }
}

/// Keep the info panel beside a usable conversation. Small windows retain the
/// existing modal, including its focus containment and gallery back behavior.
pub(crate) fn uses_side_panel(app: &App, ctx: &egui::Context) -> bool {
    app.page == crate::model::Page::Chats
        && ctx.content_rect().width() >= 1040.0_f32.max(app.settings.sidebar_width + 680.0)
        && matches!(&app.dialog, Some(Dialog::ChatInfo(id)) if app.gallery_accessible(id))
}

pub(crate) fn side_panel(app: &mut App, ui: &mut egui::Ui) {
    if !uses_side_panel(app, ui.ctx()) || ui.available_width() < 620.0 {
        return;
    }
    let Some(Dialog::ChatInfo(id)) = app.dialog.clone() else {
        return;
    };
    let palette = app.palette;
    let frame_number = ui.ctx().cumulative_frame_nr();
    ui.ctx()
        .data_mut(|data| data.insert_temp(egui::Id::new("chat-info-docked-frame"), frame_number));
    let panel = egui::Panel::right("chat-info-side-panel")
        .resizable(true)
        .default_size(360.0)
        .size_range(280.0..=480.0)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::same(16)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            chat_info(app, ui, &id);
        });
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::new("chat-info-side-panel-bounds"),
            panel.response.rect,
        )
    });
}

fn reaction_results(app: &mut App, ui: &mut egui::Ui, chat: &str, id: &str) {
    use super::widgets;
    let palette = app.palette;
    ui.horizontal(|ui| {
        theme::text(ui, "Reactions", theme::semibold(18.0), palette.text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::icon_button(ui, Icon::X, 16.0, palette.secondary, palette.text, "Close")
                .clicked()
            {
                app.actions.push(Action::CloseDialog);
            }
        });
    });
    let visible = app
        .chat(chat)
        .is_some_and(|chat| !chat.locked || app.locked_folder_open());
    let row = visible
        .then(|| {
            app.conversations
                .get(chat)
                .and_then(|conversation| conversation.message(id))
                .cloned()
        })
        .flatten();
    let Some(message) = row else {
        widgets::rich_text(
            ui,
            "This message is no longer available.",
            theme::regular(14.0),
            palette.secondary,
        );
        return;
    };
    if message.reactions.is_empty() {
        widgets::rich_text(ui, "No reactions", theme::regular(14.0), palette.secondary);
        return;
    }
    let height = widgets::dialog_scroll_height(ui);
    egui::ScrollArea::vertical()
        .id_salt(("reaction-results", chat, id))
        .max_height(height)
        .auto_shrink([false, true])
        .show_rows(ui, 34.0, message.reactions.len(), |ui, range| {
            for reaction in &message.reactions[range] {
                ui.horizontal(|ui| {
                    let emoji = widgets::line(
                        ui,
                        &reaction.emoji,
                        theme::regular(18.0),
                        palette.text,
                        32.0,
                        1,
                    );
                    let (rect, _) = ui.allocate_exact_size(vec2(32.0, 30.0), Sense::hover());
                    emoji.paint(ui, rect.center() - emoji.size() / 2.0, palette.text);
                    let name = if reaction.from_me {
                        crate::i18n::gettext(app.locale, "You").into_owned()
                    } else if app
                        .settings
                        .screen_privacy
                        .hides(crate::settings::ScreenPrivacyWhat::Name, false)
                    {
                        crate::i18n::gettext(app.locale, "Participant").into_owned()
                    } else {
                        app.display_name_or(&reaction.sender, None)
                    };
                    let reserve = if reaction.from_me { 34.0 } else { 0.0 };
                    let width = (ui.available_width() - reserve).max(20.0);
                    let name =
                        widgets::line(ui, &name, theme::regular(14.0), palette.text, width, 1);
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
                    name.paint(
                        ui,
                        pos2(rect.left(), rect.center().y - name.size().y / 2.0),
                        palette.text,
                    );
                    if reaction.from_me {
                        ui.add_enabled_ui(
                            app.link.is_connected() && message.allows_reaction(),
                            |ui| {
                                if theme::icon_button(
                                    ui,
                                    Icon::X,
                                    14.0,
                                    palette.secondary,
                                    palette.text,
                                    "Remove reaction",
                                )
                                .clicked()
                                {
                                    app.actions.push(Action::React {
                                        chat: chat.into(),
                                        message: id.into(),
                                        emoji: String::new(),
                                    });
                                }
                            },
                        );
                    }
                });
            }
        });
}

fn interactive_list(app: &mut App, ui: &mut egui::Ui, chat: &str, message: &str, button: usize) {
    use super::widgets;
    use crate::model::{Content, InteractiveAction};

    let palette = app.palette;
    let row = app
        .conversations
        .get(chat)
        .and_then(|c| c.message(message))
        .cloned();
    let selected = row.as_ref().and_then(|row| match &row.content {
        Content::Interactive {
            card: Some(card), ..
        } => card.buttons.get(button),
        _ => None,
    });
    ui.horizontal(|ui| {
        let label = selected.map_or("Choose an option", |button| button.label.as_str());
        let heading = widgets::line(
            ui,
            label,
            theme::semibold(18.0),
            palette.text,
            (ui.available_width() - 36.0).max(1.0),
            2,
        );
        let (rect, _) = ui.allocate_exact_size(heading.size(), Sense::hover());
        heading.paint(ui, rect.min, palette.text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::icon_button(ui, Icon::X, 16.0, palette.secondary, palette.text, "Close")
                .clicked()
            {
                app.actions.push(Action::CloseDialog);
            }
        });
    });
    let Some(InteractiveAction::Select(options)) = selected.map(|button| &button.action) else {
        widgets::rich_text(
            ui,
            "This list is no longer available.",
            theme::regular(14.0),
            palette.secondary,
        );
        return;
    };
    let available = row.as_ref().is_some_and(|row| !row.from_me && !row.edited)
        && app.chat(chat).is_some_and(|chat| chat.can_send());
    let pending = app
        .interactive_sending
        .contains(&(chat.to_owned(), message.to_owned()));
    let enabled = available && app.link.is_connected() && !pending;
    if !enabled {
        let reason = if !available {
            "This list can no longer receive replies."
        } else if pending {
            "Sending reply…"
        } else {
            "Connect to WhatsApp to reply"
        };
        widgets::rich_text(ui, reason, theme::regular(13.0), palette.secondary);
    }
    ui.add_space(8.0);
    let height = (ui.ctx().content_rect().height() - 200.0).clamp(100.0, 420.0);
    egui::ScrollArea::vertical()
        .id_salt(("interactive-list", chat, message, button))
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let mut section = "";
                for (choice, option) in options.iter().enumerate() {
                    if section != option.section {
                        section = &option.section;
                        if !section.is_empty() {
                            ui.add_space(8.0);
                            widgets::rich_text(
                                ui,
                                section,
                                theme::semibold(12.5),
                                palette.secondary,
                            );
                            ui.add_space(4.0);
                        }
                    }
                    let id = super::conversation::bubble_id(chat, message).with((
                        "interactive-option",
                        button,
                        choice,
                    ));
                    if interactive_option(ui, &palette, option, id).clicked() {
                        app.actions.push(Action::ReplyInteractive {
                            chat: chat.to_owned(),
                            message: message.to_owned(),
                            button,
                            choice: Some(choice),
                        });
                        app.actions.push(Action::CloseDialog);
                    }
                }
            });
        });
}

/// List choices preserve emoji and wrap their descriptions without clipping.
fn interactive_option(
    ui: &mut egui::Ui,
    palette: &crate::theme::Palette,
    option: &crate::model::InteractiveOption,
    id: egui::Id,
) -> egui::Response {
    let width = ui.available_width().max(1.0);
    let title = super::widgets::line(
        ui,
        &option.title,
        theme::medium(14.0),
        palette.text,
        (width - 52.0).max(1.0),
        2,
    );
    let description = (!option.description.is_empty()).then(|| {
        super::widgets::line(
            ui,
            &option.description,
            theme::regular(12.5),
            palette.secondary,
            (width - 52.0).max(1.0),
            3,
        )
    });
    let height =
        (title.size().y + description.as_ref().map_or(0.0, |line| line.size().y + 4.0) + 20.0)
            .max(60.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let sense = if ui.is_enabled() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &option.title)
    });
    ui.ctx().data_mut(|data| data.insert_temp(id, rect));
    if ui.is_enabled() && (response.hovered() || response.has_focus()) {
        ui.painter().rect_filled(
            rect,
            8.0,
            palette
                .text
                .gamma_multiply(if response.is_pointer_button_down_on() {
                    0.10
                } else {
                    0.06
                }),
        );
    }
    ui.painter().circle_stroke(
        egui::pos2(rect.right() - 18.0, rect.center().y),
        7.0,
        Stroke::new(1.5, palette.secondary),
    );
    theme::reveal_focus(&response);
    let pos = rect.min + vec2(10.0, 10.0);
    title.paint(ui, pos, palette.text);
    if let Some(description) = description {
        description.paint(ui, pos + vec2(0.0, title.size().y + 4.0), palette.secondary);
    }
    if ui.is_enabled() {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn unlock_locked_chats(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let setup = app.settings.chat_lock_code_hash.is_none();
    title(
        ui,
        app,
        if setup {
            "Set up locked chats"
        } else {
            "Locked chats"
        },
    );
    theme::paragraph(
        ui,
        if setup {
            "Choose a local code to open the Locked tab. It is separate from your phone's code. This hides chats in ZapFastest, it does not add another encryption layer."
        } else {
            "Enter your local ZapFastest code. Leaving the Locked tab or closing the window locks it again."
        },
        theme::regular(13.0),
        palette.secondary,
    );
    let entry_id = ui.make_persistent_id("locked-code");
    let confirm_id = ui.make_persistent_id("locked-code-confirm");
    // TextEdit consumes Enter while surrendering focus. Capture and consume
    // it before drawing either editor instead of looking for it afterwards.
    let mut submit = ui
        .memory(|memory| memory.has_focus(entry_id) || (setup && memory.has_focus(confirm_id)))
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    let entry = ui.add(
        egui::TextEdit::singleline(&mut app.chat_lock_entry)
            .id(entry_id)
            .password(true)
            .hint_text("Local code")
            .desired_width(f32::INFINITY),
    );
    if ui.memory(|memory| memory.focused().is_none()) {
        entry.request_focus();
    }
    if setup {
        ui.add(
            egui::TextEdit::singleline(&mut app.chat_lock_confirm)
                .id(confirm_id)
                .password(true)
                .hint_text("Confirm code")
                .desired_width(f32::INFINITY),
        );
        let requirement = crate::i18n::gettext(app.locale, "Use at least {} characters.")
            .replace("{}", &crate::app_lock::MIN_CHAT_LOCK_CHARS.to_string());
        theme::paragraph(ui, &requirement, theme::regular(12.5), palette.secondary);
    }
    if app.chat_lock_error {
        theme::paragraph(
            ui,
            "That code did not match. Try again.",
            theme::regular(13.0),
            palette.danger,
        );
    }
    let ready = !app.chat_lock_entry.trim().is_empty()
        && (!setup
            || (app.chat_lock_entry.trim() == app.chat_lock_confirm.trim()
                && app.chat_lock_entry.trim().chars().count()
                    >= crate::app_lock::MIN_CHAT_LOCK_CHARS));
    ui.horizontal_wrapped(|ui| {
        submit |= ui
            .add_enabled_ui(ready, |ui| {
                theme::pill_button(
                    ui,
                    &palette,
                    if setup {
                        "Set code and open"
                    } else {
                        "Open locked chats"
                    },
                    true,
                )
            })
            .inner
            .clicked();
        if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
            app.actions.push(Action::CloseDialog);
        }
    });
    if submit && ready {
        let code = std::mem::take(&mut app.chat_lock_entry);
        app.actions.push(if setup {
            Action::CreateChatLockCode(code)
        } else {
            Action::UnlockLockedFolder(code)
        });
    }
}

fn confirm_lock_chat(app: &mut App, ui: &mut egui::Ui, id: &str) {
    let palette = app.palette;
    title(ui, app, "Lock this chat?");
    theme::paragraph(
        ui,
        crate::i18n::gettext(
            app.locale,
            "This moves the chat to the Locked tab, hiding it from the normal chat list, search, unread badges, and notifications. The lock status also syncs to your phone. Open Locked with a separate local ZapFastest code to read it.",
        ),
        theme::regular(13.0),
        palette.secondary,
    );
    ui.horizontal_wrapped(|ui| {
        if theme::pill_button(ui, &palette, "Lock chat", true).clicked() {
            app.actions.push(Action::SetLocked(id.to_owned(), true));
            app.actions.push(Action::CloseDialog);
            if app.settings.chat_lock_code_hash.is_none() {
                app.actions.push(Action::OpenLockedFolder);
            }
        }
        if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
            app.actions.push(Action::CloseDialog);
        }
    });
}

/// Draws contact selection and the entry point for messaging an unsaved number.
fn new_chat(app: &mut App, ui: &mut egui::Ui) {
    // Making a group turns the same dialog into its steps.
    if app.new_group.is_some() {
        super::new_group::show(app, ui);
        return;
    }
    let palette = app.palette;
    title(ui, app, "New chat");
    let width = ui.available_width();
    let field = egui::Id::new("new-chat-search");
    // Enter opens the first match the list highlights. It is taken before
    // the field reads the key, so the field does not lose focus first. The
    // matches are worked out after the field, so they include this frame's
    // typing.
    let open_first = !app.new_chat_search.trim().is_empty()
        && ui.memory(|memory| memory.has_focus(field))
        && ui.input_mut(|input| super::keys::take_plain(input, egui::Key::Enter));
    let search = super::widgets::search_field(
        ui,
        &palette,
        field,
        &mut app.new_chat_search,
        "Search contacts",
        width,
    );
    if ui.memory(|memory| memory.focused().is_none()) {
        search.request_focus();
    }
    let needle = crate::util::search_key(app.new_chat_search.trim());
    let contacts = contact_choices(app, &needle);
    let offer_self = app.offers_self(&needle);
    if let Some(contact) = contacts
        .first()
        .filter(|_| open_first && !needle.is_empty())
    {
        let name = app.display_name(&contact.id);
        app.actions.push(Action::StartChat {
            id: contact.id.clone(),
            name,
            dismiss_dialog: true,
        });
    }
    // The list is as tall as its rows, up to the space the dialog has, so a
    // search with few matches gives a short list and many give a full one.
    // Its height comes from this frame's rows, not last frame's size.
    let listed = if contacts.is_empty() && !offer_self {
        1
    } else {
        contacts.len() + usize::from(offer_self)
    };
    let rows = 3 + listed;
    let spacing = ui.spacing().item_spacing.y;
    let content_height = rows as f32 * theme::ROW_HEIGHT + (rows - 1) as f32 * spacing;
    let room = (ui.ctx().content_rect().height() - 280.0).clamp(100.0, 420.0);
    let list_height = content_height.min(room);
    egui::ScrollArea::vertical()
        .id_salt("new-chat-contacts")
        .max_height(list_height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            // New group and Add contact head the list, then "Message
            // yourself", as on the phone.
            let new_group = crate::i18n::gettext(app.locale, "New group");
            if super::chats::action_row(app, ui, Icon::Users, &new_group).clicked() {
                app.actions.push(Action::StartNewGroup);
            }
            let add_contact = crate::i18n::gettext(app.locale, "Add contact");
            if super::chats::action_row(app, ui, Icon::Plus, &add_contact).clicked() {
                app.actions.push(Action::ShowDialog(Dialog::NewContact));
            }
            let message_number = crate::i18n::gettext(app.locale, "Message a number");
            if super::chats::action_row(app, ui, Icon::MessageCircle, &message_number).clicked() {
                app.actions.push(Action::ShowDialog(Dialog::MessageNumber));
            }
            if offer_self {
                super::chats::self_row(app, ui);
            }
            if contacts.is_empty() && !offer_self {
                // No row is drawn to forget the one scrolled into view last.
                ui.ctx()
                    .data_mut(|data| data.remove::<String>(super::chats::revealed_row_id()));
                theme::text(
                    ui,
                    "No matching contacts",
                    theme::regular(13.0),
                    palette.secondary,
                );
            }
            // Rows a list's height or more away from view only take their
            // room: drawing hundreds of unseen contacts each frame stalled
            // the dialog. Those near it stay, for Tab to reach the next.
            let near = ui.clip_rect().expand2(vec2(0.0, list_height));
            for (index, contact) in contacts.into_iter().enumerate() {
                let selected = index == 0 && !needle.is_empty();
                let row = Rect::from_min_size(
                    ui.cursor().min,
                    vec2(ui.available_width(), theme::ROW_HEIGHT),
                );
                if !selected && !near.intersects(row) {
                    let revealed = super::chats::revealed_row_id();
                    if ui
                        .ctx()
                        .data(|data| data.get_temp::<String>(revealed))
                        .as_deref()
                        == Some(contact.id.as_str())
                    {
                        ui.ctx().data_mut(|data| data.remove::<String>(revealed));
                    }
                    ui.allocate_space(row.size());
                    continue;
                }
                ui.push_id(&contact.id, |ui| {
                    super::chats::contact_row(app, ui, &contact, selected)
                });
            }
        });
}

pub(super) fn contact_choices(app: &App, needle: &str) -> Vec<crate::model::Contact> {
    let locked: std::collections::HashSet<&str> = app
        .chats
        .iter()
        .filter(|chat| chat.locked)
        .map(|chat| chat.id.as_str())
        .collect();
    let matches_person = |id: &str, chat: Option<&crate::model::Chat>| -> bool {
        let Some(phone) = crate::model::phone_of(id) else {
            return false;
        };
        if app.me.as_deref() == Some(id) || locked.contains(id) {
            return false;
        }
        if needle.is_empty() {
            return true;
        }
        match app.person_name_without_phone(id, None, chat) {
            Some(name) => app.name_matches(&name, needle) || phone.contains(needle),
            None => crate::util::phone_title_matches(phone, needle),
        }
    };
    let mut contacts: Vec<(String, crate::model::Contact)> = app
        .contacts
        .values()
        .filter(|contact| matches_person(&contact.id, None))
        .map(|contact| {
            let key = app
                .person_name_without_phone(&contact.id, None, None)
                .map(|name| crate::util::search_key(&name))
                .unwrap_or_else(|| {
                    crate::util::search_key(&crate::util::phone(
                        crate::model::phone_of(&contact.id).unwrap_or_default(),
                    ))
                });
            (key, contact.clone())
        })
        .collect();
    for chat in &app.chats {
        if chat.kind == crate::model::ChatKind::Direct
            && !app.contacts.contains_key(&chat.id)
            && matches_person(&chat.id, Some(chat))
        {
            let title = app.chat_title(chat);
            let key = crate::util::search_key(&title);
            let contact = crate::model::Contact {
                id: chat.id.clone(),
                full_name: Some(title),
                ..Default::default()
            };
            contacts.push((key, contact));
        }
    }
    contacts.sort_by(|(a, _), (b, _)| a.cmp(b));
    contacts.into_iter().map(|(_, contact)| contact).collect()
}

/// The groups `person` shares with us, by name, as `(id, name)`: those whose
/// member list includes them and us. Groups we left are not shared any more,
/// and a locked group stays in the locked folder rather than showing here.
fn groups_in_common(app: &App, person: &str) -> Vec<(String, String)> {
    let ours = app.our_ids();
    let mut groups: Vec<(String, String)> = app
        .chats
        .iter()
        .filter(|chat| chat.is_group() && !chat.left && !chat.locked)
        // A member list without us is a group we are out of, however we got
        // out of it.
        .filter(|chat| {
            let has = |id: &str| chat.participants.iter().any(|member| member == id);
            has(person) && ours.iter().any(|me| has(me))
        })
        .map(|chat| (chat.id.clone(), app.chat_title(chat)))
        .collect();
    groups.sort_by(|a, b| {
        a.1.to_lowercase()
            .cmp(&b.1.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    groups
}

/// Lists the groups we share with a contact inside their details dialog.
fn common_groups(
    app: &mut App,
    ui: &mut egui::Ui,
    person: &str,
    groups: &[(String, String)],
    max_height: f32,
) {
    let palette = app.palette;
    theme::text(
        ui,
        crate::i18n::gettext(app.locale, "Groups in common"),
        theme::medium(12.5),
        palette.secondary,
    );
    ui.add_space(4.0);
    let row_height = 30.0;
    let mut open = None;
    egui::ScrollArea::vertical()
        .id_salt(("common-groups", person))
        .max_height(max_height)
        .min_scrolled_height(0.0)
        .auto_shrink([false, true])
        .show_rows(ui, row_height, groups.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (group, name) in &groups[range] {
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), row_height),
                    egui::Sense::click(),
                );
                if ui.is_rect_visible(rect) {
                    if response.hovered() {
                        super::widgets::dialog_row_highlight(ui, rect, palette.surface_hover);
                    }
                    let picture = app.avatar(group);
                    let avatar = egui::Rect::from_center_size(
                        egui::pos2(rect.left() + 16.0, rect.center().y),
                        egui::Vec2::splat(24.0),
                    );
                    super::widgets::paint_avatar(
                        ui,
                        &palette,
                        avatar,
                        name,
                        group,
                        picture.as_deref(),
                    );
                    let line = super::widgets::line(
                        ui,
                        name,
                        theme::regular(13.0),
                        palette.text,
                        rect.width() - 40.0,
                        1,
                    );
                    line.paint(
                        ui,
                        egui::pos2(rect.left() + 34.0, rect.center().y - line.size().y / 2.0),
                        palette.text,
                    );
                }
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    open = Some(group.clone());
                }
            }
        });
    if let Some(group) = open {
        app.actions
            .extend([Action::OpenChat(group), Action::CloseDialog]);
    }
    ui.add_space(6.0);
}

/// Draws international-number entry, validation feedback and lookup submission.
fn message_number(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    title(
        ui,
        app,
        &crate::i18n::gettext(app.locale, "Message a number"),
    );
    theme::paragraph(
        ui,
        crate::i18n::gettext(
            app.locale,
            "Enter a phone number with its country code. You do not need to save it as a contact.",
        ),
        theme::regular(13.0),
        palette.secondary,
    );
    let id = egui::Id::new("message-number-phone");
    let focused = ui.memory(|memory| memory.has_focus(id));
    let submitted =
        focused && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    let field = ui.add_enabled(
        !app.new_contact_pending,
        egui::TextEdit::singleline(&mut app.new_contact_phone)
            .id(id)
            .hint_text("+15551234567")
            .desired_width(f32::INFINITY),
    );
    if ui.memory(|memory| memory.focused().is_none()) {
        field.request_focus();
    }
    let digits = crate::util::international_phone(&app.new_contact_phone);
    let ready = digits.is_some() && !app.new_contact_pending;
    if app.new_contact_pending {
        theme::text(
            ui,
            crate::i18n::gettext(app.locale, "Checking the number…"),
            theme::regular(12.5),
            palette.secondary,
        );
    }
    ui.horizontal(|ui| {
        let message = ui
            .add_enabled_ui(ready, |ui| {
                theme::pill_button(
                    ui,
                    &palette,
                    &crate::i18n::gettext(app.locale, "Message"),
                    true,
                )
            })
            .inner
            .clicked();
        if ready && (submitted || message) {
            app.actions.push(Action::NewContact {
                phone: digits.expect("validated number"),
                first: String::new(),
                last: String::new(),
                to_phone: None,
            });
        }
        if theme::pill_button(
            ui,
            &palette,
            &crate::i18n::gettext(app.locale, "Cancel"),
            false,
        )
        .clicked()
        {
            app.actions.push(Action::CloseDialog);
        }
    });
}

/// Draws recipient selection or the review step; forwarding requires explicit confirmation.
fn forward(app: &mut App, ui: &mut egui::Ui, messages: &[String]) {
    let palette = app.palette;
    ui.spacing_mut().item_spacing.y = 4.0;
    let height = ui.ctx().content_rect().height();
    ui.set_height(
        (height * 0.8)
            .clamp(300.0, 800.0)
            .min((height - 48.0).max(1.0)),
    );
    let heading = if messages.len() == 1 {
        crate::i18n::gettext(app.locale, "Forward message").into_owned()
    } else {
        crate::i18n::ngettext(
            app.locale,
            "Forward {count} message",
            "Forward {count} messages",
            messages.len() as u32,
        )
        .replace("{count}", &messages.len().to_string())
    };
    title(ui, app, &heading);
    // Lay out the real footer first, upwards from the bottom. Wrapped notes
    // and translated buttons then leave exactly their measured room for the
    // list, rather than relying on a guessed header/footer height.
    let mut footer = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("forward-footer")
            .max_rect(ui.available_rect_before_wrap())
            .layout(Layout::bottom_up(Align::Min)),
    );
    forward_footer(app, &mut footer);
    let footer_rect = footer.min_rect();
    #[cfg(any(test, feature = "demo"))]
    ui.ctx().data_mut(|data| {
        data.insert_temp(egui::Id::new(("forward-layout", "footer")), footer_rect)
    });
    if app.forward_reviewing {
        theme::text(
            ui,
            crate::i18n::gettext(app.locale, "Forward to these chats?"),
            theme::medium(14.5),
            palette.text,
        );
        ui.add_space(8.0);
        let list = egui::ScrollArea::vertical()
            .id_salt("forward-review")
            .max_height((footer_rect.top() - ui.cursor().top() - 8.0).max(1.0))
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for id in &app.forward_recipients {
                    if let Some(chat) = app.chat(id) {
                        theme::text(ui, app.chat_title(chat), theme::regular(14.0), palette.text);
                    }
                }
            });
        #[cfg(any(test, feature = "demo"))]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::new(("forward-layout", "list")), list.inner_rect)
        });
        #[cfg(not(any(test, feature = "demo")))]
        let _ = list;
        return;
    }
    let width = ui.available_width();
    let search = super::widgets::search_field(
        ui,
        &palette,
        egui::Id::new("forward-search"),
        &mut app.forward_search,
        "Search chats",
        width,
    );
    if ui.memory(|memory| memory.focused().is_none()) {
        search.request_focus();
    }
    ui.add_space(4.0);

    let needle = crate::util::search_key(app.forward_search.trim());
    // Keep indices so only rows on screen copy chat metadata or participant lists.
    let mut chats: Vec<usize> = (0..app.chats.len())
        .filter(|&index| {
            let chat = &app.chats[index];
            if !forwardable(chat) {
                return false;
            }
            needle.is_empty() || forward_matches(app, chat, &forward_title(app, chat), &needle)
        })
        .collect();
    chats.sort_by_key(|&index| std::cmp::Reverse(app.chats[index].last_activity));

    let row_height = 52.0;
    let max_height = (footer_rect.top() - ui.cursor().top() - 8.0).max(1.0);
    // With room for one recipient a click swaps it; otherwise a full list
    // takes no more.
    let full = app.forward_limit > 1 && app.forward_recipients.len() >= app.forward_limit;

    let list = egui::ScrollArea::vertical()
        .id_salt("forward-chats")
        .max_height(max_height)
        .min_scrolled_height(0.0)
        .auto_shrink([false, false])
        .show_rows(ui, row_height, chats.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &index in &chats[range] {
                let id = app.chats[index].id.clone();
                let title = forward_title(app, &app.chats[index]);
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::click());
                theme::reveal_focus(&response);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        ui.is_enabled(),
                        app.forward_recipients.contains(&id),
                        &title,
                    )
                });
                #[cfg(any(test, feature = "demo"))]
                ui.ctx().data_mut(|data| {
                    data.insert_temp(egui::Id::new(("forward-recipient", &id)), rect)
                });
                let selected = app.forward_recipients.contains(&id);
                let blocked = full && !selected;
                if ui.is_rect_visible(rect) {
                    if (response.hovered() && !blocked) || selected {
                        super::widgets::dialog_row_highlight(ui, rect, palette.surface_hover);
                    }
                    let check = egui::Rect::from_center_size(
                        pos2(rect.right() - 18.0, rect.center().y),
                        egui::Vec2::splat(20.0),
                    );
                    if super::widgets::round_check(
                        ui, &palette, check, &id, selected, !blocked, &title,
                    ) {
                        app.actions.push(Action::ToggleForwardRecipient(id.clone()));
                    }
                    let avatar = egui::Rect::from_center_size(
                        pos2(rect.left() + 23.0, rect.center().y),
                        egui::Vec2::splat(38.0),
                    );
                    let picture = app.avatar(&id);
                    super::widgets::paint_avatar(
                        ui,
                        &palette,
                        avatar,
                        &title,
                        &id,
                        picture.as_deref(),
                    );
                    let line = super::widgets::line(
                        ui,
                        &title,
                        theme::medium(14.5),
                        if blocked {
                            palette.secondary
                        } else {
                            palette.text
                        },
                        rect.width() - 90.0,
                        1,
                    );
                    line.paint(
                        ui,
                        pos2(rect.left() + 50.0, rect.center().y - line.size().y / 2.0),
                        if blocked {
                            palette.secondary
                        } else {
                            palette.text
                        },
                    );
                }
                let response = if blocked {
                    response
                } else {
                    response.on_hover_cursor(egui::CursorIcon::PointingHand)
                };
                if response.clicked() && !blocked {
                    app.actions.push(Action::ToggleForwardRecipient(id));
                }
            }
            if chats.is_empty() {
                theme::text(
                    ui,
                    "No writable chats found",
                    theme::regular(13.5),
                    palette.secondary,
                );
            }
        });
    #[cfg(any(test, feature = "demo"))]
    ui.ctx().data_mut(|data| {
        data.insert_temp(egui::Id::new(("forward-layout", "list")), list.inner_rect)
    });
    #[cfg(not(any(test, feature = "demo")))]
    let _ = list;
}

fn forward_footer(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    if app.forward_reviewing {
        ui.horizontal(|ui| {
            if theme::pill_button(
                ui,
                &palette,
                &crate::i18n::gettext(app.locale, "Back"),
                false,
            )
            .clicked()
            {
                app.actions.push(Action::BackToForwardSelection);
            }
            if theme::pill_button(
                ui,
                &palette,
                &crate::i18n::gettext(app.locale, "Forward"),
                true,
            )
            .clicked()
            {
                app.actions.push(Action::ConfirmForward);
            }
        });
        return;
    }
    let count = app.forward_recipients.len();
    // Keep the action visible even when the translated count needs truncation.
    let (label, action) = if count > 1 {
        (
            crate::i18n::gettext(app.locale, "Review recipients"),
            Action::ReviewForward,
        )
    } else {
        (
            crate::i18n::gettext(app.locale, "Forward"),
            Action::ConfirmForward,
        )
    };
    ui.horizontal(|ui| {
        let button_width = ui
            .painter()
            .layout_no_wrap(label.to_string(), theme::semibold(13.0), palette.on_accent)
            .size()
            .x
            + 36.0;
        let count_width =
            (ui.available_width() - button_width - ui.spacing().item_spacing.x).max(1.0);
        ui.allocate_ui(vec2(count_width, 20.0), |ui| {
            theme::text(
                ui,
                crate::i18n::ngettext(
                    app.locale,
                    "{count} recipient selected",
                    "{count} recipients selected",
                    count as u32,
                )
                .replace("{count}", &count.to_string()),
                theme::regular(13.5),
                palette.secondary,
            );
        });
        let button = ui
            .add_enabled_ui(count > 0, |ui| {
                theme::pill_button(ui, &palette, &label, true)
            })
            .inner;
        if button.clicked() {
            app.actions.push(action);
        }
    });
    // This UI lays out bottom-up: the note sits above the action row.
    let full = app.forward_limit > 1 && app.forward_recipients.len() >= app.forward_limit;
    let limit = if app.forward_limit == 1 {
        Some(
            crate::i18n::gettext(
                app.locale,
                "Messages forwarded many times can be sent to one chat at a time",
            )
            .into_owned(),
        )
    } else if full {
        Some(
            crate::i18n::ngettext(
                app.locale,
                "You can forward to up to {count} chat",
                "You can forward to up to {count} chats",
                app.forward_limit as u32,
            )
            .replace("{count}", &app.forward_limit.to_string()),
        )
    } else {
        None
    };
    if let Some(limit) = limit {
        ui.add(
            egui::Label::new(
                egui::RichText::new(limit)
                    .font(theme::regular(13.0))
                    .color(palette.secondary),
            )
            .wrap(),
        );
    }
}

/// Cached title of `chat` while the forward picker stays open.
fn forward_title(app: &App, chat: &crate::model::Chat) -> String {
    if let Some(title) = app.forward_titles.borrow().get(&chat.id) {
        return title.clone();
    }
    let title = app.chat_title(chat);
    app.forward_titles
        .borrow_mut()
        .insert(chat.id.clone(), title.clone());
    title
}

/// Whether the forward search `needle` (a `search_key`) finds a chat by
/// its title, ignoring case and accents, or by its number.
fn forward_matches(app: &App, chat: &crate::model::Chat, title: &str, needle: &str) -> bool {
    needle.is_empty()
        || app.text_matches(title, needle)
        || chat.phone().is_some_and(|phone| phone.contains(needle))
}

/// Uses the model's send permissions to reject unavailable forwarding
/// destinations. Locked chats stay out of the picker, which would otherwise
/// list them outside the locked folder.
pub(crate) fn forwardable(chat: &crate::model::Chat) -> bool {
    chat.can_send() && !chat.locked
}

fn title(ui: &mut egui::Ui, app: &mut App, label: &str) {
    let palette = app.palette;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close =
                theme::icon_button(ui, Icon::X, 16.0, palette.secondary, palette.text, "Close");
            #[cfg(any(test, feature = "demo"))]
            if matches!(app.dialog, Some(Dialog::Forward { .. })) {
                ui.ctx().data_mut(|data| {
                    data.insert_temp(egui::Id::new(("forward-layout", "close")), close.rect)
                });
            }
            if close.clicked() {
                app.actions.push(Action::CloseDialog);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                theme::paragraph(ui, label, theme::bold(18.0), palette.text);
            });
        });
    });
    ui.add_space(4.0);
}

/// The shortcuts dialog's width with its two columns, and with one.
const SHORTCUTS_WIDE: f32 = 920.0;
const SHORTCUTS_NARROW: f32 = 540.0;
/// The space between the two columns.
const SHORTCUTS_GUTTER: f32 = 32.0;

/// How wide the shortcuts dialog is in a window `window` wide: two columns
/// where they fit, one otherwise, and never wider than the window.
fn shortcuts_width(window: f32) -> f32 {
    let room = window - 64.0;
    if room >= SHORTCUTS_WIDE {
        SHORTCUTS_WIDE
    } else {
        SHORTCUTS_NARROW.min(room).max(180.0)
    }
}

/// One shortcut: its keys in a column `keys_width` wide, then what it does,
/// wrapped in the room that is left.
fn shortcut_row(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    keys_width: f32,
    keys: &str,
    what: &str,
) {
    ui.horizontal_top(|ui| {
        let rest = (ui.available_width() - keys_width - ui.spacing().item_spacing.x).max(60.0);
        ui.allocate_ui_with_layout(vec2(keys_width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(keys_width);
            theme::text(
                ui,
                super::keys::label(keys),
                theme::semibold(13.0),
                palette.text,
            );
        });
        ui.allocate_ui_with_layout(vec2(rest, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(rest);
            theme::paragraph(ui, what, theme::regular(13.0), palette.secondary);
        });
    });
}

fn shortcuts(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    title(ui, app, "Keyboard shortcuts");
    // Reserve enough width for the longest shortcut before laying out the rows.
    let keys_width = super::keys::SHORTCUTS
        .iter()
        .map(|(keys, _)| {
            ui.painter()
                .layout_no_wrap(
                    super::keys::label(keys),
                    theme::semibold(13.0),
                    egui::Color32::WHITE,
                )
                .size()
                .x
        })
        .fold(0.0, f32::max)
        .ceil();
    // Two columns in a window wide enough for them; whatever the window
    // still cannot show scrolls, so the title and the close button stay.
    let width = ui.available_width();
    let columns = if width >= SHORTCUTS_WIDE { 2 } else { 1 };
    let column = (width - SHORTCUTS_GUTTER * (columns - 1) as f32) / columns as f32;
    let per_column = super::keys::SHORTCUTS.len().div_ceil(columns);
    let height = (ui.ctx().content_rect().height() - 190.0).max(120.0);
    egui::ScrollArea::vertical()
        .id_salt("shortcuts")
        .max_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = SHORTCUTS_GUTTER;
                for rows in super::keys::SHORTCUTS.chunks(per_column) {
                    ui.allocate_ui_with_layout(
                        vec2(column, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(column);
                            ui.spacing_mut().item_spacing = vec2(18.0, 8.0);
                            for (keys, what) in rows {
                                let what = crate::i18n::gettext(app.locale, what);
                                shortcut_row(ui, &palette, keys_width, keys, &what);
                            }
                        },
                    );
                }
            });
        });
    ui.add_space(12.0);
    // The hint bar's × hides it; this brings it back.
    let mut hints = app.settings.show_shortcut_hints;
    if ui
        .checkbox(
            &mut hints,
            crate::i18n::gettext(app.locale, "Show shortcut hints under the message box"),
        )
        .changed()
    {
        app.actions.push(Action::SetShortcutHints(hints));
    }
}

fn about(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    title(ui, app, "About");
    ui.horizontal(|ui| {
        let (logo, _) = ui.allocate_exact_size(egui::Vec2::splat(44.0), egui::Sense::hover());
        theme::mark(ui, logo.center(), 44.0);
        ui.vertical(|ui| {
            theme::text(ui, "ZapFastest", theme::bold(17.0), palette.text);
            theme::text(
                ui,
                format!("Version {}", env!("CARGO_PKG_VERSION")),
                theme::regular(13.0),
                palette.secondary,
            );
        });
    });
    ui.add_space(6.0);
    theme::paragraph(
        ui,
        "A community fork of ZapFastest and ZapFastest, maintained by a daily user. Built with Rust, egui and whatsapp-rust. Messages are end-to-end encrypted on this device.",
        theme::regular(13.0),
        palette.text,
    );
    theme::paragraph(
        ui,
        "This is an unofficial client. Using it may be against WhatsApp's terms of service and could get an account suspended.",
        theme::regular(12.5),
        palette.secondary,
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if theme::link(ui, "Source code", theme::medium(13.0), palette.link).clicked() {
            app.actions
                .push(Action::OpenUrl(crate::config::GITHUB_REPO_URL.to_owned()));
        }
        theme::text(ui, "·", theme::regular(13.0), palette.dim);
        if theme::link(ui, "whatsapp-rust", theme::medium(13.0), palette.link).clicked() {
            app.actions.push(Action::OpenUrl(
                "https://github.com/oxidezap/whatsapp-rust".to_owned(),
            ));
        }
    });
    ui.add_space(4.0);
    if super::widgets::credit(ui, &palette, app.locale) {
        app.actions
            .push(Action::OpenUrl(super::widgets::AUTHOR_URL.to_owned()));
    }
}

/// Formats the localized singular or plural selected-message count.
fn selected_message_count(locale: crate::i18n::Locale, count: usize) -> String {
    crate::i18n::ngettext(
        locale,
        "{count} selected message",
        "{count} selected messages",
        count as u32,
    )
    .replace("{count}", &count.to_string())
}

fn confirm_delete_chat(app: &mut App, ui: &mut egui::Ui, id: &str) {
    let palette = app.palette;
    let name = app
        .chat(id)
        .map_or_else(|| "this chat".to_owned(), |chat| chat.name.clone());
    title(ui, app, "Delete chat?");
    theme::paragraph(
        ui,
        format!(
            "This deletes your chat with {name}, including all messages, on this computer and on your phone. It cannot be undone."
        ),
        theme::regular(13.5),
        palette.text,
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                if danger_button(ui, app, "Delete") {
                    app.actions.push(Action::DeleteChat(id.to_owned()));
                    app.actions.push(Action::CloseDialog);
                }
                if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

fn confirm_clear_chat(app: &mut App, ui: &mut egui::Ui, id: &str) {
    let palette = app.palette;
    let name = app
        .chat(id)
        .map_or_else(|| "this chat".to_owned(), |chat| chat.name.clone());
    title(ui, app, "Clear chat?");
    theme::paragraph(
        ui,
        format!(
            "This clears every message in your chat with {name}, including downloaded media, on this computer and on your phone. The chat itself stays. It cannot be undone."
        ),
        theme::regular(13.5),
        palette.text,
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                if danger_button(ui, app, "Clear chat") {
                    app.actions.push(Action::ClearChat(id.to_owned()));
                    app.actions.push(Action::CloseDialog);
                }
                if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

fn join_group(app: &mut App, ui: &mut egui::Ui) {
    use crate::model::InviteState;
    let palette = app.palette;
    let Some(invite) = app.invite.clone() else {
        app.actions.push(Action::CloseDialog);
        return;
    };
    let (info, joining) = match &invite.state {
        InviteState::Loading => {
            title(ui, app, "Group invite");
            ui.horizontal(|ui| {
                crate::motion::egui_spinner(ui);
                ui.label(egui::RichText::new("Looking up the group…").color(palette.secondary));
            });
            cancel_row(app, ui);
            return;
        }
        InviteState::Failed(error) => {
            title(ui, app, "Group invite");
            theme::paragraph(ui, error, theme::regular(13.5), palette.text);
            cancel_row(app, ui);
            return;
        }
        InviteState::Ready(info) => (info, false),
        InviteState::Joining(info) => (info, true),
    };
    super::widgets::rich_text(ui, &info.subject, theme::semibold(17.0), palette.text);
    let members = if info.members == 1 {
        "1 member".to_owned()
    } else {
        format!("{} members", info.members)
    };
    ui.label(egui::RichText::new(members).color(palette.secondary));
    if let Some(description) = &info.description {
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .max_height(140.0)
            .show(ui, |ui| {
                super::widgets::rich_text(ui, description, theme::regular(13.5), palette.text);
            });
    }
    let member = app.chats.iter().any(|chat| chat.id == info.id);
    if info.approval && !member {
        ui.add_space(4.0);
        theme::paragraph(
            ui,
            "An admin must approve your request before you join.",
            theme::regular(13.0),
            palette.secondary,
        );
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = match (member, info.approval) {
                (true, _) => "Open chat",
                (false, true) => "Request to join",
                (false, false) => "Join group",
            };
            let join = ui.add_enabled_ui(!joining, |ui| {
                theme::pill_button(ui, &palette, if joining { "Joining…" } else { label }, true)
            });
            if join.inner.clicked() {
                app.actions.push(Action::JoinGroup);
            }
            if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        });
    });
}

fn cancel_row(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::pill_button(ui, &palette, "Close", false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        });
    });
}

/// A sticker pack shared in a chat: its stickers, and a button to add it.
fn sticker_pack(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let Some((pack, publisher)) = app.sticker_preview.clone() else {
        title(ui, app, &crate::i18n::gettext(locale, "Sticker pack"));
        ui.horizontal(|ui| {
            theme::spinner(ui, 16.0, palette.accent);
            theme::text(
                ui,
                crate::i18n::gettext(locale, "Downloading the pack…"),
                theme::regular(13.0),
                palette.secondary,
            );
        });
        cancel_row(app, ui);
        return;
    };
    title(ui, app, &pack.name);
    if !publisher.trim().is_empty() {
        theme::text(ui, &publisher, theme::regular(13.0), palette.secondary);
    }
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            super::picker::sticker_preview_grid(ui, &palette, &pack.stickers, app.window_focused);
        });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::pill_button(
                ui,
                &palette,
                &crate::i18n::gettext(locale, "Add to my stickers"),
                true,
            )
            .clicked()
            {
                app.actions.push(Action::AddStickerPack);
            }
            if theme::pill_button(ui, &palette, &crate::i18n::gettext(locale, "Close"), false)
                .clicked()
            {
                app.actions.push(Action::CloseDialog);
            }
        });
    });
}

/// Height of the sticker maker's picture area.
const MAKER_VIEW: f32 = 300.0;

/// Crops a chosen picture into a sticker: drag the square to move it, use the
/// slider to size it, and tag it with emojis before adding or sending it.
fn sticker_maker(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    title(ui, app, &crate::i18n::gettext(locale, "Make a sticker"));
    let Some(mut draft) = app.sticker_draft.clone() else {
        cancel_row(app, ui);
        return;
    };
    let (area, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), MAKER_VIEW), Sense::drag());
    let scale = (area.width() / draft.width as f32).min(area.height() / draft.height as f32);
    let picture = egui::Rect::from_center_size(
        area.center(),
        vec2(draft.width as f32 * scale, draft.height as f32 * scale),
    );
    if response.dragged() && scale > 0.0 {
        let delta = response.drag_delta() / scale;
        draft.crop = draft.crop.moved(
            delta.x.round() as i64,
            delta.y.round() as i64,
            draft.width,
            draft.height,
        );
    }
    if ui.is_rect_visible(area) {
        ui.painter()
            .rect_filled(area, CornerRadius::same(theme::RADIUS), palette.surface);
        super::widgets::file_image(ui, &draft.source)
            .fit_to_exact_size(picture.size())
            .paint_at(ui, picture);
        let crop = egui::Rect::from_min_size(
            picture.min + vec2(draft.crop.x as f32, draft.crop.y as f32) * scale,
            egui::Vec2::splat(draft.crop.side as f32 * scale),
        );
        // Dim what the sticker leaves out.
        let shade = palette.shadow.gamma_multiply(1.6);
        for outside in [
            egui::Rect::from_min_max(picture.min, pos2(picture.max.x, crop.min.y)),
            egui::Rect::from_min_max(pos2(picture.min.x, crop.max.y), picture.max),
            egui::Rect::from_min_max(
                pos2(picture.min.x, crop.min.y),
                pos2(crop.min.x, crop.max.y),
            ),
            egui::Rect::from_min_max(
                pos2(crop.max.x, crop.min.y),
                pos2(picture.max.x, crop.max.y),
            ),
        ] {
            if outside.is_positive() {
                ui.painter().rect_filled(outside, 0.0, shade);
            }
        }
        ui.painter().rect_stroke(
            crop,
            0.0,
            Stroke::new(2.0, egui::Color32::WHITE),
            egui::StrokeKind::Inside,
        );
    }
    let response = response.on_hover_cursor(egui::CursorIcon::Grab);
    let _ = response;
    let largest = draft.width.min(draft.height).max(1);
    let smallest = (largest / 8).max(1);
    let mut side = draft.crop.side;
    ui.horizontal(|ui| {
        theme::text(
            ui,
            crate::i18n::gettext(locale, "Size"),
            theme::regular(13.0),
            palette.secondary,
        );
        ui.spacing_mut().slider_width = ui.available_width() - 8.0;
        ui.add(egui::Slider::new(&mut side, smallest..=largest).show_value(false));
    });
    if side != draft.crop.side {
        draft.crop = draft.crop.resized(side, draft.width, draft.height);
    }
    if draft.transparent {
        ui.horizontal(|ui| {
            let label = crate::i18n::gettext(locale, "Keep the transparent background");
            let response = super::widgets::switch(ui, &palette, &mut draft.keep_transparent);
            theme::reveal_focus(&response);
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    ui.is_enabled(),
                    draft.keep_transparent,
                    &*label,
                )
            });
            theme::text(ui, &*label, theme::regular(13.0), palette.text);
        });
    }
    Frame::new()
        .fill(palette.surface)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut draft.emojis)
                    .id(egui::Id::new("sticker-maker-emojis"))
                    .hint_text(
                        egui::RichText::new(crate::i18n::gettext(
                            locale,
                            "Emojis that describe it, like 😂 or ❤️",
                        ))
                        .color(palette.dim)
                        .font(theme::regular(13.0)),
                    )
                    .font(theme::regular(13.0))
                    .text_color(palette.text)
                    .frame(Frame::NONE)
                    .desired_width(f32::INFINITY),
            );
        });
    app.sticker_draft = Some(draft);
    ui.add_space(10.0);
    let can_send = app.open_chat.is_some();
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if can_send
                && theme::pill_button(ui, &palette, &crate::i18n::gettext(locale, "Send"), true)
                    .clicked()
            {
                app.actions.push(Action::MakeSticker { send: true });
            }
            if theme::pill_button(
                ui,
                &palette,
                &crate::i18n::gettext(locale, "Add to favorites"),
                !can_send,
            )
            .clicked()
            {
                app.actions.push(Action::MakeSticker { send: false });
            }
            if theme::pill_button(ui, &palette, &crate::i18n::gettext(locale, "Cancel"), false)
                .clicked()
            {
                app.actions.push(Action::CloseDialog);
            }
        });
    });
}

fn confirm_start_over(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    title(ui, app, "Start over?");
    theme::paragraph(
        ui,
        "ZapFastest keeps your unreadable archive as a separate file, creates a new one, and asks you to link again. Linking again brings back recent history from your phone. Afterwards, remove the old ZapFastest entry under Linked devices on your phone.",
        theme::regular(13.5),
        palette.text,
    );
    theme::paragraph(
        ui,
        "If you can restore the original keyring instead, choose Cancel and Try again: nothing is lost that way.",
        theme::regular(13.0),
        palette.secondary,
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                if danger_button(ui, app, "Start over") {
                    app.actions.push(Action::StartOverArchive);
                }
                if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

/// Formats localized deletion guidance for direct or selected messages and the chosen scope.
fn deletion_body(locale: crate::i18n::Locale, for_everyone: bool, count: Option<usize>) -> String {
    match (for_everyone, count) {
        (false, None) => crate::i18n::gettext(locale, "This removes the message from your phone and linked devices. Other people keep their copy. Connect to WhatsApp to delete it. This cannot be undone.").into_owned(),
        (true, None) => crate::i18n::gettext(locale, "Everyone in this chat will see \"This message was deleted\" instead. It cannot be undone.").into_owned(),
        (false, Some(_)) => crate::i18n::gettext(locale, "This removes these messages from your phone and linked devices. Other people keep their copy. Connect to WhatsApp to delete them. This cannot be undone.").into_owned(),
        (true, Some(count)) => crate::i18n::ngettext(locale, "Everyone in this chat will see \"This message was deleted\" in place of the selected message. This cannot be undone.", "Everyone in this chat will see \"This message was deleted\" in place of the selected messages. This cannot be undone.", count as u32).into_owned(),
    }
}

/// Confirms deleting one message. Enter is deliberately not bound here: a
/// stray keypress must not destroy a message.
fn confirm_delete_message(
    app: &mut App,
    ui: &mut egui::Ui,
    chat: &str,
    id: &str,
    for_everyone: bool,
) {
    confirm_delete_messages(app, ui, chat, &[id.to_owned()], for_everyone, false);
}

/// Draws the batch-delete confirmation and queues the confirmed deletion scope.
fn confirm_delete_messages(
    app: &mut App,
    ui: &mut egui::Ui,
    chat: &str,
    ids: &[String],
    for_everyone: bool,
    selection: bool,
) {
    let palette = app.palette;
    let heading = if for_everyone {
        crate::i18n::gettext(app.locale, "Delete for everyone?")
    } else {
        crate::i18n::gettext(app.locale, "Delete for me?")
    };
    let body = deletion_body(app.locale, for_everyone, selection.then_some(ids.len()));
    title(ui, app, heading.as_ref());
    if selection && !ids.is_empty() {
        theme::text(
            ui,
            selected_message_count(app.locale, ids.len()),
            theme::medium(14.5),
            palette.text,
        );
    }
    theme::paragraph(ui, &body, theme::regular(13.5), palette.text);

    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                if danger_button(ui, app, crate::i18n::gettext(app.locale, "Delete").as_ref()) {
                    for id in ids {
                        let (chat, id) = (chat.to_owned(), id.clone());
                        let action = if for_everyone {
                            Action::DeleteForEveryone { chat, id }
                        } else {
                            Action::DeleteForMe { chat, id }
                        };
                        app.actions.push(action);
                    }
                    app.actions.push(Action::CancelSelection);
                    app.actions.push(Action::CloseDialog);
                }
                if theme::pill_button(
                    ui,
                    &palette,
                    crate::i18n::gettext(app.locale, "Cancel").as_ref(),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

fn confirm_remove_sticker_pack(
    app: &mut App,
    ui: &mut egui::Ui,
    name: &str,
    dir: std::path::PathBuf,
) {
    let palette = app.palette;
    title(ui, app, "Remove sticker pack?");
    theme::paragraph(
        ui,
        crate::i18n::gettext(
            app.locale,
            "This deletes \"{}\" and its stickers from this computer. To use it again, import it again.",
        )
        .replace("{}", name),
        theme::regular(13.5),
        palette.text,
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                if danger_button(ui, app, "Remove") {
                    app.actions.push(Action::DeleteStickerPack(dir));
                    app.actions.push(Action::CloseDialog);
                }
                if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

fn confirm_unlink(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    title(ui, app, "Unlink this computer?");
    theme::paragraph(
        ui,
        "This removes the device from WhatsApp and deletes the chats stored here. You can link again with a new code.",
        theme::regular(13.5),
        palette.text,
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                if danger_button(ui, app, "Unlink") {
                    app.actions.push(Action::Unlink);
                }
                if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

fn resume_restored_account(app: &mut App, ui: &mut egui::Ui, id: crate::model::AccountId) {
    let palette = app.palette;
    let locale = app.locale;
    title(
        ui,
        app,
        &crate::i18n::gettext(locale, "Resume this restored account?"),
    );
    theme::paragraph(
        ui,
        &*crate::i18n::gettext(
            locale,
            "Close ZapFastest on the original installation before continuing. Both installations share the same linked-device identity and must not connect at the same time. Resuming reconnects to WhatsApp and may send pending messages or account changes from the backup. If the phone has invalidated the session, you will need to link again.",
        ),
        theme::regular(13.5),
        palette.text,
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if theme::pill_button(
            ui,
            &palette,
            &crate::i18n::gettext(locale, "Resume connection"),
            true,
        )
        .clicked()
        {
            app.actions.push(Action::ResumeRestoredAccount(id));
            app.actions.push(Action::CloseDialog);
        }
        if theme::pill_button(
            ui,
            &palette,
            &crate::i18n::gettext(locale, "Keep offline"),
            false,
        )
        .clicked()
        {
            app.actions.push(Action::CloseDialog);
        }
    });
}

fn confirm_remove(app: &mut App, ui: &mut egui::Ui, id: crate::model::AccountId) {
    let palette = app.palette;
    let locale = app.locale;
    title(
        ui,
        app,
        &crate::i18n::gettext(locale, "Remove this account?"),
    );
    theme::paragraph(
        ui,
        crate::i18n::gettext(
            locale,
            "This unlinks the number on this computer and deletes its local chats. Other accounts stay.",
        )
        .as_ref(),
        theme::regular(13.5),
        palette.text,
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                if danger_button(ui, app, &crate::i18n::gettext(locale, "Remove")) {
                    app.actions.push(Action::RemoveAccount(id));
                    app.actions.push(Action::CloseDialog);
                }
                if theme::pill_button(ui, &palette, &crate::i18n::gettext(locale, "Cancel"), false)
                    .clicked()
                {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

fn confirm_leave_group(app: &mut App, ui: &mut egui::Ui, id: &str) {
    let palette = app.palette;
    let chat = app.chat(id);
    let archived = chat.is_some_and(|chat| chat.archived);
    let channel = chat.is_some_and(crate::model::Chat::is_channel);
    let locale = app.locale;
    let question = if channel {
        crate::i18n::gettext(locale, "Leave this channel?")
    } else {
        crate::i18n::gettext(locale, "Leave this group?")
    };
    title(ui, app, question.as_ref());
    theme::paragraph(
        ui,
        crate::i18n::gettext(
            locale,
            "You will not receive new messages. The local history stays on this computer.",
        ),
        theme::regular(13.5),
        palette.text,
    );
    ui.add_space(10.0);
    let leave_label = if channel {
        crate::i18n::gettext(locale, "Leave channel")
    } else {
        crate::i18n::gettext(locale, "Leave group")
    };
    if danger_button(ui, app, leave_label.as_ref()) {
        app.actions.push(Action::LeaveGroup {
            chat: id.to_owned(),
            archive: false,
        });
    }
    if !archived {
        ui.add_space(4.0);
        let archive_label = if channel {
            crate::i18n::gettext(locale, "Leave channel and archive")
        } else {
            crate::i18n::gettext(locale, "Leave group and archive")
        };
        if theme::pill_button(ui, &palette, archive_label.as_ref(), false).clicked() {
            app.actions.push(Action::LeaveGroup {
                chat: id.to_owned(),
                archive: true,
            });
        }
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                if theme::pill_button(
                    ui,
                    &palette,
                    crate::i18n::gettext(locale, "Cancel").as_ref(),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

/// Why the number dialogs cannot act yet.
const NUMBER_TOO_SHORT: &str = "Enter the whole number, starting with the country code";

fn pair_with_phone(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    title(ui, app, "Link with a phone number");
    theme::paragraph(
        ui,
        "Enter the WhatsApp phone number with its country code. Do not include a plus sign or leading zero. You will get a code to enter on the phone.",
        theme::regular(13.0),
        palette.secondary,
    );
    ui.add_space(4.0);
    let id = egui::Id::new("pair-phone");
    let submit = ui.memory(|memory| memory.has_focus(id))
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    let field = Frame::new()
        .fill(palette.surface)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Set the row height from the field instead of the shorter label.
                ui.set_min_height(
                    ui.ctx()
                        .fonts_mut(|fonts| fonts.row_height(&theme::regular(16.0)))
                        + 4.0,
                );
                theme::text(ui, "+", theme::semibold(16.0), palette.secondary);
                let response = ui.add(
                    egui::TextEdit::singleline(&mut app.pair_phone)
                        .id(id)
                        .hint_text(
                            egui::RichText::new("15551234567")
                                .color(palette.dim)
                                .font(theme::regular(16.0)),
                        )
                        .font(theme::regular(16.0))
                        .text_color(palette.text)
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY),
                );
                if !response.has_focus() && app.pair_phone.is_empty() {
                    response.request_focus();
                }
            });
        });
    theme::focus_outline(ui, id, field.response.rect, f32::from(theme::RADIUS));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                let ready = app.pair_phone.chars().filter(char::is_ascii_digit).count() >= 7;
                // Stay the main action, but look and read as unavailable until
                // the number is long enough.
                let get_code = ui
                    .add_enabled_ui(ready, |ui| {
                        theme::pill_button(ui, &palette, "Get a code", true)
                            .on_disabled_hover_text(NUMBER_TOO_SHORT)
                    })
                    .inner;
                if (get_code.clicked() || submit) && ready {
                    app.actions
                        .push(Action::PairWithPhone(app.pair_phone.clone()));
                }
                if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
                    app.actions.push(Action::CloseDialog);
                }
            },
        );
    });
}

fn new_contact(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    title(ui, app, "New contact");
    theme::paragraph(
        ui,
        "Enter a phone number with its country code, without a plus sign or leading zero. Add a name to save the contact, or leave it blank to open the chat. WhatsApp uses the first name as the display name.",
        theme::regular(13.0),
        palette.secondary,
    );
    ui.add_space(4.0);
    let boxed =
        |ui: &mut egui::Ui, plus: bool, inner: &mut dyn FnMut(&mut egui::Ui) -> egui::Response| {
            let field = Frame::new()
                .fill(palette.surface)
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // Use the field height to align the plus sign.
                        ui.set_min_height(
                            ui.ctx()
                                .fonts_mut(|fonts| fonts.row_height(&theme::regular(16.0)))
                                + 4.0,
                        );
                        if plus {
                            theme::text(ui, "+", theme::semibold(16.0), palette.secondary);
                        }
                        inner(ui)
                    })
                    .inner
                });
            theme::focus_outline(
                ui,
                field.inner.id,
                field.response.rect,
                f32::from(theme::RADIUS),
            );
            field.inner
        };
    macro_rules! edit {
        ($buffer:expr, $salt:literal, $hint:literal, $width:expr) => {
            egui::TextEdit::singleline($buffer)
                .id(egui::Id::new($salt))
                .hint_text(
                    egui::RichText::new($hint)
                        .color(palette.dim)
                        .font(theme::regular(16.0)),
                )
                .font(theme::regular(16.0))
                .text_color(palette.text)
                .frame(egui::Frame::NONE)
                .desired_width($width)
        };
    }
    let phone_empty = app.new_contact_phone.is_empty();
    let phone_field = boxed(ui, true, &mut |ui| {
        let response = ui.add(edit!(
            &mut app.new_contact_phone,
            "new-contact-phone",
            "15551234567",
            f32::INFINITY
        ));
        if !response.has_focus() && phone_empty {
            response.request_focus();
        }
        response
    });
    ui.add_space(4.0);
    let stacked_names = ui.available_width() < 360.0;
    let names_layout = if stacked_names {
        Layout::top_down(Align::Min)
    } else {
        Layout::left_to_right(Align::Center)
    };
    let (first_field, last_field) = ui
        .with_layout(names_layout, |ui| {
            let half = if stacked_names {
                ui.available_width() - 24.0
            } else {
                (ui.available_width() - ui.spacing().item_spacing.x) / 2.0 - 24.0
            };
            let format = egui::TextFormat::simple(theme::regular(16.0), palette.text);
            let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                crate::bidi::layout_field(ui, text.as_str(), &format, wrap)
            };
            let first_align = if crate::bidi::base_rtl(&app.new_contact_name) {
                Align::RIGHT
            } else {
                Align::LEFT
            };
            let last_align = if crate::bidi::base_rtl(&app.new_contact_last) {
                Align::RIGHT
            } else {
                Align::LEFT
            };
            let first = boxed(ui, false, &mut |ui| {
                ui.add(
                    edit!(
                        &mut app.new_contact_name,
                        "new-contact-first",
                        "First name",
                        half
                    )
                    .horizontal_align(first_align)
                    .layouter(&mut layouter),
                )
            });
            let last = boxed(ui, false, &mut |ui| {
                ui.add(
                    edit!(
                        &mut app.new_contact_last,
                        "new-contact-last",
                        "Surname",
                        half
                    )
                    .horizontal_align(last_align)
                    .layouter(&mut layouter),
                )
            });
            (first, last)
        })
        .inner;
    // A leading plus, spaces, hyphens and brackets are formatting; anything
    // else (an extension, a letter) would change the number, so it is refused.
    let digits = crate::util::international_phone(&app.new_contact_phone).unwrap_or_default();
    let ready = !digits.is_empty() && !app.new_contact_pending;
    let named = !app.new_contact_name.trim().is_empty() || !app.new_contact_last.trim().is_empty();
    let submitted =
        (phone_field.lost_focus() || first_field.lost_focus() || last_field.lost_focus())
            && ui.input(|input| input.key_pressed(egui::Key::Enter));
    ui.add_space(4.0);
    // As on the phone, each contact chooses; the choice starts the next one.
    ui.add_enabled(
        named,
        egui::Checkbox::new(
            &mut app.new_contact_to_phone,
            crate::i18n::gettext(app.locale, "Also save to your phone's contacts"),
        ),
    );
    let to_phone = Some(app.new_contact_to_phone);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if app.new_contact_pending {
            theme::spinner(ui, 16.0, palette.accent);
            theme::text(
                ui,
                "Checking the number…",
                theme::regular(12.5),
                palette.secondary,
            );
        }
        ui.with_layout(
            Layout::right_to_left(Align::Center).with_main_wrap(true),
            |ui| {
                let (save, message) = ui
                    .add_enabled_ui(ready, |ui| {
                        let hint = if app.new_contact_pending {
                            "Checking the number…"
                        } else {
                            NUMBER_TOO_SHORT
                        };
                        let save = theme::pill_button(ui, &palette, "Save contact", named)
                            .on_disabled_hover_text(hint)
                            .clicked();
                        let message = theme::pill_button(ui, &palette, "Message", !named)
                            .on_disabled_hover_text(hint)
                            .clicked();
                        (save, message)
                    })
                    .inner;
                if theme::pill_button(ui, &palette, "Cancel", false).clicked() {
                    app.actions.push(Action::CloseDialog);
                }
                // Enter saves a named contact or opens an unnamed chat.
                if ready && (save || (submitted && named)) {
                    app.actions.push(Action::NewContact {
                        phone: digits.clone(),
                        first: app.new_contact_name.trim().to_owned(),
                        last: app.new_contact_last.trim().to_owned(),
                        to_phone,
                    });
                } else if ready && (message || submitted) {
                    app.actions.push(Action::NewContact {
                        phone: digits.clone(),
                        first: String::new(),
                        last: String::new(),
                        to_phone: None,
                    });
                }
            },
        );
    });
}

/// Draws chat details and queues the available contact or group management actions.
fn chat_info(app: &mut App, ui: &mut egui::Ui, id: &str) {
    if app.gallery.tab.is_some() && app.gallery.chat.as_deref() == Some(id) {
        super::gallery::show(app, ui, id);
        return;
    }
    let content_top = ui.cursor().top();
    // ScrollArea also caps itself to available height. Area's previous size
    // must not become that cap, or nested scroll heights oscillate on reflow.
    ui.set_max_height((ui.ctx().content_rect().height() - 80.0).max(0.0));
    let palette = app.palette;
    // Group members may not have an existing chat.
    let chat = app
        .chat(id)
        .cloned()
        .unwrap_or_else(|| crate::model::Chat::new(id.to_owned(), app.display_name(id)));
    let has_chat = app.chat(id).is_some();
    let name = app.chat_title(&chat);
    let heading = if matches!(chat.community, Some(crate::model::CommunityRole::Parent)) {
        crate::i18n::gettext(app.locale, "Community")
    } else if chat.is_group() {
        crate::i18n::gettext(app.locale, "Group")
    } else if chat.is_channel() {
        crate::i18n::gettext(app.locale, "Channel")
    } else {
        crate::i18n::gettext(app.locale, "Contact")
    };
    ui.horizontal(|ui| {
        theme::text(ui, heading.as_ref(), theme::bold(18.0), palette.text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::icon_button(ui, Icon::X, 16.0, palette.secondary, palette.text, "Close")
                .clicked()
            {
                app.actions.push(Action::CloseDialog);
            }
            if has_chat && app.gallery_accessible(id) {
                let label = crate::i18n::gettext(app.locale, "Media, links and docs");
                let response = if theme::soft_button_width(ui, &label, true) > ui.available_width()
                {
                    theme::icon_button(
                        ui,
                        Icon::Image,
                        16.0,
                        palette.secondary,
                        palette.text,
                        &label,
                    )
                } else {
                    theme::soft_button(ui, &palette, Some(Icon::Image), &label, false)
                };
                if response.clicked() {
                    app.actions.push(Action::OpenGallery { chat: id.into() });
                }
            }
        });
    });
    ui.add_space(4.0);
    let description = chat
        .group_description
        .as_deref()
        .filter(|text| chat.is_group() && !text.trim().is_empty());
    // Described groups also leave room around the dialog. In short windows,
    // shrink the photo so the description and actions retain their space.
    let window = ui.ctx().content_rect().height() - if description.is_some() { 112.0 } else { 0.0 };
    let mut photo = (window * 0.34).clamp(120.0, 240.0);
    if description.is_some() {
        photo = photo.min((window - 400.0).max(96.0));
    }
    // Reserve timer controls without moving descriptions and actions below
    // the window. Pictures can shrink while text keeps its readable size.
    photo = (photo - 56.0).max(48.0);
    let picture = app.avatar_full(id).or_else(|| app.avatar(id));
    let mine = app.me.as_deref() == Some(id);
    let editable = chat.phone().is_some() && !mine;
    // Saving or cancelling leaves the editor buffer checked out.
    let mut editing = app.contact_edit.take().filter(|_| editable);
    let mut saved = None;
    let mut leave = false;
    let can_leave = chat.can_leave(&app.our_ids());
    // A group's name and photo, when WhatsApp lets us change them. Nothing is
    // offered while a change is on its way.
    let saving = app.group_saving.contains(id);
    let group_editable = chat.can_edit_info() && !saving;
    let mut renaming = app.group_name_edit.take().filter(|_| group_editable);
    let mut group_action = None;
    ui.vertical_centered(|ui| {
        if group_editable {
            group_action = group_photo(app, ui, &name, id, photo, picture.as_deref());
        } else if let Some(picture) = picture.as_deref() {
            let label = crate::i18n::gettext(app.locale, "View photo");
            if super::widgets::clickable_avatar(
                ui,
                &palette,
                &name,
                id,
                photo,
                Some(picture),
                &label,
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(label.as_ref())
            .clicked()
            {
                app.actions
                    .push(Action::PreviewImage(picture.to_path_buf()));
            }
        } else {
            super::widgets::avatar(ui, &palette, &name, id, photo, None);
        }
        if editable {
            let label = crate::i18n::gettext(app.locale, "Set local picture");
            if ui
                .button(label)
                .on_hover_text(crate::i18n::gettext(
                    app.locale,
                    "Only changes this contact's picture in this account on this computer",
                ))
                .clicked()
            {
                app.actions.push(Action::PickLocalAvatar(id.to_owned()));
            }
            if app
                .local_avatars
                .contains_key(&crate::local_avatars::key(id))
                && ui
                    .button(crate::i18n::gettext(app.locale, "Reset local picture"))
                    .clicked()
            {
                app.actions.push(Action::ResetLocalAvatar(id.to_owned()));
            }
        }
        ui.add_space(6.0);
        if let Some(draft) = renaming.as_mut() {
            match group_name_field(app, ui, draft) {
                Some(true) => {
                    let typed = draft.trim();
                    // An empty or unchanged name closes the editor and sends nothing.
                    group_action = Some(if typed.is_empty() || typed == chat.name {
                        Action::CloseGroupName
                    } else {
                        Action::SetGroupName {
                            chat: id.to_owned(),
                            name: typed.to_owned(),
                        }
                    });
                }
                Some(false) => group_action = Some(Action::CloseGroupName),
                None => {}
            }
        } else if group_editable {
            let edit = crate::i18n::gettext(app.locale, "Edit group name");
            // Center the name and its pencil together.
            let button = 15.0 + 12.0;
            let spacing = ui.spacing().item_spacing.x;
            let available = ui.available_width();
            let text_width = super::widgets::line(
                ui,
                &name,
                theme::bold(19.0),
                palette.text,
                (available - button - spacing).max(40.0),
                1,
            )
            .size()
            .x;
            ui.horizontal(|ui| {
                ui.add_space(((available - text_width - spacing - button) / 2.0).max(0.0));
                ui.allocate_ui(vec2(text_width + 1.0, 30.0), |ui| {
                    super::widgets::selectable_rich_text(
                        ui,
                        &name,
                        theme::bold(19.0),
                        palette.text,
                    );
                });
                let pencil = theme::icon_button(
                    ui,
                    Icon::Pencil,
                    15.0,
                    palette.secondary,
                    palette.text,
                    &edit,
                );
                ui.ctx()
                    .data_mut(|data| data.insert_temp(group_name_button_id(), pencil.rect));
                if pencil.clicked() {
                    // The field appears next frame; egui keeps a focus
                    // request that long.
                    ui.memory_mut(|memory| memory.request_focus(group_name_field_id()));
                    // An unnamed group starts empty rather than from its
                    // members' summary, the title `chat_title` falls back to.
                    let unnamed = chat.name.trim().is_empty()
                        || (chat.name == "Group" && !chat.group_subject_known);
                    group_action = Some(Action::EditGroupName(if unnamed {
                        String::new()
                    } else {
                        chat.name.clone()
                    }));
                }
            });
        } else if let Some((first, last)) = editing.as_mut() {
            let mut submit = false;
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 288.0).max(0.0) / 2.0);
                let name_field = |ui: &mut egui::Ui, buffer: &mut String, salt: &str, hint| {
                    let format = egui::TextFormat::simple(theme::semibold(15.0), palette.text);
                    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                        crate::bidi::layout_field(ui, text.as_str(), &format, wrap)
                    };
                    let align = if crate::bidi::base_rtl(buffer) {
                        Align::RIGHT
                    } else {
                        Align::LEFT
                    };
                    let field = Frame::new()
                        .fill(palette.surface)
                        .corner_radius(CornerRadius::same(theme::RADIUS))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(buffer)
                                    .id(egui::Id::new(salt))
                                    .hint_text(
                                        egui::RichText::new(hint)
                                            .color(palette.dim)
                                            .font(theme::semibold(15.0)),
                                    )
                                    .font(theme::semibold(15.0))
                                    .text_color(palette.text)
                                    .frame(Frame::NONE)
                                    .desired_width(108.0)
                                    .horizontal_align(align)
                                    .layouter(&mut layouter),
                            )
                        });
                    theme::focus_outline(
                        ui,
                        field.inner.id,
                        field.response.rect,
                        f32::from(theme::RADIUS),
                    );
                    field.inner
                };
                let first_field = name_field(ui, first, "contact-first", "First name");
                let last_field = name_field(ui, last, "contact-last", "Surname");
                if ui.memory(|memory| memory.focused().is_none()) {
                    first_field.request_focus();
                }
                submit = (first_field.lost_focus() || last_field.lost_focus())
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if theme::icon_button(
                    ui,
                    Icon::Check,
                    18.0,
                    palette.secondary,
                    palette.accent,
                    "Save name (Enter)",
                )
                .clicked()
                {
                    submit = true;
                }
            });
            if submit && !(first.trim().is_empty() && last.trim().is_empty()) {
                saved = Some((first.trim().to_owned(), last.trim().to_owned()));
            }
        } else {
            super::widgets::selectable_rich_text(ui, &name, theme::bold(19.0), palette.text);
        }
        if let Some(phone) = chat.phone() {
            theme::selectable_text(
                ui,
                crate::util::phone(phone),
                theme::regular(13.5),
                palette.secondary,
            );
        }
        if saving {
            theme::text(
                ui,
                crate::i18n::gettext(app.locale, "Saving…"),
                theme::regular(12.5),
                palette.dim,
            );
        }
        if chat.is_group() && !chat.participants.is_empty() {
            theme::text(
                ui,
                crate::i18n::ngettext(
                    app.locale,
                    "{} member",
                    "{} members",
                    chat.participants.len() as u32,
                )
                .replace("{}", &chat.participants.len().to_string()),
                theme::regular(13.5),
                palette.secondary,
            );
        }
        if let Some(presence) = app.presence.get(id) {
            let status = if presence.online {
                "online".to_owned()
            } else if let Some(seen) = presence.last_seen {
                crate::util::last_seen(app.locale, seen)
            } else {
                String::new()
            };
            if !status.is_empty() {
                theme::text(ui, status, theme::regular(12.5), palette.dim);
            }
        }
        // The chat's disappearing-message timer, read-only. A timer WhatsApp
        // turned off reads as "Off", which is a fact; a chat whose timer
        // nobody has mentioned draws nothing rather than guessing.
        match &chat.community {
            Some(crate::model::CommunityRole::Member {
                parent,
                announcement,
                general,
            }) => {
                let role = if *announcement {
                    crate::i18n::gettext(app.locale, "Community announcements")
                } else if *general {
                    crate::i18n::gettext(app.locale, "Community general chat")
                } else {
                    crate::i18n::gettext(app.locale, "Community group")
                };
                theme::text(ui, role, theme::regular(13.0), palette.secondary);
                if let Some(parent_chat) = app.chat(parent).filter(|known| !known.locked) {
                    let name = app.chat_title(parent_chat);
                    if theme::soft_button(ui, &palette, Some(Icon::Users), &name, false).clicked() {
                        app.actions
                            .push(Action::ShowDialog(Dialog::ChatInfo(parent.clone())));
                    }
                }
            }
            Some(crate::model::CommunityRole::Parent) => {
                let mut children: Vec<_> = app
                    .chats
                    .iter()
                    .filter(|known| {
                        !known.locked
                            && !known.left
                            && matches!(&known.community,
                    Some(crate::model::CommunityRole::Member { parent, .. }) if parent == id)
                    })
                    .map(|known| (known.id.clone(), app.chat_title(known)))
                    .collect();
                children.sort_by(|a, b| a.1.cmp(&b.1));
                theme::text(
                    ui,
                    crate::i18n::gettext(app.locale, "Community groups"),
                    theme::bold(13.0),
                    palette.text,
                );
                if children.is_empty() {
                    theme::text(
                        ui,
                        crate::i18n::gettext(app.locale, "No linked groups are known yet."),
                        theme::regular(13.0),
                        palette.secondary,
                    );
                }
                egui::ScrollArea::vertical()
                    .id_salt(("community-children", id))
                    .max_height(120.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (child, name) in children {
                            if theme::soft_button(ui, &palette, Some(Icon::Users), &name, false)
                                .clicked()
                            {
                                app.actions
                                    .push(Action::ShowDialog(Dialog::ChatInfo(child)));
                            }
                        }
                    });
            }
            None => {}
        }
        let timer = crate::util::disappearing_line(app.locale, chat.ephemeral_expiration);
        // Recorded every frame, drawn or not, so a test reading the marker
        // after the row went away sees nothing instead of the last frame.
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                disappearing_timer_id(),
                timer.as_deref().map(|text| TimerRow {
                    text: text.to_owned(),
                    rect: Rect::NOTHING,
                }),
            )
        });
        if let Some(text) = timer {
            let drawn = disappearing_timer_row(ui, &palette, &text);
            ui.ctx()
                .data_mut(|data| data.insert_temp(disappearing_timer_id(), Some(drawn)));
        }
        let timer_editable = !chat.locked
            && !chat.left
            && !chat.is_channel()
            && (chat.kind == crate::model::ChatKind::Direct || chat.can_edit_info());
        if timer_editable {
            let current = chat.ephemeral_expiration;
            egui::ComboBox::from_id_salt(("disappearing-timer", id))
                .width(ui.available_width())
                .truncate()
                .selected_text(crate::i18n::gettext(
                    app.locale,
                    "Change disappearing messages",
                ))
                .show_ui(ui, |ui| {
                    for (seconds, label) in [
                        (0, crate::i18n::gettext(app.locale, "Off")),
                        (86400, crate::i18n::gettext(app.locale, "24 hours")),
                        (604800, crate::i18n::gettext(app.locale, "7 days")),
                        (7776000, crate::i18n::gettext(app.locale, "90 days")),
                    ] {
                        if ui
                            .selectable_label(current == Some(seconds), label)
                            .clicked()
                            && current != Some(seconds)
                        {
                            app.actions
                                .push(Action::SetDisappearingTimer(id.to_owned(), seconds));
                        }
                    }
                });
        }
        if can_leave {
            ui.add_space(8.0);
            let leave_label = if chat.is_channel() {
                crate::i18n::gettext(app.locale, "Leave channel")
            } else {
                crate::i18n::gettext(app.locale, "Leave group")
            };
            if danger_button(ui, app, leave_label.as_ref()) {
                leave = true;
            }
        }
    });
    if let Some((first, last)) = saved {
        editing = None;
        app.actions.push(Action::SaveContact {
            id: id.to_owned(),
            first,
            last,
        });
    }
    app.contact_edit = editing;
    app.group_name_edit = renaming;
    if let Some(action) = group_action {
        app.actions.push(action);
    }
    if leave {
        app.actions
            .push(Action::ShowDialog(Dialog::ConfirmLeaveGroup(id.to_owned())));
    }
    ui.add_space(8.0);
    let mut buttons: Vec<(Icon, &str, Vec<Action>)> = Vec::new();
    if !chat.is_group() && !mine {
        buttons.push((
            Icon::MessageCircle,
            "Message",
            vec![
                Action::StartChat {
                    id: chat.id.clone(),
                    name: name.clone(),
                    dismiss_dialog: true,
                },
                Action::CloseDialog,
            ],
        ));
    }
    if editable {
        let known = app
            .contacts
            .get(id)
            .and_then(|contact| contact.full_name.as_deref())
            .is_some_and(|full| !full.is_empty());
        buttons.push((
            Icon::User,
            if known { "Rename" } else { "Add to contacts" },
            vec![Action::EditContact {
                id: id.to_owned(),
                name: name.trim_start_matches('~').to_owned(),
            }],
        ));
    }
    if let Some(phone) = chat.phone() {
        buttons.push((
            Icon::Copy,
            "Copy number",
            vec![Action::CopyText(format!("+{phone}"))],
        ));
    }
    if has_chat {
        let muted = chat.muted(crate::util::now());
        buttons.push(if muted {
            (
                Icon::Bell,
                "Unmute",
                vec![Action::SetMuted(chat.id.clone(), None)],
            )
        } else {
            (
                Icon::BellOff,
                "Mute",
                vec![Action::SetMuted(chat.id.clone(), Some(0))],
            )
        });
        buttons.push((
            if chat.pinned { Icon::PinOff } else { Icon::Pin },
            if chat.pinned { "Unpin" } else { "Pin" },
            vec![Action::SetPinned(chat.id.clone(), !chat.pinned)],
        ));
        buttons.push((
            Icon::Archive,
            if chat.archived {
                "Unarchive"
            } else {
                "Archive"
            },
            vec![
                Action::SetArchived(chat.id.clone(), !chat.archived),
                Action::CloseDialog,
            ],
        ));
    }
    let button_font = theme::medium(13.0);
    let button_height = ui.fonts_mut(|fonts| fonts.row_height(&button_font)) + 14.0;
    let mut footer_rows = 0usize;
    let mut row_width = 0.0;
    for (_, label, _) in &buttons {
        let width = theme::soft_button_width(ui, label, true);
        let gap = if row_width > 0.0 {
            ui.spacing().item_spacing.x
        } else {
            0.0
        };
        if row_width > 0.0 && row_width + gap + width > ui.available_width() {
            footer_rows += 1;
            row_width = width;
        } else {
            row_width += gap + width;
        }
    }
    footer_rows += usize::from(row_width > 0.0);
    let footer_height = footer_rows as f32 * (button_height + ui.spacing().item_spacing.y) + 4.0;
    let muted_height = if chat.muted_until.is_some() {
        ui.fonts_mut(|fonts| fonts.row_height(&theme::regular(12.5))) + ui.spacing().item_spacing.y
    } else {
        0.0
    };
    // Reserve the controls at their actual font metrics. Scrollable content
    // receives only the space left inside the modal's two window-edge margins.
    let content_cap = (ui.ctx().content_rect().height() - 80.0).max(0.0);
    let heading_height = ui.fonts_mut(|fonts| fonts.row_height(&theme::medium(12.5)));
    let members_heading = if chat.is_group() && !chat.participants.is_empty() {
        heading_height + ui.spacing().item_spacing.y + 10.0
    } else {
        0.0
    };
    let describing = app.group_description_edit.take().filter(|_| group_editable);
    if let Some(mut draft) = describing {
        ui.add_space(4.0);
        match group_description_field(app, ui, &mut draft) {
            Some(true) => app.actions.push(Action::SetGroupDescription {
                chat: id.to_owned(),
                description: draft,
            }),
            Some(false) => app.actions.push(Action::CloseGroupDescription),
            None => app.group_description_edit = Some(draft),
        }
        ui.add_space(8.0);
    } else if group_editable && description.is_none() {
        ui.add_space(4.0);
        let add = crate::i18n::gettext(app.locale, "Add group description");
        if super::widgets::menu_item(ui, &palette, Some(Icon::Pencil), add.as_ref()) {
            app.actions
                .push(Action::EditGroupDescription(String::new()));
        }
        ui.add_space(8.0);
    } else if let Some(description) = description {
        ui.horizontal(|ui| {
            theme::text(
                ui,
                crate::i18n::gettext(app.locale, "Description"),
                theme::medium(12.5),
                palette.secondary,
            );
            if group_editable
                && theme::icon_button(
                    ui,
                    Icon::Pencil,
                    15.0,
                    palette.secondary,
                    palette.text,
                    &crate::i18n::gettext(app.locale, "Edit group description"),
                )
                .clicked()
            {
                app.actions
                    .push(Action::EditGroupDescription(description.to_owned()));
            }
        });
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("group-description")
            .max_height(
                (content_cap
                    - (ui.cursor().top() - content_top)
                    - footer_height
                    - muted_height
                    - members_heading
                    - 20.0)
                    .clamp(0.0, 120.0),
            )
            .min_scrolled_height(0.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                theme::selectable_text(ui, description, theme::regular(13.5), palette.text);
            });
        ui.add_space(8.0);
    }
    if chat.is_group() && !chat.participants.is_empty() {
        let members = app.participant_list(&chat);
        theme::text(
            ui,
            crate::i18n::ngettext(
                app.locale,
                "{} member",
                "{} members",
                u32::try_from(members.len()).unwrap_or(u32::MAX),
            )
            .replace("{}", &members.len().to_string()),
            theme::medium(12.5),
            palette.secondary,
        );
        ui.add_space(4.0);
        // Limit the visible rows because groups can have thousands of members.
        let row_height = 30.0;
        let members_height =
            (content_cap - (ui.cursor().top() - content_top) - footer_height - muted_height - 6.0)
                .clamp(0.0, row_height * 8.0);
        let mut open = None;
        egui::ScrollArea::vertical()
            .id_salt("members")
            .max_height(members_height)
            .min_scrolled_height(0.0)
            .auto_shrink([false, true])
            .show_rows(ui, row_height, members.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (member, name) in &members[range] {
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), row_height),
                        egui::Sense::click(),
                    );
                    if ui.is_rect_visible(rect) {
                        if response.hovered() {
                            super::widgets::dialog_row_highlight(ui, rect, palette.surface_hover);
                        }
                        let picture = app.avatar(member);
                        let avatar = egui::Rect::from_center_size(
                            egui::pos2(rect.left() + 16.0, rect.center().y),
                            egui::Vec2::splat(24.0),
                        );
                        super::widgets::paint_avatar(
                            ui,
                            &palette,
                            avatar,
                            name.trim_start_matches('~'),
                            member,
                            picture.as_deref(),
                        );
                        let line = super::widgets::line(
                            ui,
                            name,
                            theme::regular(13.0),
                            palette.text,
                            rect.width() - 40.0,
                            1,
                        );
                        line.paint(
                            ui,
                            egui::pos2(rect.left() + 34.0, rect.center().y - line.size().y / 2.0),
                            palette.text,
                        );
                    }
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        open = Some(member.clone());
                    }
                }
            });
        if let Some(member) = open
            && Some(member.as_str()) != app.me.as_deref()
        {
            app.actions
                .push(Action::ShowDialog(Dialog::ChatInfo(member)));
        }
        ui.add_space(6.0);
    }
    if !chat.is_group() && !chat.is_channel() && !app.our_ids().contains(&id) {
        let groups = groups_in_common(app, id);
        if !groups.is_empty() {
            common_groups(
                app,
                ui,
                id,
                &groups,
                (content_cap
                    - (ui.cursor().top() - content_top)
                    - footer_height
                    - muted_height
                    - 28.0)
                    .clamp(0.0, 30.0 * 6.0),
            );
        }
    }
    if let Some(until) = chat.muted_until {
        theme::text(
            ui,
            if until == 0 {
                "Muted".to_owned()
            } else {
                format!("Muted until {}", crate::util::chat_stamp(app.locale, until))
            },
            theme::regular(12.5),
            palette.secondary,
        );
    }
    ui.add_space(4.0);
    // Center the available actions below the picture.
    let spacing = ui.spacing().item_spacing.x;
    let available = ui.available_width();
    let mut fired: Option<Vec<Action>> = None;
    let mut start = 0;
    while start < buttons.len() {
        // Fit and center as many buttons as each row allows.
        let mut end = start;
        let mut total = 0.0;
        while end < buttons.len() {
            let width = theme::soft_button_width(ui, buttons[end].1, true);
            let grown = if end == start {
                width
            } else {
                total + spacing + width
            };
            if end > start && grown > available {
                break;
            }
            total = grown;
            end += 1;
        }
        ui.horizontal(|ui| {
            ui.add_space((available - total).max(0.0) / 2.0);
            for (icon, label, actions) in &buttons[start..end] {
                if theme::soft_button(ui, &palette, Some(*icon), label, false).clicked() {
                    fired = Some(actions.clone());
                }
            }
        });
        start = end;
    }
    if let Some(actions) = fired {
        app.actions.extend(actions);
    }
}

/// Where the pencil that renames a group was drawn, for interaction tests.
pub fn group_name_button_id() -> egui::Id {
    egui::Id::new("group-name-edit")
}

/// The disappearing-message timer line, centred under a chat's photo with the
/// same timer icon as the chat list badge, and what it drew.
///
/// The row is measured and centred by hand: a nested centred container claims
/// the column's whole height in egui. The text is cut to what is left beside
/// the icon, so a long translation cannot widen the dialog, and the horizontal
/// item spacing is cleared because egui adds it on top of `gap`, which would
/// otherwise make the row wider than the budget it was measured against.
fn disappearing_timer_row(ui: &mut egui::Ui, palette: &theme::Palette, text: &str) -> TimerRow {
    const ICON: f32 = 12.0;
    const GAP: f32 = 5.0;
    let font = theme::regular(12.5);
    let line = super::widgets::line(
        ui,
        text,
        font,
        palette.secondary,
        (ui.available_width() - ICON - GAP).max(0.0),
        1,
    );
    let height = line.size().y;
    let mut drawn = TimerRow {
        text: text.to_owned(),
        rect: Rect::NOTHING,
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(((ui.available_width() - ICON - GAP - line.size().x) / 2.0).max(0.0));
        let (slot, _) = ui.allocate_exact_size(vec2(ICON, height), Sense::hover());
        let icon = Rect::from_center_size(slot.center(), vec2(ICON, ICON));
        theme::paint_icon(ui, Icon::Timer, icon, ICON, palette.secondary);
        ui.add_space(GAP);
        let (slot, _) = ui.allocate_exact_size(line.size(), Sense::hover());
        line.paint(ui, slot.min, palette.secondary);
        drawn.rect = icon.union(slot);
    });
    drawn
}

/// Where the disappearing-message timer row was drawn, for tests: what it
/// said and where it landed, and nothing at all when no row was drawn.
pub fn disappearing_timer_id() -> egui::Id {
    egui::Id::new("disappearing-timer")
}

/// The timer row as drawn, for tests.
#[derive(Clone, Debug)]
pub struct TimerRow {
    pub text: String,
    pub rect: egui::Rect,
}

/// Where the group photo that opens its menu was drawn, for interaction tests.
pub fn group_photo_id() -> egui::Id {
    egui::Id::new("group-photo")
}

/// The group's big photo, which opens a menu to change or remove it.
fn group_photo(
    app: &App,
    ui: &mut egui::Ui,
    name: &str,
    id: &str,
    size: f32,
    picture: Option<&std::path::Path>,
) -> Option<Action> {
    let palette = app.palette;
    let label = crate::i18n::gettext(app.locale, "Change group photo");
    let response = super::widgets::clickable_avatar(ui, &palette, name, id, size, picture, &label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label.as_ref());
    ui.ctx()
        .data_mut(|data| data.insert_temp(group_photo_id(), response.rect));
    let change = crate::i18n::gettext(app.locale, "Change photo");
    let remove = crate::i18n::gettext(app.locale, "Remove photo");
    let width = super::widgets::menu_width(ui, &[change.as_ref(), remove.as_ref()], true);
    let mut chosen = None;
    egui::Popup::menu(&response)
        .width(width)
        .frame(super::widgets::menu_frame(&palette))
        .show(|ui| {
            if super::widgets::menu_item(ui, &palette, Some(Icon::Image), &change) {
                chosen = Some(Action::PickGroupPicture(id.to_owned()));
                ui.close();
            }
            // Only a photo that is there can be removed.
            if picture.is_some()
                && super::widgets::menu_item(ui, &palette, Some(Icon::Trash), &remove)
            {
                chosen = Some(Action::RemoveGroupPicture(id.to_owned()));
                ui.close();
            }
        });
    chosen
}

/// The group name being typed. Returns `Some(true)` when Enter or the check
/// submits it, `Some(false)` when the cross cancels it.
fn group_name_width(available: f32, buttons: f32) -> f32 {
    (available - buttons).clamp(21.0, 240.0)
}

#[test]
fn group_name_edit_width_stays_positive_in_narrow_dialogs() {
    for available in [0.0, 20.0, 70.0, 100.0, 400.0] {
        let width = group_name_width(available, 76.0);
        assert!((21.0..=240.0).contains(&width));
        assert!(width - 20.0 > 0.0);
    }
}

fn group_name_field(app: &App, ui: &mut egui::Ui, draft: &mut String) -> Option<bool> {
    let palette = app.palette;
    let mut outcome = None;
    ui.horizontal(|ui| {
        let buttons = 2.0 * (18.0 + 12.0) + 2.0 * ui.spacing().item_spacing.x;
        let width = group_name_width(ui.available_width(), buttons);
        ui.add_space(((ui.available_width() - width - buttons) / 2.0).max(0.0));
        let format = egui::TextFormat::simple(theme::semibold(15.0), palette.text);
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
            crate::bidi::layout_field(ui, text.as_str(), &format, wrap)
        };
        let align = if crate::bidi::base_rtl(draft) {
            Align::RIGHT
        } else {
            Align::LEFT
        };
        let hint = crate::i18n::gettext(app.locale, "Group name");
        let field = Frame::new()
            .fill(palette.surface)
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(draft)
                        .id(group_name_field_id())
                        .hint_text(
                            egui::RichText::new(hint.as_ref())
                                .color(palette.dim)
                                .font(theme::semibold(15.0)),
                        )
                        .font(theme::semibold(15.0))
                        .text_color(palette.text)
                        .frame(Frame::NONE)
                        // WhatsApp refuses longer names.
                        .char_limit(crate::model::GROUP_NAME_LIMIT)
                        .desired_width(width - 20.0)
                        .horizontal_align(align)
                        .layouter(&mut layouter),
                )
            });
        theme::focus_outline(
            ui,
            field.inner.id,
            field.response.rect,
            f32::from(theme::RADIUS),
        );
        // Read before focus is requested again below: egui answers
        // `lost_focus` from the current focus, not from this frame's input.
        if field.inner.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            outcome = Some(true);
        } else if ui.memory(|memory| memory.focused().is_none()) {
            field.inner.request_focus();
        }
        if theme::icon_button(
            ui,
            Icon::Check,
            18.0,
            palette.secondary,
            palette.accent,
            &crate::i18n::gettext(app.locale, "Save name (Enter)"),
        )
        .clicked()
        {
            outcome = Some(true);
        }
        if theme::icon_button(
            ui,
            Icon::X,
            18.0,
            palette.secondary,
            palette.text,
            &crate::i18n::gettext(app.locale, "Cancel (Escape)"),
        )
        .clicked()
        {
            outcome = Some(false);
        }
    });
    outcome
}

/// The group name editor's text field.
pub fn group_name_field_id() -> egui::Id {
    egui::Id::new("group-name-field")
}

pub fn group_description_field_id() -> egui::Id {
    egui::Id::new("group-description-field")
}

/// The description's editor: `Some(true)` to save and `Some(false)` to cancel.
/// Enter starts a new line, as a description may have several.
fn group_description_field(app: &App, ui: &mut egui::Ui, draft: &mut String) -> Option<bool> {
    let palette = app.palette;
    let hint = crate::i18n::gettext(app.locale, "Group description");
    let field = Frame::new()
        .fill(palette.surface)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(draft)
                    .id(group_description_field_id())
                    .hint_text(
                        egui::RichText::new(hint.as_ref())
                            .color(palette.dim)
                            .font(theme::regular(13.5)),
                    )
                    .font(theme::regular(13.5))
                    .text_color(palette.text)
                    .frame(Frame::NONE)
                    .char_limit(crate::model::GROUP_DESCRIPTION_LIMIT)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            )
        });
    theme::focus_outline(
        ui,
        field.inner.id,
        field.response.rect,
        f32::from(theme::RADIUS),
    );
    if ui.memory(|memory| memory.focused().is_none()) {
        field.inner.request_focus();
    }
    let mut outcome = None;
    ui.horizontal(|ui| {
        if theme::icon_button(
            ui,
            Icon::Check,
            18.0,
            palette.secondary,
            palette.accent,
            &crate::i18n::gettext(app.locale, "Save description"),
        )
        .clicked()
        {
            outcome = Some(true);
        }
        if theme::icon_button(
            ui,
            Icon::X,
            18.0,
            palette.secondary,
            palette.text,
            &crate::i18n::gettext(app.locale, "Cancel"),
        )
        .clicked()
        {
            outcome = Some(false);
        }
    });
    outcome
}

/// A filled button for a destructive action.
pub(super) fn danger_button(ui: &mut egui::Ui, app: &mut App, label: &str) -> bool {
    let palette = app.palette;
    let galley = ui.painter().layout(
        label.to_owned(),
        theme::semibold(13.0),
        egui::Color32::WHITE,
        (ui.max_rect().width() - 36.0).max(1.0),
    );
    let size = galley.size() + egui::vec2(36.0, 16.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    // Reachable and announced like every other button: the keyboard walks to
    // it and AccessKit reads its label.
    theme::reveal_focus(&response);
    theme::focus_outline(ui, response.id, rect, rect.height() / 2.0);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() {
            palette.danger.gamma_multiply(0.85)
        } else {
            palette.danger
        };
        ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
        ui.painter().galley(
            rect.center() - galley.size() / 2.0,
            galley,
            egui::Color32::WHITE,
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// A confirmation for a destructive or sensitive action: the question, its
/// consequences (the first paragraph in the text colour, any after it as a smaller
/// note), then Cancel and a red button that queues `actions` and closes the
/// dialog. Callers pass translated text. Enter is deliberately not bound: a
/// stray keypress must not destroy anything.
pub(super) fn confirm_destructive<const N: usize>(
    app: &mut App,
    ui: &mut egui::Ui,
    heading: &str,
    paragraphs: &[&str],
    button: &str,
    actions: [Action; N],
) {
    let palette = app.palette;
    title(ui, app, heading);
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let (font, color) = if index == 0 {
            (theme::regular(13.5), palette.text)
        } else {
            (theme::regular(13.0), palette.secondary)
        };
        theme::paragraph(ui, *paragraph, font, color);
    }
    ui.add_space(10.0);
    let cancel = crate::i18n::gettext(app.locale, "Cancel");
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Cancel comes first and takes focus on open so Enter closes the
            // dialog rather than firing a destructive action.
            let cancel_response = theme::pill_button(ui, &palette, &cancel, false);
            if ui.memory(|memory| memory.focused().is_none()) {
                cancel_response.request_focus();
            }
            if cancel_response.clicked() {
                app.actions.push(Action::CloseDialog);
            }
            let enabled = !matches!(app.dialog, Some(Dialog::ConfirmBlock { .. }))
                || (app.is_connected() && app.blocklist.editable());
            if ui
                .add_enabled_ui(enabled, |ui| danger_button(ui, app, button))
                .inner
            {
                app.actions.extend(actions);
                app.actions.push(Action::CloseDialog);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn chat_info_docks_only_when_the_conversation_has_room_and_is_accessible() {
        let root = std::env::temp_dir().join(format!("zapfast-docked-info-{}", std::process::id()));
        let (mut app, _) = crate::app::App::headless(
            crate::paths::AppDirs::under(&root),
            crate::settings::Settings::default(),
        );
        let id = "synthetic-info@s.whatsapp.net".to_owned();
        app.chats
            .push(crate::model::Chat::new(id.clone(), "Synthetic info".into()));
        app.dialog = Some(crate::model::Dialog::ChatInfo(id));
        let ctx = egui::Context::default();
        for (width, expected) in [(800.0, false), (1400.0, true)] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 900.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    assert_eq!(super::uses_side_panel(&app, ui.ctx()), expected);
                },
            );
            output.textures_delta.clear();
        }
        app.chats[0].locked = true;
        assert!(!super::uses_side_panel(&app, &ctx));
        app.chats[0].locked = false;
        app.page = crate::model::Page::Settings;
        assert!(!super::uses_side_panel(&app, &ctx));
    }

    #[test]
    fn chinese_delete_body_is_neutral_for_one_or_multiple_selected_messages() {
        for count in [1, 2] {
            let body =
                super::deletion_body(crate::i18n::Locale::ChineseSimplified, false, Some(count));
            assert!(body.contains("手机和关联设备"), "{body}");
            assert!(body.contains("所选消息"), "{body}");
            assert!(!body.contains("这些消息"), "{body}");
        }
    }
    use crate::model::{Chat, ChatKind};
    use crate::theme;

    /// The timer line stays inside the chat info dialog's own width whatever it
    /// has to say: a label longer than the dialog is cut, not laid out wider,
    /// and a short one is centred on it.
    #[test]
    fn the_timer_row_fits_the_dialog_however_long_its_label() {
        let width = 360.0_f32;
        for label in [
            "Disappearing messages: 24 hours",
            "Disappearing messages: 90 days",
            &"Disappearing messages: a translation far longer than any chat info dialog can be "
                .repeat(4),
        ] {
            let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 400.0));
            let ctx = egui::Context::default();
            let slot = std::cell::RefCell::new(None);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| {
                    let mut row_ui = egui::Ui::new(
                        ui.ctx().clone(),
                        egui::Id::new("timer-row-test"),
                        egui::UiBuilder::new().max_rect(bounds),
                    );
                    *slot.borrow_mut() = Some(super::disappearing_timer_row(
                        &mut row_ui,
                        &theme::Palette::dark(),
                        label,
                    ));
                },
            );
            // Headless tests must apply font-atlas updates themselves.
            output.textures_delta.clear();
            let drawn = slot.into_inner().expect("a drawn row");
            assert!(
                drawn.rect.left() >= bounds.left() - 0.5,
                "{label:?}: {} starts left of the dialog",
                drawn.rect.left()
            );
            assert!(
                drawn.rect.right() <= bounds.right() + 0.5,
                "{label:?}: {} runs past the dialog",
                drawn.rect.right()
            );
            assert!(
                (drawn.rect.center().x - bounds.center().x).abs() < 1.0,
                "{label:?}: off centre by {}",
                drawn.rect.center().x - bounds.center().x
            );
        }
    }

    #[test]
    fn locked_chats_are_not_forward_destinations() {
        let mut chat = Chat::new("1@s.whatsapp.net".into(), "Ada".into());
        chat.locked = true;

        assert!(!super::forwardable(&chat));

        chat.locked = false;
        assert!(super::forwardable(&chat));

        chat.kind = ChatKind::Broadcast;
        assert!(!super::forwardable(&chat));
    }
}

#[cfg(test)]
mod deletion_count_tests {
    #[test]
    fn confirmation_counts_include_a_single_selected_message() {
        assert_eq!(
            super::selected_message_count(crate::i18n::Locale::English, 1),
            "1 selected message"
        );
        assert_eq!(
            super::selected_message_count(crate::i18n::Locale::English, 2),
            "2 selected messages"
        );
        for (count, expected) in [
            (1, "1 сообщение выбрано"),
            (2, "2 сообщения выбрано"),
            (5, "5 сообщений выбрано"),
        ] {
            assert_eq!(
                super::selected_message_count(crate::i18n::Locale::Russian, count),
                expected
            );
        }
    }
}

#[cfg(test)]
mod reaction_result_tests {
    use super::*;

    fn text(shape: &egui::Shape, output: &mut String) {
        match shape {
            egui::Shape::Text(shape) => output.push_str(&shape.galley.job.text),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    text(shape, output);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn results_preserve_reactors_and_hide_names_when_private_or_locked() {
        let directory = tempfile::tempdir().unwrap();
        let (mut app, _) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let chat = "fixture@s.whatsapp.net";
        app.chats
            .push(crate::model::Chat::new(chat.into(), "Synthetic".into()));
        let mut message = crate::archive::tests::message(chat, "message", 100, false);
        let reactions = vec![
            crate::model::Reaction {
                sender: "actor-one".into(),
                from_me: false,
                emoji: "👍".into(),
            },
            crate::model::Reaction {
                sender: "actor-two".into(),
                from_me: false,
                emoji: "👍".into(),
            },
            crate::model::Reaction {
                sender: "me".into(),
                from_me: true,
                emoji: "❤️".into(),
            },
        ];
        message.reactions = reactions.clone();
        app.conversations.insert(
            chat.into(),
            crate::app::Conversation {
                messages: vec![message],
                ..Default::default()
            },
        );
        for (id, name) in [
            ("actor-one", "First reactor"),
            ("actor-two", "Second reactor"),
        ] {
            app.contacts.insert(crate::model::Contact {
                id: id.into(),
                full_name: Some(name.into()),
                ..Default::default()
            });
        }
        let ctx = egui::Context::default();
        app.attach(&ctx);
        let render = |app: &mut App| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(360.0, 500.0))),
                    ..Default::default()
                },
                |ui| reaction_results(app, ui, chat, "message"),
            );
            frame.textures_delta.clear();
            let mut output = String::new();
            for shape in frame.shapes {
                text(&shape.shape, &mut output);
            }
            output
        };
        let ordinary = render(&mut app);
        assert!(
            ordinary.contains("First reactor") && ordinary.contains("Second reactor"),
            "{ordinary}"
        );
        app.settings.screen_privacy.enabled = true;
        app.settings.screen_privacy.blur_names = true;
        let private = render(&mut app);
        assert!(!private.contains("First reactor") && !private.contains("Second reactor"));
        app.chats[0].locked = true;
        let locked = render(&mut app);
        assert!(!locked.contains("First reactor") && !locked.contains("Second reactor"));
        assert_eq!(
            app.conversations[chat]
                .message("message")
                .unwrap()
                .reactions,
            reactions
        );
        assert!(
            app.actions.is_empty(),
            "opening results must not send reactions"
        );
    }

    #[test]
    fn groups_in_common_are_the_groups_we_still_share_by_name() {
        use crate::model::Chat;
        let directory = tempfile::tempdir().unwrap();
        let (mut app, _events) = App::headless(
            crate::paths::AppDirs::under(directory.path()),
            crate::settings::Settings::default(),
        );
        let me = "15550001111@s.whatsapp.net";
        app.me = Some(me.to_owned());
        let ada = "1@s.whatsapp.net";
        let group = |id: &str, name: &str, members: &[&str]| {
            let mut chat = Chat::new(id.into(), name.into());
            chat.group_subject_known = true;
            chat.participants = members.iter().map(|member| (*member).to_owned()).collect();
            chat
        };
        let mut left = group("3@g.us", "Left", &[ada, me]);
        left.left = true;
        let mut locked = group("4@g.us", "Locked", &[ada, me]);
        locked.locked = true;
        app.chats = vec![
            group("1@g.us", "Zeta", &[ada, "2@s.whatsapp.net", me]),
            group("2@g.us", "alpha", &[ada, me]),
            group("5@g.us", "Without Ada", &["2@s.whatsapp.net", me]),
            // A member list without us: Ada is still in it, we are not.
            group("6@g.us", "Removed", &[ada]),
            left,
            locked,
            Chat::new(ada.into(), "Ada".into()),
        ];
        let names: Vec<String> = super::groups_in_common(&app, ada)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert_eq!(names, ["alpha", "Zeta"]);
        assert!(super::groups_in_common(&app, "9@s.whatsapp.net").is_empty());
    }
}

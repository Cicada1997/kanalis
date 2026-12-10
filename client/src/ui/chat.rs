pub use super::create_channel_modal::CreateChannelModal;

use crate::state::State;
use crate::ui::Message;
use crate::state::{ ChatMessage, ImageState };


use iced::widget::{ hover, button, text, text_input, column, row, scrollable, Row, container, image };
use iced::{ Length, Element, Color, Alignment };

#[must_use]
pub fn server_view(state: &State) -> Element<'_, Message> {
    row![
        super::channel_bar::render(state),
        column![
            chat_history(state),
            chat_input(state),
        ].width(Length::FillPortion(1)).spacing(20),
        super::member_bar::render(state),
    ]
    .spacing(20)
    .into()
}

fn message<'a>(state: &'a State, message: &'a ChatMessage) -> Element<'a, Message> {
    // Bilderna
    let images: Vec<Element<'a, Message>> = crate::state::IMAGE_TAG
        .captures_iter(&message.content)
        .filter_map(|caps| caps.get(1))
        .map(|m| match state.image_cache.get(m.as_str()) {
            Some(ImageState::Loaded(handle)) => image(handle.clone())
                .width(Length::Fixed(200.0))
                .border_radius(8)
                .into(),
            Some(ImageState::Failed) => text(format!("⚠ Could not load image: {}", m.as_str()))
                .size(13)
                .color(Color::from_rgb(0.8, 0.4, 0.4))
                .into(),
            Some(ImageState::Loading) | None => image("assets/loading_image.png")
                .width(Length::Fixed(20.0))
                .border_radius(8)
                .into(),
        })
        .collect();

    let clean_text = crate::state::IMAGE_TAG
        .replace_all(&message.content, "")
        .trim()
        .to_string();

    let timestamp = message.timestamp
        // .and_local_timezone(tz)
        // .unwrap()
        .format("%Y.%m.%d kl %H")
        .to_string();

    let title = text(&message.user.name)
        .size(15)
        .color(Color::from_rgb(0.5, 0.5, 1.0));

    let time = text(timestamp)
        .size(12)
        .color(Color::from_rgb(0.55, 0.55, 0.55));

    let header = row![
        title,
        time,
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut body = column![header]
        .width(Length::Fill)
        .spacing(4);

    if !clean_text.is_empty() {
        body = body.push(text(clean_text).size(15));
    }

    if !images.is_empty() {
        body = body.push(Row::with_children(images).spacing(8));
    }

    match state.user {
        Some(ref user) if user.username == message.user.name => {
            let btn = button(text("🗑️"))
                .on_press(Message::RemoveMessage { id: message.id as usize });
            let delete = container(btn)
                .width(Length::Fill)
                .align_x(Alignment::End);

            let body = hover(body, delete);
            container(body)
                .padding([8, 12])
                .width(Length::Fill)
                .into()

        }

        _ => {
            container(body)
                .padding([8, 12])
                .width(Length::Fill)
                .into()
        }
    }
}

fn chat_history(state: &State) -> Element<'_, Message> {
    let mut history = column![].spacing(10);

    if let Some(messages) = state.messages.get(state.current_channel) {
        history = messages
            .iter()
            .map(|m| message(state, m))
            .collect();
    }

    scrollable(history.width(Length::FillPortion(1)))
        .height(Length::Fill)
        .auto_scroll(true)
        .anchor_bottom()
        .into()
}

pub const CHAT_FIELD_ID: &'static str = "chat_field";
fn chat_input(state: &State) -> Element<'_, Message> {
    text_input("Skriv något till n00bsen...", &state.current_message)
        .id(CHAT_FIELD_ID)
        .on_input(Message::UpdateMessage)
        .on_submit(Message::SendMessage)
        .into()
}


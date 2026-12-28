// SPDX-License-Identifier: GPL-3.0

mod app;
mod cube;
mod i18n;
mod migrate_v1_to_v2;
mod records;
mod timer;

const DSEG7_FONT: &[u8] = include_bytes!("../resources/fonts/DSEG7-Classic/DSEG7Classic-Bold.ttf");

fn main() -> cosmic::iced::Result {
    let requested_languages = i18n_embed::DesktopLanguageRequester::requested_languages();
    i18n::init(&requested_languages);

    cosmic::iced::advanced::graphics::text::font_system()
        .write()
        .unwrap()
        .load_font(std::borrow::Cow::Borrowed(DSEG7_FONT));

    let settings = cosmic::app::Settings::default()
        .size(cosmic::iced::Size::new(1000.0, 680.0))
        .size_limits(
            cosmic::iced::Limits::NONE
                .min_width(360.0)
                .min_height(180.0),
        );

    cosmic::app::run::<app::AppModel>(settings, ())
}

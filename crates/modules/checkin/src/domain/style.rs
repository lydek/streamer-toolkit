//! The stamp card's look: built-in presets, colors, images, layout, texts with variables and the entry animation.

pub(crate) use toolkit_core::image::ImageFormat;
use toolkit_core::image::is_uuid;
use toolkit_core::settings::CardStyle;
use toolkit_core::template_vars as var;

/// The longest title or description, after trimming.
pub(crate) const TEXT_MAX: usize = 100;
/// The most slots per row.
pub(crate) const PER_ROW_MAX: u32 = 20;
const PRESETS: [&str; 2] = ["simple", "journal"];
const ANIMATIONS: [&str; 4] = ["fade", "slide", "pop", "none"];

/// The animation pack a `pack:<id>` preset names; `None` for a built-in preset.
pub(crate) fn pack_of(preset: &str) -> Option<&str> {
    preset.strip_prefix("pack:").filter(|id| is_uuid(id))
}

fn color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// The style trimmed and checked: a known preset and animation, `#RRGGBB` colors, 1 to [`PER_ROW_MAX`] per row,
/// texts of at most [`TEXT_MAX`] characters, and image names the toolkit gave.
pub(crate) fn checked(mut s: CardStyle) -> Option<CardStyle> {
    s.title = s.title.trim().to_owned();
    s.description = s.description.trim().to_owned();
    let short = |t: &str| t.chars().count() <= TEXT_MAX;
    let image = |i: &Option<String>| {
        i.as_deref()
            .is_none_or(|n| ImageFormat::of_file(n).is_some())
    };
    ((PRESETS.contains(&s.preset.as_str()) || pack_of(&s.preset).is_some())
        && ANIMATIONS.contains(&s.animation.as_str())
        && color(&s.background_color)
        && color(&s.stamp_color)
        && (1..=PER_ROW_MAX).contains(&s.per_row)
        && short(&s.title)
        && short(&s.description)
        && image(&s.background_image)
        && image(&s.stamp_image))
    .then_some(s)
}

/// `text` with `#觀眾#`, `#章數#`, `#次數#` and `#格數#` filled in. The result is raw text: the overlay shows it as
/// text, never as HTML.
pub(crate) fn fill(text: &str, viewer: &str, stamps: u32, total: u64, slots: u32) -> String {
    text.replace(&var::hashed(var::STAMPS), &stamps.to_string())
        .replace(&var::hashed(var::TOTAL), &total.to_string())
        .replace(&var::hashed(var::SLOTS), &slots.to_string())
        // Last, so a viewer name holding a variable is never filled in.
        .replace(&var::hashed(var::VIEWER), viewer)
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0190a1b2-0000-7000-8000-000000000001";

    #[test]
    fn styles_are_checked() {
        assert!(checked(CardStyle::default()).is_some());
        let bad = |f: fn(&mut CardStyle)| {
            let mut s = CardStyle::default();
            f(&mut s);
            checked(s).is_none()
        };
        assert!(bad(|s| s.preset = "fancy".into()));
        assert!(bad(|s| s.preset = "pack:../x".into()));
        assert!(bad(|s| s.animation = "spin".into()));
        assert!(bad(|s| s.background_color = "red".into()));
        assert!(bad(|s| s.stamp_color = "#12345".into()));
        assert!(bad(|s| s.per_row = 0));
        assert!(bad(|s| s.per_row = PER_ROW_MAX + 1));
        assert!(bad(|s| s.title = "字".repeat(TEXT_MAX + 1)));
        assert!(bad(|s| s.background_image = Some("../x.png".into())));
        let ok = CardStyle {
            stamp_image: Some(format!("{UUID}.webp")),
            preset: format!("pack:{UUID}"),
            ..CardStyle::default()
        };
        assert!(checked(ok).is_some());
    }

    #[test]
    fn variables_are_filled_but_never_from_the_viewer_name() {
        assert_eq!(
            fill("#觀眾# #章數#/#格數# 累計 #次數#", "Ann", 3, 13, 10),
            "Ann 3/10 累計 13"
        );
        assert_eq!(fill("#觀眾#", "#次數#", 1, 9, 10), "#次數#");
        assert_eq!(fill("#觀眾#", "<b>Ann</b>", 1, 1, 10), "<b>Ann</b>");
    }
}

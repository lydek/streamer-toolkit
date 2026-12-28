//! The input limits the Host enforces, written to `apps/web/src/api/limits.json` by `pnpm api:gen` so the admin
//! and console pages take them from here instead of keeping their own copies. CI regenerates the file and
//! fails on a difference.

use serde_json::{Value, json};
use toolkit_core::audio::LABEL_MAX;
use toolkit_core::twitch::{
    MAX_CHAT_MESSAGE_LEN, MAX_COMMAND_NAME_LEN, MAX_LOGIN_LEN, MAX_REWARD_TITLE_LEN,
};

use crate::admin::{polls, rewards, simulate, stream_info};
use crate::mic_avatar::{self, detect::MAX_AFK_MINUTES};
use crate::{
    card_packs, chat_display, chat_dock, chat_window, console, credits, image_sizes, modes, obs,
    rehearsal, text_size,
};

/// Grouped by feature, in camelCase like the API.
pub fn limits() -> Value {
    json!({
        "chat": {
            "messageMax": MAX_CHAT_MESSAGE_LEN,
            "commandNameMax": MAX_COMMAND_NAME_LEN,
        },
        "twitch": { "loginMax": MAX_LOGIN_LEN },
        "ports": { "min": crate::PORT_MIN, "max": u16::MAX },
        "simulate": {
            "nameMax": simulate::SIMULATED_NAME_MAX,
            "giftMax": simulate::SIMULATED_GIFT_MAX,
            "amountMax": simulate::SIMULATED_AMOUNT_MAX,
        },
        "polls": {
            "titleMax": polls::TITLE_MAX_CHARS,
            "predictionTitleMax": polls::PREDICTION_TITLE_MAX_CHARS,
            "choiceMax": polls::CHOICE_MAX_CHARS,
            "choicesMin": polls::CHOICES.start(),
            "choicesMax": polls::CHOICES.end(),
            "outcomesMin": polls::OUTCOMES.start(),
            "outcomesMax": polls::OUTCOMES.end(),
        },
        "streamInfo": {
            "titleMax": stream_info::TITLE_MAX_CHARS,
            "tagsMax": stream_info::TAGS_MAX,
            "tagMax": stream_info::TAG_MAX_CHARS,
        },
        "rewards": {
            "maxRewards": rewards::MAX_REWARDS,
            "titleMax": MAX_REWARD_TITLE_LEN,
            "promptMax": rewards::PROMPT_MAX_CHARS,
            "countMax": rewards::COUNT_MAX,
        },
        "raids": {
            "excludeDaysMax": ::raids::EXCLUDE_DAYS_MAX,
        },
        "avatar": {
            "nameMax": ::avatar::MAX_NAME,
            "stepsMax": ::avatar::MAX_STEPS,
            "countMax": ::avatar::MAX_COUNT,
            "secondsMax": ::avatar::MAX_SECONDS,
            "throwsPerSecondMax": ::avatar::MAX_THROWS_PER_SECOND,
            "sendsPerSecondMax": ::avatar::MAX_SENDS_PER_SECOND,
            "totalMax": ::avatar::MAX_TOTAL,
            "damageMax": ::avatar::MAX_DAMAGE,
            "itemMax": ::avatar::MAX_ITEM,
        },
        "micAvatar": {
            "imageMaxBytes": mic_avatar::MAX_BYTES,
            "nameMax": mic_avatar::MAX_NAME_CHARS,
            "afkMinutesMax": MAX_AFK_MINUTES,
        },
        "checkin": {
            "cardImageMaxBytes": ::checkin::IMAGE_MAX_BYTES,
            "cardPackMaxBytes": card_packs::MAX_ZIP_BYTES,
            "importMaxBytes": ::checkin::IMPORT_MAX_BYTES,
            "firstDay": ::checkin::FIRST_DAY.to_string(),
            "cardSlotsMax": ::checkin::CARD_SLOTS_MAX,
            "cardTextMax": ::checkin::CARD_TEXT_MAX,
            "cardPerRowMax": ::checkin::CARD_PER_ROW_MAX,
            "deductReasonMax": ::checkin::DEDUCT_REASON_MAX,
        },
        "songs": {
            "titleMax": ::songs::TITLE_MAX_CHARS,
            "artistMax": ::songs::ARTIST_MAX_CHARS,
            "categoryMax": ::songs::CATEGORY_MAX_CHARS,
            "importMaxBytes": ::songs::IMPORT_MAX_BYTES,
            "perViewerMax": ::songs::PER_VIEWER_MAX,
            "daysMax": ::songs::SAME_SONG_DAYS_MAX,
            "keyShiftMax": ::songs::KEY_SHIFT_MAX,
            "sungShown": ::songs::SUNG_SHOWN,
        },
        "clips": {
            "bufferMax": ::clips::BUFFER_MAX,
            "secondsMin": ::clips::CLIP_SECONDS.start(),
            "secondsMax": ::clips::CLIP_SECONDS.end(),
            "daysMin": ::clips::CLIP_DAYS.start(),
            "daysMax": ::clips::CLIP_DAYS.end(),
        },
        "chatFilter": {
            "repeatsSecondsMin": ::chat_filter::REPEATS_SECONDS.start(),
            "repeatsSecondsMax": ::chat_filter::REPEATS_SECONDS.end(),
            "repeatsTimesMin": ::chat_filter::REPEATS_TIMES.start(),
            "repeatsTimesMax": ::chat_filter::REPEATS_TIMES.end(),
            "emotesCountMin": ::chat_filter::EMOTES_COUNT.start(),
            "emotesCountMax": ::chat_filter::EMOTES_COUNT.end(),
            "capsCountMin": ::chat_filter::CAPS_COUNT.start(),
            "capsCountMax": ::chat_filter::CAPS_COUNT.end(),
            "charsCountMin": ::chat_filter::CHARS_COUNT.start(),
            "charsCountMax": ::chat_filter::CHARS_COUNT.end(),
            "termMaxChars": ::chat_filter::TERM_MAX_CHARS,
            "timeoutMaxSeconds": ::chat_filter::TIMEOUT_MAX_SECONDS,
        },
        "names": { "labelMax": LABEL_MAX },
        "music": { "maxBytes": ::bgm::MAX_BYTES },
        "sound": {
            "maxBytes": ::sound::MAX_BYTES,
            "comboStepsMax": ::sound::COMBO_STEPS_MAX,
            "comboPointsMax": ::sound::COMBO_POINTS_MAX,
            "comboLengthMaxMs": ::sound::COMBO_LENGTH_MAX_MS,
            "comboUnmeasuredMs": ::sound::COMBO_UNMEASURED_MS,
            "comboRepeatMax": ::sound::COMBO_REPEAT_MAX,
            "comboGapMaxMs": ::sound::COMBO_GAP_MAX_MS,
            "comboWaitMaxMs": ::sound::COMBO_WAIT_MAX_MS,
        },
        "media": {
            "maxBytes": ::overlays::MEDIA_MAX_BYTES,
            "gifMs": ::overlays::MEDIA_GIF_MS,
            "durationMaxMs": ::overlays::MEDIA_DURATION_MAX_MS,
        },
        "breakCard": {
            "textMax": ::overlays::BREAK_TEXT_MAX,
            "minutesMax": ::overlays::BREAK_MINUTES_MAX,
        },
        "warnings": { "micSecondsMax": ::overlays::WARNING_MIC_SECONDS_MAX },
        "appearance": {
            "textSizeMin": ::overlays::TEXT_SIZE.start(),
            "textSizeMax": ::overlays::TEXT_SIZE.end(),
            "textSizeStep": ::overlays::TEXT_SIZE_STEP,
        },
        "marathon": {
            "minutesMax": ::counter::MARATHON_MINUTES_MAX,
            "hoursMax": ::counter::MARATHON_HOURS_MAX,
        },
        "alerts": { "seconds": ::alerts::DISPLAY_SECONDS },
        "modes": {
            "maxModes": modes::MAX_MODES,
            "nameMax": modes::NAME_MAX,
            "minutesMax": ::overlays::BREAK_MINUTES_MAX,
            "volumeDbMin": obs::routes::VOLUME_DB.start(),
            "volumeDbMax": obs::routes::VOLUME_DB.end(),
        },
        "textSize": {
            "min": text_size::TEXT_SIZE.start(),
            "max": text_size::TEXT_SIZE.end(),
            "step": text_size::TEXT_SIZE_STEP,
        },
        "chatDisplay": {
            "textSizeMin": chat_display::TEXT_SIZE.start(),
            "textSizeMax": chat_display::TEXT_SIZE.end(),
            "textSizeStep": chat_display::TEXT_SIZE_STEP,
        },
        "chatDock": {
            "widthMin": chat_dock::WIDTHS.start(),
            "widthMax": chat_dock::WIDTHS.end(),
        },
        "chatWindow": {
            "opacityMin": chat_window::OPACITY.start(),
            "opacityMax": chat_window::OPACITY.end(),
            "zoomMin": chat_window::ZOOM.start(),
            "zoomMax": chat_window::ZOOM.end(),
            "zoomStep": chat_window::ZOOM_STEP,
        },
        "console": {
            "maxDevices": console::MAX_DEVICES,
            "codeDigits": console::CODE_DIGITS,
            "deviceNameMax": console::DEVICE_NAME_MAX,
        },
        "profiles": { "nameMax": toolkit_core::profiles::MAX_NAME },
        "retention": { "maxDays": toolkit_core::settings::RecordRetention::MAX_DAYS },
        "imageSizes": { "maxBytes": image_sizes::MAX_BYTES },
        "credits": { "backgroundMaxBytes": credits::backgrounds::MAX_BYTES },
        "rehearsal": { "scriptMaxBytes": rehearsal::MAX_SCRIPT_BYTES },
        "roles": { "groupNameMax": ::viewers::GROUP_NAME_MAX },
        "bot": {
            "commandsMax": ::bot::COMMANDS_MAX,
            "repliesMax": ::bot::REPLIES_MAX,
            "timersMax": ::bot::TIMERS_MAX,
            "timerNameMax": ::bot::TIMER_NAME_MAX_CHARS,
            "returnDaysMax": ::bot::RETURN_DAYS.end(),
        },
    })
}

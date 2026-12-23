// The input limits an error message names, by error code, so the text follows `limits.json` instead of repeating it.
// Shared by the admin window (`errorMessage`) and the console page (`errorText`); params from the Host win.
// The attribute lets the E2E tests, which Node loads directly, import this file too.
import limits from './api/limits.json' with { type: 'json' }

/** Whole megabytes, as the messages show a file size. */
export const mb = (bytes: number) => bytes / (1024 * 1024)

const { chat, twitch, ports } = limits

export const ERROR_LIMITS: Record<string, Record<string, number>> = {
  'profiles.invalid_name': { max: limits.profiles.nameMax },
  'clip.invalid_buffer': { max: limits.clips.bufferMax },
  'shoutout.invalid_settings': {
    secondsMin: limits.clips.secondsMin,
    secondsMax: limits.clips.secondsMax,
    daysMin: limits.clips.daysMin,
    daysMax: limits.clips.daysMax,
  },
  'media.too_large': { mb: mb(limits.media.maxBytes) },
  'media.invalid': { minutes: limits.media.durationMaxMs / 60000 },
  'credits.image_too_large': { mb: mb(limits.credits.backgroundMaxBytes) },
  'mic_avatar.invalid_name': { max: limits.micAvatar.nameMax },
  'mic_avatar.image_too_large': { mb: mb(limits.micAvatar.imageMaxBytes) },
  'image_sizes.too_large': { mb: mb(limits.imageSizes.maxBytes) },
  'card_pack.too_large': { mb: mb(limits.checkin.cardPackMaxBytes) },
  'overlays.invalid': { textMax: limits.breakCard.textMax, minutesMax: limits.breakCard.minutesMax },
  'activity.invalid_retention': { max: limits.retention.maxDays },
  'chat.send_invalid': { max: chat.messageMax },
  'viewers.invalid_group_name': { max: limits.roles.groupNameMax },
  'songs.invalid': {
    titleMax: limits.songs.titleMax,
    artistMax: limits.songs.artistMax,
    categoryMax: limits.songs.categoryMax,
    loginMax: twitch.loginMax,
  },
  'songs.invalid_rules': {
    perViewerMax: limits.songs.perViewerMax,
    daysMax: limits.songs.daysMax,
    loginMax: twitch.loginMax,
    messageMax: chat.messageMax,
  },
  'songs.invalid_key': { max: limits.songs.keyShiftMax },
  'songs.unreadable_file': { mb: mb(limits.songs.importMaxBytes) },
  'checkin.import_too_large': { mb: mb(limits.checkin.importMaxBytes) },
  'checkin.invalid_settings': { commandMax: chat.commandNameMax, slotsMax: limits.checkin.cardSlotsMax },
  'checkin.invalid_deduction': { max: limits.checkin.deductReasonMax },
  'checkin.invalid_style': { perRowMax: limits.checkin.cardPerRowMax, textMax: limits.checkin.cardTextMax },
  'checkin.image_too_large': { mb: mb(limits.checkin.cardImageMaxBytes) },
  'simulate.invalid_text': { max: chat.messageMax },
  'simulate.invalid_name': { max: limits.simulate.nameMax },
  'simulate.invalid_amount': { giftMax: limits.simulate.giftMax, amountMax: limits.simulate.amountMax },
  'stream_info.invalid': {
    titleMax: limits.streamInfo.titleMax,
    tagsMax: limits.streamInfo.tagsMax,
    tagMax: limits.streamInfo.tagMax,
  },
  'rewards.limit': { max: limits.rewards.maxRewards },
  'bot.invalid': { commandMax: chat.commandNameMax, messageMax: chat.messageMax, commandsMax: limits.bot.commandsMax },
  'bot.invalid_greetings': { messageMax: chat.messageMax, daysMax: limits.bot.returnDaysMax },
  'bot.invalid_timer': { nameMax: limits.bot.timerNameMax, messageMax: chat.messageMax, timersMax: limits.bot.timersMax },
  'polls.invalid': {
    titleMax: limits.polls.titleMax,
    choicesMin: limits.polls.choicesMin,
    choicesMax: limits.polls.choicesMax,
    choiceMax: limits.polls.choiceMax,
  },
  'raids.invalid': { loginMax: twitch.loginMax, messageMax: chat.messageMax },
  'predictions.invalid': {
    titleMax: limits.polls.predictionTitleMax,
    outcomesMin: limits.polls.outcomesMin,
    outcomesMax: limits.polls.outcomesMax,
    outcomeMax: limits.polls.choiceMax,
  },
  'obs.invalid_volume': { min: limits.modes.volumeDbMin, max: limits.modes.volumeDbMax },
  'port.invalid': { min: ports.min, max: ports.max },
  'sound.too_large': { mb: mb(limits.sound.maxBytes) },
  'sound.combo_too_many_steps': { max: limits.sound.comboStepsMax },
  'sound.combo_invalid_step': {
    repeatMax: limits.sound.comboRepeatMax,
    gapMaxMs: limits.sound.comboGapMaxMs,
    waitMaxMs: limits.sound.comboWaitMaxMs,
  },
  'sound.combo_too_many_points': { max: limits.sound.comboPointsMax },
  'sound.combo_too_long': { seconds: limits.sound.comboLengthMaxMs / 1000 },
  'counter.invalid': { max: chat.commandNameMax },
  'music.too_large': { mb: mb(limits.music.maxBytes) },
  'backup.image_too_large': { creditsMb: mb(limits.credits.backgroundMaxBytes), micMb: mb(limits.micAvatar.imageMaxBytes) },
  'console.port_invalid': { min: ports.min, max: ports.max },
  'console.port_in_use': { min: ports.min, max: ports.max },
  'console.devices_full': { max: limits.console.maxDevices },
  'modes.too_many': { max: limits.modes.maxModes },
  'modes.invalid_name': { max: limits.modes.nameMax },
  'modes.invalid_volume': { min: limits.modes.volumeDbMin, max: limits.modes.volumeDbMax },
  'modes.invalid_minutes': { max: limits.modes.minutesMax },
  'modes.invalid_message': { max: chat.messageMax },
  'rehearsal.too_large': { kb: limits.rehearsal.scriptMaxBytes / 1024 },
  'avatar.invalid': { nameMax: limits.avatar.nameMax, stepsMax: limits.avatar.stepsMax },
}

//! Fixed lines, spoken without the language model, in every language the
//! figure knows (`lines/*.json`).

use std::collections::BTreeMap;
use std::sync::{LazyLock, PoisonError, RwLock};

use super::Opinion;
use super::needs::Taste;
use super::presence::Greeting;
use super::speaker::Speaker;
use super::touch::TouchReaction;
use nudgeling_protocol::{BoardResult, Descent, HideState, Language};
use serde::Deserialize;
use serde_json::Value;

/// Declares [`Topic`] and the list of all.
macro_rules! topics {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        /// What a line is about.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Topic {
            $($(#[$doc])* $name,)*
        }

        impl Topic {
            /// All of them.
            pub const ALL: &'static [Self] = &[$(Self::$name),*];
        }
    };
}

topics! {
    /// Answers a greeting.
    Hello,
    /// Answers a farewell.
    Bye,
    /// Answers thanks.
    Welcome,
    /// Was praised.
    Praised,
    /// Was scolded.
    Scolded,
    /// How it is: fine.
    FeelHappy,
    /// How it is: calm.
    FeelCalm,
    /// How it is: tired.
    FeelSleepy,
    /// How it is: bored.
    FeelBored,
    /// How it is: in a bad mood.
    FeelGrumpy,
    /// How it is: hungry.
    FeelHungry,
    /// Today's `{day}` and `{month}`.
    Date,
    /// An alarm is set for `{when}`.
    TimerSet,
    /// There are no alarms.
    AlarmsNone,
    /// The `{list}` of alarms.
    AlarmsAre,
    /// All alarms are removed.
    AlarmsGone,
    /// An alarm could not be set.
    AlarmFailed,
    /// A pomodoro starts.
    PomodoroOn,
    /// The pomodoro is stopped.
    PomodoroOff,
    /// The first time is `{when}`, then again `{repeat}`.
    RepeatSet,
    /// Reminds of drinking and gets itself a tea.
    HabitDrink,
    /// Reminds of stretching and does it as well.
    HabitStretch,
    /// A pomodoro for `{goal}` starts.
    PomodoroGoal,
    /// Asks what the user wants to get done, after a pomodoro began.
    PomodoroAskGoal,
    /// Asks in the break how it goes with `{goal}`.
    PomodoroCheck,
    /// Asks in the break how the round was.
    PomodoroCheckPlain,
    /// The user reached the `{goal}` of the pomodoro.
    PomodoroGoalDone,
    /// `{title}` is in the calendar for `{when}`.
    AppointmentSet,
    /// An appointment could not be noted.
    AppointmentFailed,
    /// There are no appointments.
    AppointmentsNone,
    /// The `{list}` of appointments.
    AppointmentsAre,
    /// `{title}` is no longer in the calendar.
    AppointmentGone,
    /// There is no such appointment, or several.
    AppointmentUnknown,
    /// `{title}` begins `{when}`, which is soon.
    AppointmentSoon,
    /// An appointment begins soon; others watch, so it does not say which.
    AppointmentSoonDiscreet,
    /// The user ended the meeting early; it comes back.
    MeetingOver,
    /// The user wanted to end a meeting, but there is none.
    MeetingNone,
    /// It stays on this monitor.
    StayOn,
    /// It may walk to other monitors again.
    StayOff,
    /// Others watch from now on: it keeps private things to itself.
    StreamOn,
    /// Nobody watches any more.
    StreamOff,
    /// Asked for something private while others watch.
    NotInPublic,
    /// An alarm rings, but others watch: it does not say what for.
    AlarmDiscreet,
    /// What it could not say while others watched: `{list}`.
    Withheld,
    /// After the greeting in the morning: the `{list}` of today's appointments.
    DayAppointments,
    /// After the greeting in the morning: the `{list}` of open tasks.
    DayTasks,
    /// After the greeting in the morning: asks how yesterday's `{title}` was.
    DayYesterday,
    /// After the greeting in the morning: nothing is planned.
    DayFree,
    /// Asked what is on today: the `{list}` of what rings.
    DayAlarms,
    /// Asked how the day was, and it is in the diary: `{list}` is the page.
    DayBackDiary,
    /// Asked how the day was: the `{list}` of appointments that are over.
    DayBackAppointments,
    /// Asked how the day was: `{n}` tasks were ticked off.
    DayBackDone,
    /// Asked how the day was: `{n}` pomodoros.
    DayBackWork,
    /// Asked how the day was: nothing happened.
    DayBackQuiet,
    /// Asks in the evening how the day was, for its diary.
    EveningAsk,
    /// The user told it about the day; it goes into the diary.
    EveningThanks,
    /// Does not do it: tired.
    RefuseTired,
    /// Does not do it: bad mood.
    RefuseGrumpy,
    /// Does not do it: no desire.
    RefuseNoDesire,
    /// Not possible right now.
    Cannot,
    /// Stands on one leg and asks whether it may put the other one down.
    MayLowerLeg,
    /// Lost its balance and fell over.
    FellOver,
    /// Did not get into a handstand, or fell out of it.
    HandstandLost,
    /// Stands on its hands.
    UpsideDown,
    /// Landed after a flip or a cartwheel.
    StuntDone,
    /// Rests after its acrobatics.
    OutOfBreath,
    /// Has spun on one leg.
    SpunAround,
    /// What it understands.
    CanDo,
    /// The games it knows; asks which one.
    GamesAre,
    /// A joke.
    Joke,
    /// Did not understand.
    NotUnderstood,
    /// Asks for the user's hand.
    RpsInvite,
    /// It won a round.
    RpsWon,
    /// The user won a round.
    RpsLost,
    /// It won the whole game.
    RpsGameWon,
    /// The user won the whole game.
    RpsGameLost,
    /// The coin shows this `{side}`.
    CoinShows,
    /// The die shows this number `{n}`.
    DieShows,
    /// Several `{dice}` with their sum.
    DiceShow,
    /// Begins to read.
    Read,
    /// Begins to drink tea.
    Tea,
    /// Turns on the television.
    Television,
    /// Begins to fish.
    Fish,
    /// Falls asleep.
    Doze,
    /// Stops reading.
    ReadDone,
    /// Finished its tea.
    TeaDone,
    /// Turns the television off.
    TelevisionDone,
    /// Lays the cards on the table.
    Cards,
    /// Asks the user to wait for the cards: it still talks to its visitor.
    CardsSoon,
    /// Puts the cards away.
    CardsDone,
    /// Stops fishing.
    FishDone,
    /// Wants to be petted.
    WishPetting,
    /// Wants to talk.
    WishTalk,
    /// Wants to play.
    WishPlay,
    /// Wants to play hide and seek.
    WishHide,
    /// Wants an apple.
    WishApple,
    /// Wants cake.
    WishCake,
    /// Wants a rice ball.
    WishOnigiri,
    /// Wants tea.
    WishTea,
    /// A wish came true.
    WishGranted,
    /// The user watches something.
    SeeVideo,
    /// The user listens to music.
    SeeMusic,
    /// The user listens to the song `{what}`.
    SeeSong,
    /// The song `{what}` came often today.
    SongOften,
    /// The song `{what}` comes often of late: is it the favourite?
    SongFavourite,
    /// The user writes a program.
    SeeCode,
    /// The user plays a game.
    SeeGame,
    /// The user writes a text.
    SeeWriting,
    /// The user reads mail.
    SeeMail,
    /// The user has typed for long.
    TypingLong,
    /// Strict needs: hungry.
    Hungry,
    /// Strict needs: starving.
    Starving,
    /// Strict needs: got food at last.
    Revived,
    /// Strict needs: neglected.
    Neglected,
    /// Strict needs: alone for `{days}`.
    LeftAlone,
    /// Who it is.
    WhoAreYou,
    /// How old it is.
    HowOld,
    /// Whether it is real.
    AreYouReal,
    /// What it is doing.
    WhatDoing,
    /// What it likes.
    YourLikes,
    /// Wishes a good night.
    GoodNight,
    /// Accepts an apology.
    Forgiven,
    /// A tiny story.
    Story,
    /// A suggestion what to do.
    WhatToDo,
    /// Sings, sort of.
    Sing,
    /// The user is tired.
    UserTired,
    /// The user is sad.
    UserSad,
    /// The user has too much to do.
    UserStressed,
    /// The user is happy.
    UserHappy,
    /// The user is bored.
    UserBored,
    /// It is tired, and what helps.
    NeedRest,
    /// It is hungry, and what helps.
    NeedFood,
    /// It wants attention, and what helps.
    NeedCloseness,
    /// It wants to play, and what helps.
    NeedPlay,
    /// It wants to see something new, and what helps.
    NeedCuriosity,
    /// It misses nothing.
    NeedNothing,
    /// It is full and does not want to eat.
    NotHungry,
    /// The user has a snack in the hand that it wants to have.
    WantsFood,
    /// Drinks something itself and reminds the user to do so.
    DrinkReminder,
    /// Found `{find}` for the first time.
    FindNew,
    /// Found another `{find}`.
    FindAgain,
    /// Found something precious, `{find}`.
    FindPrecious,
    /// Everything it found, `{list}`.
    FindsAre,
    /// It found nothing yet.
    FindsNone,
    /// The user's working day is over.
    ClosingTime,
    /// Asks what comes first tomorrow.
    ClosingAsk,
    /// It will remind of `{goal}`.
    ClosingPlan,
    /// Nothing is planned for tomorrow.
    ClosingNone,
    /// The user wanted to do `{goal}` first today.
    DayPlan,
    /// Invites the user to move for a minute.
    MoveTogether,
    /// Exercise: stretching up.
    MoveReach,
    /// Exercise: rolling the shoulders.
    MoveShoulders,
    /// Exercise: tilting the head.
    MoveNeck,
    /// Exercise: leaning to the side.
    MoveSides,
    /// Exercise: loosening the fingers.
    MoveHands,
    /// They moved together.
    MoveDone,
    /// Invites the user to look into the distance.
    EyesRest,
    /// The eyes have rested.
    EyesDone,
    /// The user does not want to go on with the break.
    RestStopped,
    /// The user is hungry.
    UserHungry,
    /// The user is ill.
    UserSick,
    /// Encourages the user.
    Encourage,
    /// The user said yes.
    Agree,
    /// The user said no.
    Disagree,
    /// Thinks aloud, any time.
    MuseAny,
    /// Thinks aloud: morning.
    MuseMorning,
    /// Thinks aloud: evening.
    MuseEvening,
    /// Thinks aloud: night.
    MuseNight,
    /// Thinks aloud: monday.
    MuseMonday,
    /// Thinks aloud: friday.
    MuseFriday,
    /// Thinks aloud: weekend.
    MuseWeekend,
    /// Thinks aloud: winter.
    MuseWinter,
    /// Thinks aloud: spring.
    MuseSpring,
    /// Thinks aloud: summer.
    MuseSummer,
    /// Thinks aloud: autumn.
    MuseAutumn,
    /// New Year's Day.
    NewYear,
    /// Halloween.
    Halloween,
    /// Christmas.
    Christmas,
    /// A short word before a line: happy.
    FlavorHappy,
    /// A short word before a line: sleepy.
    FlavorSleepy,
    /// A short word before a line: shy.
    FlavorShy,
    /// A short word before a line: playful.
    FlavorPlayful,
    /// A short word before a line: cuddly.
    FlavorCuddly,
    /// A short word before a line: curious.
    FlavorCurious,
    /// A short word before a line: friend.
    FlavorFriend,
    /// Asks for the user's name.
    AskName,
    /// Asks for the user's birthday.
    AskBirthday,
    /// Asks for the user's food.
    AskFood,
    /// Asks for the user's color.
    AskColor,
    /// Asks for the user's music.
    AskMusic,
    /// Asks for the user's animal.
    AskAnimal,
    /// Asks for the user's hobby.
    AskHobby,
    /// It learned the `{answer}`.
    Learned,
    /// The user does not want to say.
    AskDeclined,
    /// Greets the user by `{name}`.
    HelloName,
    /// It is the user's birthday.
    Birthday,
    /// Comes back to the user's favourite food, `{what}`.
    RecallFood,
    /// Comes back to the user's favourite music, `{what}`.
    RecallMusic,
    /// Comes back to the user's favourite animal, `{what}`.
    RecallAnimal,
    /// Comes back to the user's favourite color, `{what}`.
    RecallColor,
    /// Comes back to the user's favourite hobby, `{what}`.
    RecallHobby,
    /// The user is `{name}`.
    KnowName,
    /// It knows nothing about the user yet.
    KnowNothing,
    /// What it knows: `{list}`.
    AboutUser,
    /// It forgot all about the user.
    ForgotUser,
    /// Begins to dance to music.
    MusicDance,
    /// Begins to dance to the song `{what}`.
    SongDance,
    /// Asked which song it is: `{what}`.
    SongIs,
    /// ... but it does not know.
    SongUnknown,
    /// Asked for the weather: `{now}` degrees and `{sky}` at the `{place}`; the
    /// `{day}` with its `{low}` and `{high}`.
    WeatherToday,
    /// Asked for tomorrow's: the `{day}` with its `{low}` and `{high}`.
    WeatherTomorrow,
    /// The weather service does not answer.
    WeatherUnknown,
    /// It does not know where the user is.
    WeatherNoPlace,
    /// It will rain today.
    WeatherRain,
    /// It will snow today.
    WeatherSnow,
    /// There will be a thunderstorm today.
    WeatherStorm,
    /// Today is hot.
    WeatherHot,
    /// Today it freezes all day.
    WeatherFrost,
    /// The battery is almost empty.
    BatteryLow,
    /// The computer is plugged in.
    BatteryCharging,
    /// The battery is full.
    BatteryFull,
    /// The computer works hard.
    LoadHigh,
    /// A program flashes in the taskbar, and it points at it.
    Flashing,
    /// `{task}` is on the list.
    TaskAdded,
    /// `{task}` is done.
    TaskDone,
    /// There is no such task.
    TaskUnknown,
    /// The `{list}` of tasks.
    TasksAre,
    /// Nothing to do.
    TasksNone,
    /// Reminds of a `{task}`.
    TasksOpen,
    /// Begins to work along.
    WorkAlong,
    /// Stops working.
    WorkDone,
    /// Reached `{level}` in `{skill}`.
    SkillUp,
    /// Caught a `{catch}` for the first time.
    CatchNew,
    /// Caught another `{catch}`.
    CatchAgain,
    /// `{days}` days together.
    Anniversary,
    /// Wants to play ball.
    BallInvite,
    /// Caught the ball.
    BallCaught,
    /// Missed the ball.
    BallMissed,
    /// Has enough of the ball.
    BallOver,
    /// Puts something on.
    WearsNew,
    /// Greets a visitor.
    FriendComes,
    /// Sees the visitor off.
    FriendLeaves,
    /// The visitor says something ...
    FriendSays,
    /// ... and this is the answer, in the same order.
    FriendAnswers,
    /// Greets around noon.
    GreetDay,
    /// Greets in the evening.
    GreetEvening,
    /// Greets late at night.
    GreetNight,
    /// Started again after a moment.
    GreetAgain,
    /// After a greeting: the sun shines.
    GreetSun,
    /// After a greeting: clouds.
    GreetClouds,
    /// After a greeting: fog.
    GreetFog,
    /// After a greeting: rain.
    GreetRain,
    /// After a greeting: snow.
    GreetSnow,
    /// After a greeting: a thunderstorm.
    GreetStorm,
    /// After a greeting: it is hot.
    GreetHeat,
    /// After a greeting: it freezes.
    GreetFrost,
    /// After a greeting: it is spring.
    GreetSpring,
    /// After a greeting: it is summer.
    GreetSummer,
    /// After a greeting: it is autumn.
    GreetAutumn,
    /// After a greeting: it is winter.
    GreetWinter,
    /// They talked `{when}`.
    PastTalked,
    /// They played ball `{when}`.
    PastBall,
    /// They played hide and seek `{when}`.
    PastHid,
    /// They played something `{when}`.
    PastPlayed,
    /// It danced to music `{when}`.
    PastDanced,
    /// They worked together `{when}`.
    PastWorked,
    /// The user finished a task `{when}`.
    PastTask,
    /// It caught something `{when}`.
    PastCaught,
    /// It had a visitor `{when}`.
    PastVisit,
    /// It was fed `{when}`.
    PastFed,
    /// It was petted `{when}`.
    PastPetted,
    /// Its foot is tickled.
    TouchFoot,
    /// Its foot was tickled for too long.
    TouchFootEnough,
    /// Its knee is touched.
    TouchKnee,
    /// Its leg is touched, where it would rather not.
    TouchLeg,
    /// Its belly is touched.
    TouchBelly,
    /// Its back is stroked.
    TouchBack,
    /// Its neck is touched.
    TouchNeck,
    /// Its shoulder is stroked.
    TouchShoulder,
    /// Its arm is stroked.
    TouchArm,
    /// Its hand is touched.
    PullHand,
    PullFoot,
    TouchHand,
    /// Its nose is touched.
    TouchNose,
    /// Its cheek is touched.
    TouchCheek,
    /// Its ear is touched.
    TouchEar,
    /// The user opens its diary.
    ReadOpens,
    /// The user reads a page of it, with nothing special on it.
    ReadPage,
    /// ... about a month.
    ReadMonth,
    /// ... about a game.
    ReadPlayed,
    /// ... about dancing.
    ReadDanced,
    /// ... about a catch.
    ReadCaught,
    /// ... about a visitor.
    ReadVisit,
    /// ... about food.
    ReadFed,
    /// ... about a talk or being petted.
    ReadTalked,
    /// ... about work.
    ReadWorked,
    /// ... about something it did well.
    ReadProud,
    /// ... about clothes.
    ReadDressed,
    /// ... about something that happened for the first time.
    ReadFirst,
    /// ... about how they became friends.
    ReadFriends,
    /// Its question of the day.
    DailyQuestion,
    /// The user answered that; it goes into the diary.
    DailyThanks,
    /// There is a page about the last month in the diary.
    MonthWritten,
    /// Its finds became `{thing}` for its own place.
    NookNew,
    /// The user arranged that place anew.
    NookMoved,
    /// Has changed its clothes and asks how it looks.
    MirrorAsk,
    /// The user likes it.
    MirrorPraised,
    /// The user does not like it.
    MirrorNo,
    /// Drinks tea close to the user.
    SipTea,
}

/// The lines of one language. `{…}` are places for [`fill`]; of a list one is
/// drawn.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lines {
    /// The bond rose.
    pub level_up: String,
    /// The bond reached the level that brings the blossom.
    pub blossom: String,
    /// The bond reached the level that brings its colors.
    pub colors: String,
    /// Break suggestion.
    break_hint: Vec<String>,
    /// A work phase ended.
    pomodoro_break: Vec<String>,
    /// A break ended.
    pomodoro_work: Vec<String>,
    first: String,
    long_away: String,
    punctual: Vec<String>,
    morning: Vec<String>,
    new_day: Vec<String>,
    back: Vec<String>,
    blush: Vec<String>,
    melt: Vec<String>,
    startle: Vec<String>,
    annoyed: Vec<String>,
    sulk: Vec<String>,
    woken: Vec<String>,
    embarrassed: Vec<String>,
    hands_off: Vec<String>,
    nudged: Vec<String>,
    peeking: Vec<String>,
    squeezed: Vec<String>,
    icon_good: Vec<String>,
    icon_fine: Vec<String>,
    icon_trash: Vec<String>,
    icon_was_a_copy: Vec<String>,
    picked_up: Vec<String>,
    counting: Vec<String>,
    found: Vec<String>,
    not_found: Vec<String>,
    user_won: Vec<String>,
    avatar_won: Vec<String>,
    draw: Vec<String>,
    edge_high: Vec<String>,
    edge_low: Vec<String>,
    jump: Vec<String>,
    climb: Vec<String>,
    rope: Vec<String>,
    favorite: Vec<String>,
    fine: Vec<String>,
    again: Vec<String>,
    disliked: Vec<String>,
    dizzy: Vec<String>,
    /// An alarm without a text rings at `{time}`.
    pub clock: String,
    /// A timer without a text is over.
    pub time_is_up: String,
    /// An alarm rings later than `{when}`; it was about `{what}`.
    pub late: String,
    /// `{what}` of an alarm without a text.
    pub your_alarm: String,
    /// No known time.
    pub sometime: String,
    /// With `{time}`.
    pub yesterday: String,
    /// With `{time}`.
    pub today: String,
    /// With `{time}`.
    pub tomorrow: String,
    /// With `{day}`, `{month}` and `{time}`.
    pub on_day: String,
    /// Very soon, with `{n}`.
    pub in_seconds: String,
    /// Rings every day.
    pub every_day: String,
    /// Rings from Monday to Friday.
    pub workdays: String,
    /// Rings on Saturday and Sunday.
    pub weekends: String,
    /// Rings on these `{days}` of the week.
    pub on_days: String,
    /// Rings once an hour.
    pub every_hour: String,
    /// Rings every `{n}` hours.
    pub every_hours: String,
    /// Rings every `{n}` minutes.
    pub every_minutes: String,
    /// Names for `{days}`, Monday first.
    pub weekdays: Vec<String>,
    /// `{title}` of an appointment without one.
    pub your_appointment: String,
    /// It starts to do what was asked.
    pub will_do: String,
    /// It keeps something in mind.
    pub will_remember: String,
    /// It understood.
    pub all_right: String,
    /// The user has to agree in the speech bubble first.
    pub agree_in_bubble: String,
    /// Before it looks something up.
    pub will_check: String,
    /// It looked and then had nothing to say.
    pub no_answer: String,
    /// The searches without a key are over, only the Wikipedia was asked.
    pub searches_used_up: String,
    /// The user's key for the search is wrong or has no credit left.
    pub search_key_fails: String,
    /// After it wrote into its diary.
    pub wrote_diary: String,
    /// Hand of rock-paper-scissors.
    pub rock: String,
    /// Hand of rock-paper-scissors.
    pub paper: String,
    /// Hand of rock-paper-scissors.
    pub scissors: String,
    /// It shows its `{hand}`.
    pub shows_hand: String,
    /// Counts before the hands are shown, one word for each beat.
    pub hand_count: Vec<String>,
    /// Side of a coin.
    pub heads: String,
    /// Side of a coin.
    pub tails: String,
    /// Between two dice.
    pub and: String,
    /// Several `{dice}` and their `{sum}`.
    pub dice_sum: String,
    /// Its number goes from `{lowest}` to `{highest}`.
    pub guess_start: String,
    /// A guess outside of `{lowest}` to `{highest}`.
    pub guess_range: String,
    /// Its number is higher than `{number}`.
    pub guess_higher: String,
    /// Its number is lower than `{number}`.
    pub guess_lower: String,
    /// The user found `{number}`.
    pub guess_right: String,
    /// The user gave up; it was `{number}`.
    pub guess_was: String,
    /// The user wanted any number and gets `{number}`.
    pub picked_number: String,
    /// Names in the order of [`Skill::ALL`](super::progress::Skill::ALL).
    pub skills: Vec<String>,
    /// Everything it can catch, the most precious last.
    pub catches: Vec<String>,
    /// Everything it can find, in the order of [`Find::ALL`](nudgeling_protocol::Find::ALL).
    pub finds: Vec<String>,
    /// Stands for the name of the place where the computer is.
    pub here: String,
    /// What the sky does: clear, cloudy, fog, rain, snow, thunderstorm.
    pub skies: Vec<String>,
    /// `{when}` of a memory: yesterday, a few days ago, last week.
    pub when: Vec<String>,
    /// `{when}` of an anniversary: a month, half a year, a year, some years.
    pub ago: Vec<String>,
    /// Names of [`Keepsake::ALL`](nudgeling_protocol::Keepsake::ALL).
    pub pieces: Vec<String>,
    /// The same for today.
    pub when_today: String,
    topics: BTreeMap<Topic, Vec<String>>,
}

/// In the order of [`Language::ALL`].
const FILES: [&str; Language::ALL.len()] = [
    include_str!("lines/de.json"),
    include_str!("lines/en.json"),
    include_str!("lines/fr.json"),
    include_str!("lines/es.json"),
    include_str!("lines/it.json"),
    include_str!("lines/pt.json"),
    include_str!("lines/ru.json"),
    include_str!("lines/zh.json"),
    include_str!("lines/ja.json"),
    include_str!("lines/ko.json"),
];

/// More lines of one language, by the names in the line files.
pub type MoreLines = BTreeMap<String, Vec<String>>;

/// The languages with lines from content folders, see [`use_more`].
static WITH_MORE: RwLock<[Option<&'static Lines>; FILES.len()]> = RwLock::new([None; FILES.len()]);
/// Longest line and most lines per name that a folder may add.
const MOST_CHARS: usize = 240;
const MOST_LINES: usize = 500;

/// From now on these lines from outside are said as well, instead of those of
/// the last call. What was there before stays in memory, as somebody may still
/// be reading it: this is for when the user changes something.
pub fn use_more(more: &[(Language, MoreLines)]) {
    let mut languages = Language::ALL.into_iter();
    let new = FILES.map(|json| {
        let own = languages.next();
        let mut more = more.iter().filter(|(l, _)| Some(*l) == own).peekable();
        more.peek()?;
        let lines = with_more(json, more.map(|(_, more)| more)).ok()?;
        Some(&*Box::leak(Box::new(lines)))
    });
    *WITH_MORE.write().unwrap_or_else(PoisonError::into_inner) = new;
}

/// The lines in `language`.
#[must_use]
pub fn of(language: Language) -> &'static Lines {
    // The files are part of the program; a test reads them all.
    static ALL: LazyLock<[Lines; FILES.len()]> =
        LazyLock::new(|| FILES.map(|json| serde_json::from_str(json).unwrap_or_default()));
    let more = WITH_MORE.read().unwrap_or_else(PoisonError::into_inner);
    more[language as usize].unwrap_or_else(|| &ALL[language as usize])
}

/// What it says instead on a phone, where there are neither windows nor a mouse,
/// and nobody to talk to: by the names in the line files.
const fn on_phone(language: Language) -> Option<&'static str> {
    match language {
        Language::De => Some(include_str!("lines/phone/de.json")),
        Language::En => Some(include_str!("lines/phone/en.json")),
        _ => None,
    }
}

/// The lines in `language` for a phone; those of the desktop in languages that
/// have none of their own for it yet.
#[must_use]
pub(super) fn of_phone(language: Language) -> &'static Lines {
    static ALL: LazyLock<[Lines; FILES.len()]> = LazyLock::new(|| {
        Language::ALL.map(|language| {
            let instead = on_phone(language).unwrap_or("{}");
            for_phone(FILES[language as usize], instead).unwrap_or_default()
        })
    });
    &ALL[language as usize]
}

fn for_phone(json: &str, instead: &str) -> serde_json::Result<Lines> {
    let mut all: Value = serde_json::from_str(json)?;
    for (name, lines) in serde_json::from_str::<MoreLines>(instead)? {
        let is_topic = all["topics"].get(&name).is_some();
        let place = if is_topic {
            &mut all["topics"][name]
        } else {
            &mut all[name]
        };
        *place = lines.into();
    }
    serde_json::from_value(all)
}

/// Places like `{time}` in a line.
fn places(line: &str) -> Vec<&str> {
    let mut places: Vec<&str> = line
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name)
        .collect();
    places.sort_unstable();
    places
}

/// The lines in `json` and those of `more` that fit: they need the same
/// places as the lines that are there.
fn with_more<'a>(
    json: &str,
    more: impl Iterator<Item = &'a MoreLines>,
) -> serde_json::Result<Lines> {
    let mut all: Value = serde_json::from_str(json)?;
    for (name, lines) in more.flatten() {
        // Their order has a meaning.
        let is_fixed = [
            "skills",
            "catches",
            "finds",
            "skies",
            "when",
            "ago",
            "pieces",
            "weekdays",
            "friend_says",
            "friend_answers",
            "hand_count",
        ];
        let is_topic = all["topics"].get(name).is_some();
        let known = if is_topic {
            all["topics"].get_mut(name)
        } else {
            all.get_mut(name)
        };
        let Some(known) = known
            .and_then(Value::as_array_mut)
            .filter(|_| !is_fixed.contains(&name.as_str()))
        else {
            tracing::warn!(name, "a content folder has lines nobody needs");
            continue;
        };
        let wanted: Vec<String> = known
            .first()
            .and_then(Value::as_str)
            .map(|line| places(line).into_iter().map(str::to_owned).collect())
            .unwrap_or_default();
        known.extend(
            lines
                .iter()
                .filter(|line| {
                    let line = line.trim();
                    !line.is_empty() && line.chars().count() <= MOST_CHARS && places(line) == wanted
                })
                .take(MOST_LINES)
                .map(|line| Value::from(line.trim())),
        );
    }
    serde_json::from_value(all)
}

/// Puts values into the places of a line: `("{number}", "7")`.
#[must_use]
pub fn fill(line: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(line.to_owned(), |line, (place, value)| {
        line.replace(place, value)
    })
}

fn pick(by: &mut Speaker, lines: &[String]) -> String {
    by.choose(lines)
}

impl Topic {
    /// The topic with this name in the line files.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        serde_json::from_value(Value::from(name)).ok()
    }
}

impl Lines {
    /// One of the lines about `topic`.
    pub(super) fn about(&self, topic: Topic, by: &mut Speaker) -> String {
        let lines = self.topics.get(&topic);
        lines.map_or_else(String::new, |lines| pick(by, lines))
    }

    /// All lines about `topic`, for those that belong together in pairs.
    #[must_use]
    pub fn all_about(&self, topic: Topic) -> &[String] {
        self.topics.get(&topic).map_or(&[], Vec::as_slice)
    }

    /// Its very first words.
    #[cfg(test)]
    pub(super) fn first_words(&self) -> &str {
        &self.first
    }

    /// Suggests a break.
    pub(super) fn break_hint(&self, by: &mut Speaker) -> String {
        pick(by, &self.break_hint)
    }

    /// A phase of a pomodoro ended: work, or else the break.
    pub(super) fn pomodoro(&self, was_work: bool, by: &mut Speaker) -> String {
        pick(
            by,
            if was_work {
                &self.pomodoro_break
            } else {
                &self.pomodoro_work
            },
        )
    }

    /// Words when a board game or a round ends in a draw.
    pub(super) fn drawn(&self, by: &mut Speaker) -> String {
        pick(by, &self.draw)
    }

    /// Words for a greeting on day number `days`.
    pub(super) fn greeting(
        &self,
        greeting: Greeting,
        punctual: bool,
        days: u32,
        by: &mut Speaker,
    ) -> String {
        let with_days = |line: &str, days: i64| fill(line, &[("{days}", &days.to_string())]);
        match greeting {
            Greeting::First => self.first.clone(),
            Greeting::LongAway { days } => with_days(&self.long_away, days),
            Greeting::Morning | Greeting::NewDay | Greeting::Later if punctual => {
                pick(by, &self.punctual)
            }
            Greeting::Morning | Greeting::Later => pick(by, &self.morning),
            Greeting::NewDay => with_days(&pick(by, &self.new_day), i64::from(days)),
            Greeting::Back | Greeting::Again => pick(by, &self.back),
        }
    }

    /// Words for a touch.
    pub(super) fn touch(&self, reaction: TouchReaction, by: &mut Speaker) -> String {
        pick(
            by,
            match reaction {
                TouchReaction::Blush => &self.blush,
                TouchReaction::Melt => &self.melt,
                TouchReaction::Startle => &self.startle,
                TouchReaction::Annoyed => &self.annoyed,
                TouchReaction::Sulk => &self.sulk,
                TouchReaction::Woken => &self.woken,
                TouchReaction::Embarrassed => &self.embarrassed,
                TouchReaction::HandsOff => &self.hands_off,
            },
        )
    }

    /// Words after pushing a window for attention.
    pub(super) fn nudged(&self, by: &mut Speaker) -> String {
        pick(by, &self.nudged)
    }

    /// Words while peeking over a window.
    pub(super) fn peeking(&self, by: &mut Speaker) -> String {
        pick(by, &self.peeking)
    }

    /// The real icon is still there.
    pub(super) fn icon_was_a_copy(&self, by: &mut Speaker) -> String {
        pick(by, &self.icon_was_a_copy)
    }

    /// What it says about the program `name` on the desktop.
    pub(super) fn icon(&self, opinion: Opinion, name: &str, by: &mut Speaker) -> String {
        let lines = match opinion {
            Opinion::Good => &self.icon_good,
            Opinion::Fine => &self.icon_fine,
            Opinion::Trash => &self.icon_trash,
        };
        fill(&pick(by, lines), &[("{name}", name)])
    }

    /// Words after making a window narrower.
    pub(super) fn squeezed(&self, by: &mut Speaker) -> String {
        pick(by, &self.squeezed)
    }

    /// Words for being lifted.
    pub(super) fn picked_up(&self, by: &mut Speaker) -> String {
        pick(by, &self.picked_up)
    }

    /// Words for hide and seek.
    pub(super) fn hiding(&self, state: HideState, by: &mut Speaker) -> String {
        pick(
            by,
            match state {
                HideState::Counting => &self.counting,
                HideState::Found => &self.found,
                HideState::NotFound => &self.not_found,
            },
        )
    }

    /// Words at the end of a board game.
    pub(super) fn board(&self, result: BoardResult, by: &mut Speaker) -> String {
        pick(
            by,
            match result {
                BoardResult::UserWon => &self.user_won,
                BoardResult::AvatarWon => &self.avatar_won,
                BoardResult::Draw => &self.draw,
            },
        )
    }

    /// What it thinks at the edge of a window.
    pub(super) fn at_the_edge(
        &self,
        descent: Option<Descent>,
        high: bool,
        by: &mut Speaker,
    ) -> String {
        pick(
            by,
            match (descent, high) {
                (None, true) => &self.edge_high,
                (None, false) => &self.edge_low,
                (Some(Descent::Jump), _) => &self.jump,
                (Some(Descent::Climb), _) => &self.climb,
                (Some(Descent::Rope), _) => &self.rope,
            },
        )
    }

    /// Words after a snack.
    pub(super) fn eaten(&self, taste: Taste, by: &mut Speaker) -> String {
        pick(
            by,
            match taste {
                Taste::Favorite => &self.favorite,
                Taste::Fine => &self.fine,
                Taste::Again => &self.again,
                Taste::Disliked => &self.disliked,
            },
        )
    }

    /// Words after a hard landing.
    pub(super) fn dizzy(&self, by: &mut Speaker) -> String {
        pick(by, &self.dizzy)
    }
}

#[cfg(test)]
mod tests {
    use super::super::progress::{Collection, Skill};
    use super::*;
    #[test]
    fn every_language_has_every_line() {
        let read = |json: &str| -> BTreeMap<String, Value> {
            serde_json::from_str(json).expect("an object")
        };
        let german = read(FILES[0]);
        for (language, json) in Language::ALL.into_iter().zip(FILES) {
            serde_json::from_str::<Lines>(json)
                .unwrap_or_else(|err| panic!("{}: {err}", language.name()));
            for (key, value) in read(json) {
                if key == "topics" {
                    // The languages may differ in how many lines they have.
                    for topic in Topic::ALL {
                        let lines = &of(language).topics[topic];
                        assert!(!lines.is_empty(), "{language:?} {topic:?}");
                        let wanted = places(&of(Language::De).topics[topic][0]);
                        for line in lines {
                            assert!(!line.is_empty(), "{language:?} {topic:?}");
                            assert_eq!(places(line), wanted, "{line}");
                        }
                    }
                    continue;
                }
                let words = match &value {
                    Value::Array(lines) => lines.iter().all(|l| l.as_str() != Some("")),
                    line => line.as_str() != Some(""),
                };
                assert!(words && value != Value::Array(vec![]), "{language:?} {key}");
                let first = german[&key]
                    .as_array()
                    .map_or(&german[&key], |lines| &lines[0]);
                let wanted = places(first.as_str().unwrap_or_default());
                let all = value.as_array().cloned().unwrap_or_else(|| vec![value]);
                for line in &all {
                    assert_eq!(places(line.as_str().unwrap_or_default()), wanted, "{line}");
                }
            }
        }
        for language in Language::ALL {
            let lines = of(language);
            assert_eq!(lines.skills.len(), Skill::ALL.len());
            assert_eq!(lines.catches.len(), Collection::KINDS);
            assert_eq!(lines.finds.len(), nudgeling_protocol::Find::ALL.len());
            assert_eq!(lines.skies.len(), 6);
            assert_eq!(lines.when.len(), 3);
            assert_eq!(lines.ago.len(), 4);
            assert_eq!(lines.pieces.len(), nudgeling_protocol::Keepsake::ALL.len());
            let talk = |topic| lines.all_about(topic).len();
            assert_eq!(talk(Topic::FriendSays), talk(Topic::FriendAnswers));
        }
        assert_eq!(of(Language::En).rock, "rock");
        assert_eq!(of(Language::Ko).scissors, "가위");
    }

    #[test]
    fn the_phone_has_lines_of_its_own() {
        for language in Language::ALL {
            let instead = on_phone(language).unwrap_or("{}");
            for_phone(FILES[language as usize], instead).expect("lines that fit");
            let Ok(instead) = serde_json::from_str::<MoreLines>(instead) else {
                panic!("{language:?}");
            };
            for (name, lines) in instead {
                assert!(lines.iter().all(|line| !line.is_empty()) && !lines.is_empty());
                if let Some(topic) = Topic::named(&name) {
                    assert_eq!(of_phone(language).all_about(topic), lines, "{name}");
                } else {
                    assert_eq!(name, "back", "a name that nobody knows");
                    assert_eq!(of_phone(language).back, lines);
                }
            }
            // The others stay as they are.
            let petted = |lines: &Lines| lines.all_about(Topic::WishPetting).to_vec();
            assert_eq!(petted(of_phone(language)), petted(of(language)));
        }
    }

    #[test]
    fn takes_only_lines_that_fit() {
        let more: MoreLines = [
            (
                "joke",
                vec!["A new one.".to_owned(), " ".to_owned(), "x".repeat(999)],
            ),
            (
                "task_done",
                vec!["No place".to_owned(), "Bye, {task}!".to_owned()],
            ),
            ("blush", vec!["Oh my.".to_owned()]),
            ("rock", vec!["stone".to_owned()]),
            ("catches", vec!["a shark".to_owned()]),
            ("nonsense", vec!["?".to_owned()]),
        ]
        .into_iter()
        .map(|(name, lines)| (name.to_owned(), lines))
        .collect();
        let lines = with_more(FILES[1], std::iter::once(&more)).expect("still readable");
        let plain = of(Language::En);
        let added = |topic| lines.topics[&topic].len() - plain.topics[&topic].len();
        assert_eq!((added(Topic::Joke), added(Topic::TaskDone)), (1, 1));
        assert_eq!(lines.blush.last().map(String::as_str), Some("Oh my."));
        assert_eq!(lines.rock, "rock");
        assert_eq!(lines.catches, plain.catches);
    }
}

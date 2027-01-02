//! What the buddy can do with its body when it is asked, by the user directly
//! or by the language model through the tool [`TOOL`].
//!
//! [`ABILITIES`] is the one list: the tool, the system prompt and the direct
//! recognition of requests ([`hear`]) all come from it, so the model always
//! knows what the body can do. Whether it feels like it is up to its own will
//! ([`Companion::excuse`](nudgeling_brain::companion::Companion::excuse)), not
//! to the model.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use jiff::ZonedDateTime;
use nudgeling_brain::companion::Now;
use nudgeling_brain::companion::antics::Cue;
use nudgeling_brain::companion::lines::{self, Topic};
use nudgeling_brain::companion::needs::Lounge;
use nudgeling_brain::companion::pastimes::Pastime;
use nudgeling_brain::companion::play::Prank;
use nudgeling_brain::companion::progress::{Skill, Skills};
use nudgeling_brain::companion::rests::Rests;
use nudgeling_brain::companion::will::Excuse;
use nudgeling_brain::llm::{ChatMessage, ToolCallRequest, ToolSpec};
use nudgeling_brain::mood::{DefaultMoodEngine, MoodEngine as _};
use nudgeling_desktop::DesktopAdapter;
use nudgeling_protocol::{
    Activity, CardGame, DaemonToStage, Descent, Expression, FloorPose, Gesture, Language,
    Locomotion, LookTarget, MoodLabel, Posture, PromptLanguage, ScreenPoint, ScreenRect, StageGame,
};
use serde_json::json;

use crate::charades;
use crate::discretion;
use crate::games;
use crate::guessing::{self, Range};
use crate::ipc::StageHub;
use crate::life::{self, Life, SharedCompanion, StageView, Stunt, TAKES_LADDER};
use crate::noises::Noise;
use crate::pastimes::{self, Pastimes};
use crate::perch::{Onto, PerchError, Percher};
use crate::reflexes::{GAME_BUBBLE_MS, Games};

/// Name of the tool for the language model.
pub const TOOL: &str = "use_body";
/// How long it stays on a window it was sent to.
const STAY: Duration = Duration::from_secs(10 * 60);
/// How long a face stays that it was asked for.
const FACE_STAYS: Duration = Duration::from_secs(4);
const WALK_SPEED_PX: f32 = 220.0;
/// Length of a walk to one side.
const WALK_PX: i32 = 450;
/// It keeps this far from the ends of the desktop.
const MARGIN_PX: i32 = 80;
/// Beside something that it shows.
const BESIDE_PX: i32 = 280;
/// Shorter ways do not count as going somewhere.
const LEAST_WALK_PX: i32 = 40;
/// Longer sentences are about something else.
const MAX_WORDS: usize = 12;

/// Where it walks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Some steps to the left.
    Left,
    /// Some steps to the right.
    Right,
    /// To the middle of the desktop.
    Middle,
    /// To the mouse pointer.
    Pointer,
    /// To another monitor.
    Screen(Which),
}

/// Another monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The next one to the right, after the last one the first.
    Next,
    /// The one to the left.
    Left,
    /// The one to the right.
    Right,
}

/// What the body does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// A gesture on the spot.
    Gesture(Gesture),
    /// Raises a leg and arms at once.
    Balance {
        /// Which leg.
        leg: Gesture,
        /// One arm or both.
        arms: Gesture,
    },
    /// Walks on the floor.
    Walk(Way),
    /// Jumps onto the nearest other window.
    NextWindow,
    /// Gets down from the window it sits on.
    GetDown,
    /// Sits down on a window.
    Sit,
    /// The same, up a ladder.
    Ladder,
    /// Climbs onto a window: a high one with a ladder.
    ClimbWindow,
    /// Pulls itself up behind a window and looks over it.
    LookOver,
    /// Lies down on a window or leans against one.
    Lounge(Lounge),
    /// Chases a firefly that the pointer leads around.
    Firefly,
    /// Lets the user click along to the music.
    Rhythm,
    /// Does this for some minutes.
    Pastime(Activity),
    /// Throws a ball to the user.
    Ball,
    /// Puts the raised leg down.
    LowerLeg,
    /// Looks in from a corner of the screen with a very large head.
    Corner,
    /// Comes face to face with the user to talk, or steps back.
    Close(bool),
    /// Begins a game with the user.
    Game(Game),
    /// Holds itself like this for a while.
    Pose(Posture),
    /// Makes a face.
    Face(Expression),
    /// Makes a sound without words.
    Noise(Noise),
    /// Plays a prank, if the user allows them.
    Prank(Prank),
    /// Puts the icons back it moved.
    Tidy,
    /// Runs after the mouse pointer.
    Chase,
    /// Takes a break with the user.
    Recess(Rests),
    /// Shows what it has on, close to the user with a mirror.
    ShowOutfit,
}

/// A minute of exercises.
const MOVES: Rests = Rests {
    moves: true,
    eyes: false,
    drink: false,
};
/// A look into the distance.
const EYES: Rests = Rests {
    moves: false,
    eyes: true,
    drink: false,
};

/// It stands face to face with the user.
const TOO_CLOSE: &str = "you are standing face to face with the user and there is no room for that; \
                         offer to step back first (step_back)";
/// A body without a life of its own, as in a test.
const NO_LIFE: &str = "you cannot do that right now";

/// A game it can begin; its ball is [`Move::Ball`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Game {
    /// Rock, paper, scissors.
    Hands,
    /// The user guesses its number.
    Guessing,
    /// It acts and the user guesses what.
    Charades,
    /// Cards on the sofa.
    Cards(CardGame),
    /// One the stage runs.
    OnStage(StageGame),
}

/// Something the body can do.
#[derive(Debug, PartialEq, Eq)]
pub struct Ability {
    /// Name for the model.
    pub name: &'static str,
    /// What happens.
    pub what: Move,
    /// Takes strength: tired it would rather not.
    hard: bool,
    /// "Du …" and "You …" while it does it.
    german: &'static str,
    english: &'static str,
}

impl Ability {
    /// "Du …" or "You …" while it does it, without the first word.
    pub(crate) const fn told(&self, prompts: PromptLanguage) -> &'static str {
        prompts.pick(self.german, self.english)
    }
}

const fn gesture(
    name: &'static str,
    gesture: Gesture,
    hard: bool,
    german: &'static str,
    english: &'static str,
) -> Ability {
    Ability {
        name,
        what: Move::Gesture(gesture),
        hard,
        german,
        english,
    }
}

const fn balance(
    name: &'static str,
    leg: Gesture,
    arms: Gesture,
    german: &'static str,
    english: &'static str,
) -> Ability {
    Ability {
        name,
        what: Move::Balance { leg, arms },
        hard: false,
        german,
        english,
    }
}

const fn going(
    name: &'static str,
    what: Move,
    german: &'static str,
    english: &'static str,
) -> Ability {
    Ability {
        name,
        what,
        hard: true,
        german,
        english,
    }
}

const fn pastime(
    name: &'static str,
    activity: Activity,
    german: &'static str,
    english: &'static str,
) -> Ability {
    Ability {
        name,
        what: Move::Pastime(activity),
        hard: false,
        german,
        english,
    }
}

/// How it holds itself, or a face.
const fn shows(
    name: &'static str,
    what: Move,
    german: &'static str,
    english: &'static str,
) -> Ability {
    Ability {
        name,
        what,
        hard: false,
        german,
        english,
    }
}

const fn game(
    name: &'static str,
    game: Game,
    german: &'static str,
    english: &'static str,
) -> Ability {
    Ability {
        name,
        what: Move::Game(game),
        hard: false,
        german,
        english,
    }
}

/// Everything it can do on request.
#[rustfmt::skip]
pub const ABILITIES: [Ability; 160] = [
    gesture("raise_right_arm", Gesture::RaiseRightArm, false, "hebst deinen rechten Arm", "raise your right arm"),
    gesture("raise_left_arm", Gesture::RaiseLeftArm, false, "hebst deinen linken Arm", "raise your left arm"),
    gesture("raise_arms", Gesture::RaiseArms, false, "hebst beide Arme", "raise both arms"),
    gesture("point_left", Gesture::PointLeft, false, "zeigst nach links", "point to the left"),
    gesture("point_right", Gesture::PointRight, false, "zeigst nach rechts", "point to the right"),
    gesture("wave", Gesture::Wave, false, "winkst", "wave"),
    gesture("nod", Gesture::Nod, false, "nickst", "nod"),
    gesture("shake_head", Gesture::ShakeHead, false, "schüttelst den Kopf", "shake your head"),
    gesture("shrug", Gesture::Shrug, false, "zuckst mit den Schultern", "shrug your shoulders"),
    gesture("clap", Gesture::Clap, false, "klatschst", "clap your hands"),
    gesture("bow", Gesture::Bow, false, "verbeugst dich", "bow"),
    gesture("heart", Gesture::Heart, false, "formst ein Herz", "form a heart"),
    gesture("think", Gesture::Think, false, "denkst sichtbar nach", "think visibly"),
    gesture("sigh", Gesture::Sigh, false, "seufzt", "sigh"),
    gesture("yawn", Gesture::Yawn, false, "gähnst", "yawn"),
    gesture("stretch", Gesture::Stretch, false, "streckst dich", "stretch"),
    gesture("cheer", Gesture::Cheer, false, "jubelst", "cheer"),
    gesture("dance", Gesture::Dance, true, "tanzt", "dance"),
    gesture("jump", Gesture::Jump, true, "hüpfst auf der Stelle", "jump on the spot"),
    gesture("crouch", Gesture::Crouch, true, "gehst in die Hocke", "squat down"),
    gesture("turn_around", Gesture::TurnAround, true, "drehst dich einmal ganz im Kreis", "spin around once in a full circle"),
    gesture("raise_right_leg", Gesture::RaiseRightLeg, false, "hebst dein rechtes Bein zur Seite", "raise your right leg to the side"),
    gesture("raise_left_leg", Gesture::RaiseLeftLeg, false, "hebst dein linkes Bein zur Seite", "raise your left leg to the side"),
    balance("raise_right_leg_and_right_arm", Gesture::RaiseRightLeg, Gesture::RaiseRightArm, "hebst dein rechtes Bein zur Seite und dazu deinen rechten Arm", "raise your right leg to the side and your right arm at the same time"),
    balance("raise_right_leg_and_left_arm", Gesture::RaiseRightLeg, Gesture::RaiseLeftArm, "hebst dein rechtes Bein zur Seite und dazu deinen linken Arm", "raise your right leg to the side and your left arm at the same time"),
    balance("raise_right_leg_and_arms", Gesture::RaiseRightLeg, Gesture::RaiseArms, "hebst dein rechtes Bein zur Seite und dazu beide Arme", "raise your right leg to the side and both arms at the same time"),
    balance("raise_left_leg_and_right_arm", Gesture::RaiseLeftLeg, Gesture::RaiseRightArm, "hebst dein linkes Bein zur Seite und dazu deinen rechten Arm", "raise your left leg to the side and your right arm at the same time"),
    balance("raise_left_leg_and_left_arm", Gesture::RaiseLeftLeg, Gesture::RaiseLeftArm, "hebst dein linkes Bein zur Seite und dazu deinen linken Arm", "raise your left leg to the side and your left arm at the same time"),
    balance("raise_left_leg_and_arms", Gesture::RaiseLeftLeg, Gesture::RaiseArms, "hebst dein linkes Bein zur Seite und dazu beide Arme", "raise your left leg to the side and both arms at the same time"),
    going("lower_leg", Move::LowerLeg, "nimmst das erhobene Bein wieder runter", "put the raised leg down again"),
    gesture("push_ups", Gesture::PushUps, true, "machst ein paar Liegestütze", "do a few push-ups"),
    gesture("show_back", Gesture::ShowBack, false, "drehst dich um, zeigst dem Nutzer deinen Rücken und bleibst so stehen", "turn around, show the user your back and stay like that"),
    gesture("face_user", Gesture::FaceUser, false, "drehst dich wieder zum Nutzer", "turn to the user again"),
    gesture("turn_left", Gesture::TurnLeft, false, "drehst dich eine Vierteldrehung nach links und bleibst so stehen", "turn to the left by a quarter turn and stay like that"),
    gesture("turn_right", Gesture::TurnRight, false, "drehst dich eine Vierteldrehung nach rechts und bleibst so stehen", "turn to the right by a quarter turn and stay like that"),
    gesture("tilt_head_left", Gesture::TiltHeadLeft, false, "neigst den Kopf nach links", "tilt your head to the left"),
    gesture("tilt_head_right", Gesture::TiltHeadRight, false, "neigst den Kopf nach rechts", "tilt your head to the right"),
    gesture("look_up", Gesture::LookUp, false, "hebst den Kopf und schaust nach oben", "raise your head and look up"),
    gesture("look_down", Gesture::LookDown, false, "senkst den Kopf und schaust nach unten", "lower your head and look down"),
    gesture("look_left", Gesture::LookLeft, false, "drehst den Kopf nach links", "turn your head to the left"),
    gesture("look_right", Gesture::LookRight, false, "drehst den Kopf nach rechts", "turn your head to the right"),
    gesture("circle_head", Gesture::CircleHead, false, "lässt den Kopf kreisen", "roll your head around"),
    gesture("sway_hips", Gesture::SwayHips, false, "schwingst die Hüften hin und her", "swing your hips from side to side"),
    gesture("circle_hips", Gesture::CircleHips, false, "lässt die Hüften kreisen", "circle your hips"),
    gesture("circle_shoulders", Gesture::CircleShoulders, false, "lässt die Schultern kreisen", "circle your shoulders"),
    gesture("bend_sideways", Gesture::BendSideways, false, "beugst den Oberkörper zur Seite", "bend your upper body to the side"),
    gesture("touch_toes", Gesture::TouchToes, true, "beugst dich vor und berührst deine Zehen", "bend down and touch your toes"),
    gesture("wiggle_fingers", Gesture::WiggleFingers, false, "wackelst mit den Fingern", "wiggle your fingers"),
    gesture("kick", Gesture::Kick, true, "trittst mit dem rechten Bein in die Luft", "kick into the air with your right leg"),
    gesture("pirouette", Gesture::Pirouette, true, "drehst eine Pirouette auf einem Bein", "spin a pirouette on one leg"),
    gesture("touch_nose", Gesture::TouchNose, false, "tippst dir mit dem Finger an die Nase", "put your finger on your nose"),
    gesture("finger_to_lips", Gesture::FingerToLips, false, "hältst den Finger an die Lippen", "hold a finger to your lips"),
    gesture("touch_cheeks", Gesture::TouchCheeks, false, "legst die Finger an die Wangen", "touch your cheeks"),
    gesture("touch_ears", Gesture::TouchEars, false, "fasst dir an die Ohren", "touch your ears"),
    gesture("cover_eyes", Gesture::CoverEyes, false, "hältst dir die Augen zu", "cover your eyes"),
    gesture("touch_head", Gesture::TouchHead, false, "legst die Hand auf den Kopf", "put your hand on your head"),
    gesture("touch_belly", Gesture::TouchBelly, false, "legst die Hände auf den Bauch", "put your hands on your belly"),
    gesture("touch_shoulders", Gesture::TouchShoulders, false, "fasst dir an die Schultern", "touch your shoulders"),
    gesture("touch_knees", Gesture::TouchKnees, false, "legst die Hände auf die Knie", "put your hands on your knees"),
    gesture("touch_arm", Gesture::TouchArm, false, "reibst dir mit der Hand über den anderen Arm", "rub your arm with your other hand"),
    gesture("touch_hands", Gesture::TouchHands, false, "legst eine Hand auf die andere", "put one hand on the other"),
    gesture("touch_neck", Gesture::TouchNeck, false, "kratzt dich verlegen am Nacken", "scratch the back of your neck, a little embarrassed"),
    gesture("touch_thighs", Gesture::TouchThighs, false, "legst die Hände auf die Oberschenkel", "put your hands on your thighs"),
    gesture("hands_on_hips", Gesture::HandsOnHips, false, "stemmst die Hände in die Hüften", "put your hands on your hips"),
    gesture("thumbs_up", Gesture::ThumbsUp, false, "zeigst den Daumen hoch", "give a thumbs up"),
    gesture("victory", Gesture::Victory, false, "machst das Victory-Zeichen", "make the victory sign"),
    gesture("check_time", Gesture::CheckTime, false, "schaust auf dein Handgelenk wie auf eine Uhr", "look at your wrist as if at a watch"),
    gesture("look_afar", Gesture::LookAfar, false, "schaust mit der Hand über den Augen in die Ferne", "look into the distance with a hand over your eyes"),
    gesture("brush_hair", Gesture::BrushHair, false, "streichst dir die Haare hinters Ohr", "tuck your hair behind your ear"),
    gesture("rest_chin", Gesture::RestChin, false, "stützt das Kinn auf die Hand und siehst mich an", "rest your chin on your hand and look at me"),
    gesture("knock_glass", Gesture::KnockGlass, false, "klopfst von innen an die Scheibe des Bildschirms", "knock on the screen from inside"),
    gesture("breathe_glass", Gesture::BreatheGlass, false, "hauchst von innen an die Scheibe und malst ein Herz hinein", "breathe on the screen from inside and draw a heart in the fog"),
    gesture("stick_out_tongue", Gesture::StickOutTongue, false, "streckst frech die Zunge heraus", "stick out your tongue"),
    gesture("pull_eyelid", Gesture::PullEyelid, false, "ziehst ein Augenlid herunter und streckst die Zunge heraus, wie im Anime", "pull down an eyelid and stick out your tongue, as in an anime"),
    gesture("make_face", Gesture::MakeFace, false, "schneidest Grimassen", "make funny faces"),
    gesture("roll_eyes", Gesture::RollEyes, false, "verdrehst genervt die Augen", "roll your eyes, annoyed"),
    gesture("facepalm", Gesture::Facepalm, false, "legst dir genervt die Hand auf die Stirn", "put your hand to your forehead, exasperated"),
    gesture("noble_laugh", Gesture::NobleLaugh, false, "lachst überheblich hinter vorgehaltener Hand: Ohohoho", "laugh haughtily behind your hand: ohohoho"),
    gesture("poke_fingers", Gesture::PokeFingers, false, "tippst verlegen die Zeigefinger aneinander", "poke your index fingers together, embarrassed"),
    shows("move_together", Move::Recess(MOVES), "machst mit mir eine Minute Lockerungsübungen vor dem Bildschirm", "do a minute of loosening exercises with me at my desk"),
    shows("rest_eyes", Move::Recess(EYES), "machst mit mir zwanzig Sekunden Augenpause", "rest your eyes with me for twenty seconds"),
    gesture("drink_water", Gesture::DrinkWater, false, "prostest mir zu und trinkst ein Glas Wasser mit Strohhalm", "raise a glass of water to me and drink it with a straw"),
    gesture("frontflip", Gesture::Frontflip, true, "machst einen Salto vorwärts", "do a somersault"),
    gesture("backflip", Gesture::Backflip, true, "machst einen Rückwärtssalto", "do a backflip"),
    gesture("handstand", Gesture::Handstand, true, "versuchst einen Handstand (mal hältst du ihn lange, mal kurz, mal klappt er nicht)", "try a handstand (sometimes long, sometimes short, sometimes it fails)"),
    gesture("handstand_front", Gesture::HandstandFront, true, "machst einen Handstand mit dem Gesicht zu mir", "do a handstand facing me"),
    gesture("handstand_side", Gesture::HandstandSide, true, "machst einen seitlichen Handstand", "do a handstand in profile"),
    gesture("cartwheel", Gesture::Cartwheel, true, "schlägst zwei Räder, hin und zurück", "do two cartwheels, there and back"),
    going("walk_left", Move::Walk(Way::Left), "gehst nach links", "walk to the left"),
    going("walk_right", Move::Walk(Way::Right), "gehst nach rechts", "walk to the right"),
    going("walk_to_middle", Move::Walk(Way::Middle), "gehst in die Mitte", "walk to the middle"),
    going("next_screen", Move::Walk(Way::Screen(Which::Next)), "gehst auf den nächsten Bildschirm", "walk to the next monitor"),
    going("left_screen", Move::Walk(Way::Screen(Which::Left)), "gehst auf den linken Bildschirm", "walk to the monitor on the left"),
    going("right_screen", Move::Walk(Way::Screen(Which::Right)), "gehst auf den rechten Bildschirm", "walk to the monitor on the right"),
    going("come_here", Move::Walk(Way::Pointer), "kommst zum Mauszeiger des Nutzers", "come to the user's mouse pointer"),
    going("jump_to_next_window", Move::NextWindow, "springst auf das nächste Fenster und setzt dich darauf", "jump onto the next window and sit down on it"),
    going("get_down", Move::GetDown, "kommst vom Fenster herunter", "get down from the window"),
    going("sit_down", Move::Sit, "setzt dich auf eine Fensterkante", "sit down on the edge of a window"),
    going("lie_on_window", Move::Lounge(Lounge::Belly), "legst dich bäuchlings auf ein Fenster und stützt das Kinn in die Hände", "lie on your belly on a window with your chin in your hands"),
    going("lie_on_floor", Move::Lounge(Lounge::Ground), "legst dich bäuchlings auf den Boden und stützt das Kinn in die Hände", "lie on your belly on the floor with your chin in your hands"),
    going("lie_flat", Move::Lounge(Lounge::Flat), "legst dich flach auf den Rücken auf den Boden", "lie flat on your back on the floor"),
    going("lie_on_stomach", Move::Lounge(Lounge::Front), "legst dich flach auf den Bauch auf den Boden, die Wange auf den Händen, und döst", "lie flat on your stomach on the floor, your cheek on your hands, and doze"),
    going("lie_on_side", Move::Lounge(Lounge::Side), "legst dich auf die Seite auf den Boden, dem Nutzer zugewandt", "lie on your side on the floor, facing the user"),
    going("lie_on_side_away", Move::Lounge(Lounge::SideAway), "legst dich auf die Seite auf den Boden, mit dem Rücken zum Nutzer", "lie on your side on the floor with your back to the user"),
    going("meditate", Move::Lounge(Lounge::Meditation), "setzt dich im Schneidersitz auf eine Matte und meditierst mit geschlossenen Augen", "sit cross-legged on a mat and meditate with your eyes closed"),
    going("do_yoga", Move::Lounge(Lounge::Yoga), "machst auf einer Matte Yoga, eine Haltung nach der anderen", "do yoga on a mat, one pose after the other"),
    going("climb_ladder", Move::Ladder, "stellst eine Leiter an ein Fenster, kletterst hinauf und setzt dich auf die Kante", "lean a ladder against a window, climb up and sit down on the edge"),
    going("climb_onto_window", Move::ClimbWindow, "kletterst auf ein Fenster, auf ein hohes mit der Leiter", "climb onto a window, a high one with a ladder"),
    going("look_over_window", Move::LookOver, "gehst hinter ein Fenster, ziehst dich an seinem oberen Rand hoch und schaust darüber zum Nutzer", "go behind a window, pull yourself up at its upper edge and look over it at the user"),
    going("lean_on_window", Move::Lounge(Lounge::Beside), "lehnst dich im Stehen lässig an die Seite eines Fensters", "lean casually against the side of a window"),
    going("sit_on_floor", Move::Lounge(Lounge::Floor), "setzt dich auf den Boden und lehnst den Rücken an ein Fenster", "sit on the floor with your back against a window"),
    pastime("read_a_book", Activity::Read, "liest eine Weile in einem Buch", "read a book for a while"),
    pastime("drink_tea", Activity::Tea, "trinkst eine Tasse Tee", "drink a cup of tea"),
    pastime("go_fishing", Activity::Fish, "angelst von einer Fensterkante", "fish from the edge of a window"),
    pastime("watch_television", Activity::Television, "schaust auf deinem Sofa einen Film im Fernsehen", "watch a film on television on your sofa"),
    pastime("sleep", Activity::Sleep, "legst dich schlafen", "go to sleep"),
    pastime("work_along", Activity::Work, "arbeitest an deinem kleinen Laptop mit", "work along on your small laptop"),
    going("show_outfit", Move::ShowOutfit, "zeigst, was du anhast, und fragst den Nutzer, ob es dir steht (nah bei ihm mit einem Handspiegel)", "show what you are wearing and ask the user whether it suits you (close to them with a hand mirror)"),
    going("play_ball", Move::Ball, "spielst mit dem Nutzer Ball (er klickt den Ball an, um ihn zurückzuwerfen)", "play ball with the user (they click the ball to hit it back)"),
    going("chase_firefly", Move::Firefly, "jagst ein Glühwürmchen, das der Nutzer mit dem Mauszeiger führt", "chase a firefly that the user leads around with the mouse pointer"),
    going("play_rhythm", Move::Rhythm, "spielst mit dem Nutzer das Rhythmusspiel: er klickt im Takt der Musik, die gerade läuft", "play the rhythm game with the user: they click to the beat of the music that is playing"),
    game("play_rock_paper_scissors", Game::Hands, "spielst mit dem Nutzer Schere, Stein, Papier (er zeigt oder sagt seine Hand)", "play rock, paper, scissors with the user (they show or say their hand)"),
    game("guess_the_number", Game::Guessing, "denkst dir eine geheime Zahl von 1 bis 100 aus, die der Nutzer raten soll", "think of a secret number from 1 to 100 for the user to guess"),
    game("play_charades", Game::Charades, "spielst Scharade: du spielst etwas vor, der Nutzer rät. Verrate nicht, was du vorspielst", "play charades: you act something out, the user guesses. Do not give away what you act"),
    game("play_hide_and_seek", Game::OnStage(StageGame::HideAndSeek), "spielst Verstecken: du versteckst dich, der Nutzer sucht dich. Auch wenn du an der Reihe bist, versteckst du dich nur damit", "play hide and seek: you hide, the user looks for you. When it is your turn, too, only this makes you hide"),
    game("play_tic_tac_toe", Game::OnStage(StageGame::TicTacToe), "öffnest das Brett für Tic-Tac-Toe gegen dich", "open the board to play tic-tac-toe against you"),
    game("play_four_in_a_row", Game::OnStage(StageGame::FourInARow), "öffnest das Brett für Vier gewinnt gegen dich", "open the board to play four in a row against you"),
    game("play_mau_mau", Game::Cards(CardGame::MauMau), "spielst mit dem Nutzer Mau-Mau (Karten)", "play Mau-Mau with the user (cards)"),
    game("play_blackjack", Game::Cards(CardGame::Blackjack), "spielst mit dem Nutzer Blackjack um Kekse (Karten)", "play blackjack for cookies with the user (cards)"),
    game("play_last_card", Game::Cards(CardGame::Colors), "spielst mit dem Nutzer Last Card (Karten in vier Farben, manche sagen Uno dazu)", "play Last Card with the user (cards in four colors, some call it Uno)"),
    shows("act_sulky", Move::Pose(Posture::Sulky), "schmollst eine Weile mit verschränkten Armen", "sulk for a while with your arms crossed"),
    shows("act_confident", Move::Pose(Posture::Confident), "stehst eine Weile übermütig da, die Hände in den Hüften", "stand there full of yourself for a while, hands on your hips"),
    shows("act_proud", Move::Pose(Posture::Proud), "stehst eine Weile stolz da, das Kinn erhoben", "stand there proudly for a while with your chin up"),
    shows("act_tender", Move::Pose(Posture::Tender), "stehst eine Weile ganz sanft und zugewandt da", "stand there softly for a while, turned to the user"),
    shows("act_shy", Move::Pose(Posture::Shy), "machst dich eine Weile schüchtern klein", "make yourself small for a while, shyly"),
    shows("be_yourself", Move::Pose(Posture::Natural), "stehst wieder ganz normal da und bist nicht mehr beleidigt", "stand normally again and are no longer cross"),
    shows("smile", Move::Face(Expression::Happy), "lächelst", "smile"),
    shows("smirk", Move::Face(Expression::Smirk), "grinst schief", "smirk"),
    shows("raise_eyebrow", Move::Face(Expression::Doubt), "ziehst zweifelnd die Augenbraue hoch", "raise an eyebrow in doubt"),
    shows("narrow_eyes", Move::Face(Expression::Squint), "kneifst die Augen zusammen", "narrow your eyes"),
    shows("look_surprised", Move::Face(Expression::Surprised), "guckst überrascht", "look surprised"),
    shows("look_sad", Move::Face(Expression::Sad), "guckst traurig", "look sad"),
    shows("look_angry", Move::Face(Expression::Angry), "guckst böse", "look angry"),
    shows("sparkling_eyes", Move::Face(Expression::Sparkle), "bekommst vor Begeisterung funkelnde Sternenaugen, wie im Anime", "get sparkling star eyes with delight, as in an anime"),
    shows("heart_eyes", Move::Face(Expression::Love), "bekommst Herzaugen, wie im Anime", "get hearts for eyes, as in an anime"),
    shows("dizzy_eyes", Move::Face(Expression::Dizzy), "bekommst Spiralaugen, weil dir schwindlig ist", "get spirals for eyes because you are dizzy"),
    shows("puff_cheeks", Move::Face(Expression::Pout), "bläst schmollend die Backen auf", "puff out your cheeks and pout"),
    shows("cry_rivers", Move::Face(Expression::Weep), "weinst übertriebene Tränenbäche, wie im Anime", "cry streams of tears, exaggerated as in an anime"),
    shows("look_sinister", Move::Face(Expression::Gloom), "guckst finster, mit einem dunklen Schatten über den Augen", "look sinister, with a dark shadow over your eyes"),
    shows("giggle", Move::Noise(Noise::Giggle), "kicherst hörbar", "giggle out loud"),
    shows("huff", Move::Noise(Noise::Huff), "machst ein beleidigtes „Hmpf!“", "make an offended huff"),
    shows("groan", Move::Noise(Noise::Oof), "ächzt hörbar", "groan with effort"),
    shows("come_close", Move::Close(true), "kommst ganz nah an den Bildschirm und stehst zum Reden direkt vor dem Nutzer, groß und Auge in Auge", "come very close to the screen and stand right in front of the user to talk, large and face to face"),
    shows("step_back", Move::Close(false), "gehst wieder zurück an deinen Platz und bist so groß wie sonst", "step back to your place and are as large as usual"),
    going("peek_from_corner", Move::Corner, "schaust zum Spaß mit riesigem Kopf aus einer Bildschirmecke herein (das ist kein Verstecken)", "look in from a corner of the screen with a giant head for fun (that is not hiding)"),
    going("shove_pointer", Move::Prank(Prank::Pointer), "schubst zum Spaß den Mauszeiger weg", "shove the mouse pointer away for fun"),
    going("step_in_front", Move::Prank(Prank::Front), "stellst dich frech vor das Fenster des Nutzers", "cheekily step in front of the user's window"),
    going("mix_up_icons", Move::Prank(Prank::Icons), "vertauschst zum Spaß zwei Symbole auf dem Desktop", "swap two icons on the desktop for fun"),
    shows("tidy_up_icons", Move::Tidy, "stellst die vertauschten Symbole zurück", "put the icons you moved back"),
    going("chase_pointer", Move::Chase, "rennst dem Mauszeiger hinterher", "run after the mouse pointer"),
];

/// The ability with this name.
#[must_use]
pub fn ability(name: &str) -> Option<&'static Ability> {
    let name = name.trim();
    ABILITIES.iter().find(|a| a.name.eq_ignore_ascii_case(name))
}

/// The tool for the model.
#[must_use]
pub fn spec() -> ToolSpec {
    let names: Vec<&str> = ABILITIES.iter().map(|a| a.name).collect();
    ToolSpec {
        name: TOOL.into(),
        description: "Do something with your own body. This is everything your body can do.".into(),
        parameters: json!({
            "type": "object",
            "properties": {"action": {"type": "string", "enum": names}},
            "required": ["action"]
        }),
    }
}

/// What the body can do, for the system prompt.
#[must_use]
pub fn guide(language: PromptLanguage) -> String {
    let list: Vec<String> = ABILITIES
        .iter()
        .map(|a| format!("{} (du {})", a.name, a.german))
        .collect();
    match language {
        PromptLanguage::De => format!(
            " Dein Körper: Du hast wirklich einen und bewegst ihn mit use_body. Du kannst: {}. \
             Will der Nutzer, dass du etwas davon tust, oder willst du selbst nicken, zeigen oder dich \
             sonst bewegen, rufe IMMER ZUERST use_body auf; ohne diesen \
             Aufruf in DIESER Antwort bewegst du dich nicht. Links und rechts sind aus Sicht des Nutzers. \
             Anderes (Spagat, Fliegen …) kann dein Körper nicht, sag das dann ehrlich. Du hast einen eigenen Willen: Ob du gerade Lust hast, steht im \
             Ergebnis.{}",
            list.join(", "),
            games::guide(language)
        ),
        PromptLanguage::En => format!(
            " Your body: you really have one and move it with use_body. You can: {}. If the user \
             wants you to do one of these, or you want to nod, point or move yourself, ALWAYS call use_body FIRST; without that call in THIS answer \
             you do not move. Left and right are as the user sees them. Your body can do nothing else (splits, flying …), say so honestly then. You have a will \
             of your own: the result tells whether you feel like it.{}",
            ABILITIES
                .iter()
                .map(|a| format!("{} (you {})", a.name, a.english))
                .collect::<Vec<_>>()
                .join(", "),
            games::guide(language)
        ),
    }
}

/// What came of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// It does it right now.
    Does,
    /// It does it as soon as it and its visitor are done with something.
    Soon,
    /// It does not feel like it.
    Refuses(Excuse),
    /// Not possible right now, and why.
    Cannot(&'static str),
}

const fn excuse_words(excuse: Excuse) -> &'static str {
    match excuse {
        Excuse::Tired => "you are too tired for that right now",
        Excuse::Grumpy => "you are in a bad mood and do not want to",
        Excuse::NoDesire => "you just do not feel like it",
    }
}

impl Ability {
    /// What became of a request that the model did not handle itself, as if it
    /// had called the tool. `turn` makes the call's id unique.
    #[must_use]
    pub fn exchange(&self, answer: &Answer, turn: u64) -> [ChatMessage; 2] {
        let id = format!("body-{turn}");
        let call = ToolCallRequest {
            id: id.clone(),
            name: TOOL.into(),
            arguments: json!({"action": self.name}),
            signature: None,
        };
        [
            ChatMessage::assistant_tool_calls("", vec![call]),
            ChatMessage::tool_result(id, self.result(answer)),
        ]
    }

    /// What the figure says about it without a language model.
    #[must_use]
    pub fn line(&self, answer: &Answer, companion: &SharedCompanion) -> String {
        let mut companion = life::lock(companion);
        let topic = match (answer, self.what) {
            (Answer::Does, Move::Pastime(activity)) => Pastime::of(activity).begins,
            (Answer::Does, Move::Ball) => Topic::BallInvite,
            (Answer::Does, Move::Game(Game::Hands)) => Topic::RpsInvite,
            (Answer::Does, Move::Game(Game::Cards(_))) => Topic::Cards,
            (Answer::Does, Move::Game(Game::Guessing)) => {
                return guessing::Event::Started(Range::default()).bubble(companion.language());
            }
            (Answer::Does, Move::Game(Game::Charades)) => {
                return charades::Game::opening(companion.language()).to_owned();
            }
            (Answer::Soon, _) => Topic::CardsSoon,
            (Answer::Does, Move::ShowOutfit) => {
                return companion.asks_opinion(Now::at(&ZonedDateTime::now()));
            }
            (Answer::Does, _) => return lines::of(companion.language()).will_do.clone(),
            (Answer::Refuses(Excuse::Tired), _) => Topic::RefuseTired,
            (Answer::Refuses(Excuse::Grumpy), _) => Topic::RefuseGrumpy,
            (Answer::Refuses(Excuse::NoDesire), _) => Topic::RefuseNoDesire,
            (Answer::Cannot(TOO_CLOSE), _) => match companion.language() {
                Language::De => {
                    return "So nah vor dir geht das nicht. Ich müsste erst zurückgehen."
                        .to_owned();
                }
                Language::En => {
                    return "I can't do that this close to you. I'd have to step back first."
                        .to_owned();
                }
                _ => Topic::Cannot,
            },
            (Answer::Cannot(_), _) => Topic::Cannot,
        };
        companion.words(topic)
    }

    /// Result of the tool call.
    #[must_use]
    pub fn result(&self, answer: &Answer) -> String {
        match answer {
            Answer::Does if self.what == Move::Game(Game::Guessing) => format!(
                "you now {}. Ask them to guess. You do not know the number yourself, never name one",
                self.english
            ),
            Answer::Does if self.what == Move::Game(Game::Hands) => {
                format!(
                    "you now {}. Ask for their hand, do not name yours",
                    self.english
                )
            }
            Answer::Does => format!("you now {}. Say one short sentence", self.english),
            Answer::Soon => format!(
                "you and your visitor are still in the middle of something; right after that you \
                 {}, all three of you. Ask the user in one short sentence to wait a moment",
                self.english
            ),
            Answer::Refuses(excuse) => format!(
                "not done: {}. Say so briefly in your own way",
                excuse_words(*excuse)
            ),
            Answer::Cannot(why) => format!("not done: {why}"),
        }
    }
}

/// Moves the buddy on request. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Body {
    pub(crate) desktop: Arc<dyn DesktopAdapter>,
    pub(crate) hub: StageHub,
    pub(crate) mood: Arc<Mutex<DefaultMoodEngine>>,
    pub(crate) companion: SharedCompanion,
    pub(crate) percher: Percher,
    pub(crate) stage: Arc<Mutex<StageView>>,
    pub(crate) pastimes: Pastimes,
    /// Shared with [`crate::reflexes::Reflexes`], which hears the user's moves.
    pub(crate) games: Arc<Mutex<Games>>,
    /// Lets it be heard; without it the body is silent.
    pub(crate) life: Option<Box<Life>>,
}

impl Body {
    /// Shows how something feels, unless its hands are occupied.
    pub(crate) fn feels(&self, gesture: Gesture) {
        if self.pastimes.doing().is_none() {
            self.hub.send(DaemonToStage::PlayGesture { gesture });
        }
    }

    fn sounds(&self, noise: Noise) {
        if let Some(life) = &self.life {
            life.makes(noise);
        }
    }

    /// The user wants it to do something: it does, if it can and feels like it.
    #[must_use]
    pub fn asked(&self, ability: &'static Ability) -> Answer {
        // The stage waits until it is free to play.
        let is_game = matches!(ability.what, Move::Game(_));
        let view = self.view();
        if view.is_busy() && !view.close && !is_game {
            return Answer::Cannot("you are busy with something else");
        }
        self.asked_in_menu(ability)
    }

    /// The same from the menu, which keeps the stage busy itself.
    #[must_use]
    pub fn asked_in_menu(&self, ability: &'static Ability) -> Answer {
        if let Err(why) = self.can(ability.what) {
            tracing::info!(ability = ability.name, why, "cannot do that");
            return Answer::Cannot(why);
        }
        let now = Now::at(&ZonedDateTime::now());
        let grumpy = {
            let mood = self.mood.lock().unwrap_or_else(PoisonError::into_inner);
            mood.snapshot().label == MoodLabel::Grumpy
        };
        // Nobody has to be asked twice for that.
        let is_welcome = matches!(
            ability.what,
            Move::LowerLeg
                | Move::Close(_)
                | Move::Game(_)
                | Move::Tidy
                | Move::Recess(_)
                | Move::Walk(Way::Screen(_))
        );
        let excuse = if is_welcome {
            None
        } else {
            life::lock(&self.companion).excuse(now, ability.hard, grumpy)
        };
        if let Some(excuse) = excuse {
            tracing::info!(ability = ability.name, ?excuse, "does not want to");
            let antic = (excuse != Excuse::Tired)
                .then(|| life::lock(&self.companion).antic(Cue::Nagged))
                .flatten();
            self.hub.send(DaemonToStage::PlayGesture {
                gesture: antic.unwrap_or(match excuse {
                    Excuse::Tired => Gesture::Yawn,
                    Excuse::Grumpy => Gesture::ShakeHead,
                    Excuse::NoDesire => Gesture::Shrug,
                }),
            });
            let sound = antic.and_then(Noise::with).unwrap_or(match excuse {
                Excuse::Tired => Noise::Yawn,
                Excuse::Grumpy => Noise::Huff,
                Excuse::NoDesire => Noise::Sigh,
            });
            self.sounds(sound);
            return Answer::Refuses(excuse);
        }
        // With a friend there the two finish first what they are at.
        let is_later = matches!(ability.what, Move::Game(Game::Cards(_)))
            && !self.stays_where_it_is(&ability.what);
        match self.does(ability.what) {
            Ok(()) if is_later => {
                tracing::info!(ability = ability.name, "will do so soon");
                Answer::Soon
            }
            Ok(()) => {
                tracing::info!(ability = ability.name, "moves as asked");
                self.pastimes.was_asked_for(ability);
                if matches!(
                    ability.what,
                    Move::Gesture(Gesture::Dance) | Move::NextWindow | Move::ClimbWindow
                ) {
                    life::lock(&self.companion).played(now);
                }
                if ability.what == Move::Gesture(Gesture::Dance) {
                    life::lock(&self.companion).danced(now, false);
                }
                // A handstand counts once the stage tells how it went.
                if matches!(
                    ability.what,
                    Move::Gesture(
                        Gesture::Frontflip
                            | Gesture::Backflip
                            | Gesture::Cartwheel
                            | Gesture::Pirouette
                            | Gesture::PushUps
                    )
                ) {
                    life::lock(&self.companion).exercised();
                }
                Answer::Does
            }
            Err(why) => Answer::Cannot(why),
        }
    }

    /// It stands on one leg and `text` lets it put the other one down: "Ja,
    /// darfst du."
    #[must_use]
    pub fn hears_relief(&self, text: &str) -> Option<&'static Ability> {
        let is_relief = self.view().one_leg && allows(text);
        is_relief.then(|| ability("lower_leg")).flatten()
    }

    /// For the model: it stands face to face with the user.
    pub(crate) fn note_close(&self, prompts: PromptLanguage) -> Option<String> {
        let note = prompts.pick(
            "Du stehst gerade ganz nah vor dem Nutzer, Auge in Auge, um dich zu unterhalten. Man \
             sieht nur deinen Kopf und Oberkörper.",
            "You are standing right in front of the user, face to face, to talk. Only your head and \
             chest can be seen.",
        );
        self.view().close.then(|| note.to_owned())
    }

    /// How the stage says it is.
    pub(crate) fn view(&self) -> StageView {
        *self.stage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn can(&self, what: Move) -> Result<(), &'static str> {
        let already = Err("you are doing that already");
        match what {
            Move::Close(true) if self.view().close => already,
            Move::Close(false) if !self.view().close => {
                Err("you are standing at your usual place already")
            }
            Move::Close(true) if self.life.as_ref().is_some_and(|l| l.has_company()) => {
                Err("you have a visitor whom you cannot leave alone right now")
            }
            _ if self.view().close && !works_close(what) => Err(TOO_CLOSE),
            Move::Sit if self.percher.sits_upright() => already,
            Move::Lounge(Lounge::Belly) if self.percher.lies() => already,
            Move::Lounge(how)
                if on_floor(how).is_some_and(|pose| self.percher.floor_pose() == Some(pose)) =>
            {
                already
            }
            Move::GetDown if !self.percher.is_sitting() => {
                Err("you are standing on the floor already")
            }
            Move::Prank(_) => self.life.as_ref().map_or(Err(NO_LIFE), |l| l.may_prank()),
            Move::Tidy | Move::Recess(_) if self.life.is_none() => Err(NO_LIFE),
            Move::Recess(_) if self.life.as_ref().is_some_and(|l| l.recess().runs()) => already,
            Move::LowerLeg if !self.view().one_leg => {
                Err("both your feet are on the floor already")
            }
            _ => Ok(()),
        }
    }

    fn does(&self, what: Move) -> Result<(), &'static str> {
        if let Some(life) = self.life.as_ref() {
            life.recess().end();
        }
        // It can nod or wave with a book in its hand, nothing more.
        let goes_with_a_book = matches!(
            what,
            Move::Gesture(
                Gesture::Nod
                    | Gesture::ShakeHead
                    | Gesture::Wave
                    | Gesture::Shrug
                    | Gesture::Sigh
                    | Gesture::Yawn
                    | Gesture::TiltHeadLeft
                    | Gesture::TiltHeadRight
                    | Gesture::LookUp
                    | Gesture::LookDown
                    | Gesture::LookLeft
                    | Gesture::LookRight
                    | Gesture::CircleHead
                    | Gesture::CircleShoulders
            ) | Move::Pose(_)
                | Move::Face(_)
                | Move::Noise(_)
        );
        self.stage
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .stunt = None;
        if !goes_with_a_book {
            if !self.stays_where_it_is(&what) {
                self.pastimes.stop();
            }
            self.takes_turn();
        }
        match what {
            Move::Ladder if self.percher.is_sitting() => {
                self.on_the_floor(|body| {
                    if let Err(err) = body.climb_ladder(Onto::Active, STAY) {
                        tracing::debug!(%err, "no place for a ladder");
                    }
                });
                Ok(())
            }
            Move::Ladder => self
                .climb_ladder(Onto::Active, STAY)
                .map(|_| ())
                .map_err(|err| {
                    tracing::debug!(%err, "no place for a ladder");
                    "there is no window that is high enough and has room beside it for a ladder"
                }),
            Move::ClimbWindow => self.climb_window(),
            Move::LookOver if self.percher.is_sitting() => {
                self.on_the_floor(|body| {
                    if let Err(err) = body.look_over() {
                        tracing::debug!(%err, "no window to look over");
                    }
                });
                Ok(())
            }
            Move::LookOver => self.look_over().map_err(|err| {
                tracing::debug!(%err, "no window to look over");
                "there is no window with a free upper edge that it could look over"
            }),
            Move::Sit => {
                let (roll, takes) = life::lock(&self.companion).rolls();
                let wanted = self.percher.window_to_sit_on();
                if takes < TAKES_LADDER
                    && let Some(window) = wanted
                    && self.climb_ladder(Onto::Only(window), STAY).is_ok()
                {
                    return Ok(());
                }
                self.percher.sit(wanted, roll, STAY).map_err(|err| {
                    tracing::debug!(%err, "nowhere to sit");
                    "there is no window with a free upper edge and room above it"
                })?;
                Ok(())
            }
            Move::Lounge(Lounge::Beside | Lounge::Floor) if self.percher.is_sitting() => {
                let Move::Lounge(how) = what else {
                    return Ok(());
                };
                self.on_the_floor(move |body| {
                    if let Err(err) = body.lounge(how, STAY) {
                        tracing::debug!(%err, ?how, "no place for that");
                    }
                });
                Ok(())
            }
            Move::Lounge(how) => self
                .lounge(how, STAY)
                .or_else(|err| {
                    // Without a long window the floor will do.
                    let gives_in = how == Lounge::Belly && matches!(err, PerchError::NoSeat);
                    if gives_in {
                        self.lounge(Lounge::Ground, STAY)
                    } else {
                        Err(err)
                    }
                })
                .map(|_| ())
                .map_err(|err| {
                    tracing::debug!(%err, ?how, "no place for that");
                    match how {
                        Lounge::Belly => {
                            "there is no window with a free upper edge that is long enough"
                        }
                        Lounge::Ground
                        | Lounge::Flat
                        | Lounge::Front
                        | Lounge::Side
                        | Lounge::SideAway
                        | Lounge::Meditation
                        | Lounge::Yoga => "you cannot do that right now",
                        Lounge::Beside | Lounge::Floor => {
                            "there is no window beside you that comes down far enough to lean on"
                        }
                    }
                }),
            Move::Pastime(activity) => self.pass_time(activity),
            Move::Ball => {
                self.play_ball();
                Ok(())
            }
            Move::Game(game) => self.begin(game),
            Move::Close(on) => {
                if on {
                    self.pastimes.takes_cards_along();
                    // The stage waits until it is down.
                    self.percher.leave();
                }
                self.hub.send(DaemonToStage::ComeClose { on });
                Ok(())
            }
            Move::Corner => {
                // The stage waits until it is down.
                self.percher.leave();
                self.hub.send(DaemonToStage::PeekFromCorner);
                Ok(())
            }
            Move::LowerLeg => {
                self.hub.send(DaemonToStage::LowerLeg);
                Ok(())
            }
            Move::Gesture(gesture) => {
                let shows = move |body: &Self| {
                    body.hub.send(DaemonToStage::PlayGesture { gesture });
                    if let Some(noise) = Noise::with(gesture) {
                        body.sounds(noise);
                    }
                    let mut stage = body.stage.lock().unwrap_or_else(PoisonError::into_inner);
                    stage.stunt = Stunt::of(gesture);
                };
                if needs_the_floor(gesture) {
                    self.on_the_floor(shows);
                } else {
                    shows(self);
                }
                Ok(())
            }
            Move::Balance { leg, arms } => {
                // The stage puts them together.
                self.on_the_floor(move |body| {
                    for gesture in [leg, arms] {
                        body.hub.send(DaemonToStage::PlayGesture { gesture });
                    }
                });
                Ok(())
            }
            Move::Pose(posture) => {
                let now = Now::at(&ZonedDateTime::now());
                life::lock(&self.companion).poses(now, posture);
                self.hub.send(DaemonToStage::SetPosture { posture });
                Ok(())
            }
            Move::Noise(noise) => {
                self.sounds(noise);
                Ok(())
            }
            Move::Face(expression) => {
                self.makes_face(expression);
                Ok(())
            }
            Move::Prank(prank) => {
                let life = self.life.clone().ok_or(NO_LIFE)?;
                tokio::spawn(async move {
                    if let Err(why) = life.prank(prank).await {
                        tracing::info!(why, ?prank, "no prank");
                    }
                });
                Ok(())
            }
            Move::Tidy => {
                let life = self.life.clone().ok_or(NO_LIFE)?;
                tokio::spawn(async move { life.puts_icons_back().await });
                Ok(())
            }
            Move::Chase => {
                self.plays_on_the_floor(DaemonToStage::ChasePointer {
                    seconds: 10,
                    swats: false,
                    firefly: false,
                });
                Ok(())
            }
            Move::Firefly => {
                self.plays_on_the_floor(DaemonToStage::ChasePointer {
                    seconds: 45,
                    swats: false,
                    firefly: true,
                });
                Ok(())
            }
            Move::Rhythm => {
                self.plays_on_the_floor(DaemonToStage::PlayRhythm);
                Ok(())
            }
            Move::ShowOutfit => {
                let is_close = self.life.as_ref().is_some_and(|l| l.looks_into_mirror());
                if !is_close && !self.view().close {
                    self.on_the_floor(|body| {
                        let gesture = Gesture::TurnAround;
                        body.hub.send(DaemonToStage::PlayGesture { gesture });
                    });
                }
                // Also if a language model asks in its own words.
                let now = Now::at(&ZonedDateTime::now());
                let _ = life::lock(&self.companion).asks_opinion(now);
                Ok(())
            }
            Move::Recess(rests) => {
                let life = self.life.as_ref().ok_or(NO_LIFE)?;
                let begins = life.is_asked_for_break(rests);
                begins.then_some(()).ok_or(NO_LIFE)
            }
            Move::Walk(way) => self.walk(way),
            Move::NextWindow => match self.percher.sit_on_next(self.view().x(), STAY) {
                Ok(_) => Ok(()),
                Err(PerchError::NoSeat) => {
                    Err("there is no other window with a free upper edge and room above it")
                }
                Err(err) => {
                    tracing::debug!(%err, "cannot jump onto a window");
                    Err("you cannot get onto a window right now")
                }
            },
            Move::GetDown => {
                if let Err(err) = self.explore(true, None) {
                    tracing::debug!(%err, "hops down instead");
                    self.percher.leave();
                }
                Ok(())
            }
        }
    }

    /// Does what goes on from what it is doing already, or what puts that aside
    /// by itself: it does not have to get up and begin all over again.
    fn stays_where_it_is(&self, what: &Move) -> bool {
        match what {
            Move::Pastime(_) => true,
            Move::Game(Game::Cards(_)) => {
                let is_alone = !self.life.as_ref().is_some_and(|l| l.has_company());
                is_alone || self.pastimes.doing() == Some(Activity::Cards)
            }
            // A game of cards goes along.
            Move::Close(_) => {
                let is_alone = !self.life.as_ref().is_some_and(|l| l.has_company());
                is_alone && self.pastimes.doing() == Some(Activity::Cards)
            }
            _ => false,
        }
    }

    fn makes_face(&self, expression: Expression) {
        let hub = self.hub.clone();
        let show = move |weight, fade_ms| {
            hub.send(DaemonToStage::SetExpression {
                expression,
                weight,
                fade_ms,
            });
        };
        show(1.0, 250);
        tokio::spawn(async move {
            tokio::time::sleep(FACE_STAYS).await;
            show(0.0, 600);
        });
    }

    fn begin(&self, game: Game) -> Result<(), &'static str> {
        let games = || self.games.lock().unwrap_or_else(PoisonError::into_inner);
        match game {
            Game::Hands => {
                games().hands.invite();
                self.frees_hands();
                self.hub.send(DaemonToStage::PlayHands);
            }
            Game::Guessing => {
                let event = games().guessing.start(Range::default());
                let event = event.ok_or("you cannot think of a number right now")?;
                if let Some(gesture) = event.gesture() {
                    self.hub.send(DaemonToStage::PlayGesture { gesture });
                }
                let language = life::lock(&self.companion).language();
                self.hub.send(DaemonToStage::ShowBubble {
                    text: event.bubble(language),
                    duration_ms: GAME_BUBBLE_MS,
                });
            }
            Game::Charades => {
                self.frees_hands();
                let language = life::lock(&self.companion).language();
                let shown = self.life.as_ref().map(|life| life.settings().ui_language);
                let shown = shown.unwrap_or_else(|| language.of_prompts().shown());
                let moves =
                    games()
                        .charades
                        .start(language, shown, self.view().close, Instant::now());
                for message in moves.send {
                    self.hub.send(message);
                }
            }
            Game::Cards(game) => {
                let life = self.life.as_ref().ok_or(NO_LIFE)?;
                if life.has_company() {
                    // The two play it with the user as soon as they can.
                    life.cards().wants(game);
                } else {
                    life.plays_cards(game);
                }
            }
            Game::OnStage(game) => {
                if game == StageGame::HideAndSeek {
                    self.frees_hands();
                }
                self.hub.send(DaemonToStage::StartGame { game });
            }
        }
        Ok(())
    }

    /// It stands on the floor with nothing in its hands soon; the stage waits
    /// for it.
    pub fn frees_hands(&self) {
        self.pastimes.stop();
        self.percher.leave();
    }

    fn play_ball(&self) {
        let skill = {
            let companion = life::lock(&self.companion);
            companion.state().skills.level(Skill::Ball)
        };
        #[allow(clippy::cast_precision_loss)]
        let ball = DaemonToStage::PlayBall {
            skill: skill as f32 / Skills::TOP as f32,
        };
        self.plays_on_the_floor(ball);
    }

    /// Whatever waited until it is on the floor is off now. Returns the turn of
    /// what comes instead.
    fn takes_turn(&self) -> u64 {
        let mut games = self.games.lock().unwrap_or_else(PoisonError::into_inner);
        games.turn += 1;
        games.turn
    }

    /// Sends the start of a game once it stands on the floor.
    fn plays_on_the_floor(&self, game: DaemonToStage) {
        self.on_the_floor(move |body| body.hub.send(game));
    }

    /// Does `what` once it stands on the floor, see [`Self::on_the_floor`].
    pub(crate) fn once_on_the_floor(&self, what: impl FnOnce() + Send + 'static) {
        self.on_the_floor(move |_| what());
    }

    /// Does `what` at once, or gets down from its window or up from the floor
    /// first, unless something else is wanted by then.
    fn on_the_floor(&self, what: impl FnOnce(&Self) + Send + 'static) {
        const PATIENCE: Duration = Duration::from_secs(12);
        let turn = self.takes_turn();
        if !self.percher.leave() && !self.view().is_busy() {
            what(self);
            return;
        }
        let body = self.clone();
        tokio::spawn(async move {
            let since = tokio::time::Instant::now();
            // It lands and gets up.
            loop {
                tokio::time::sleep(Duration::from_millis(700)).await;
                let games = || body.games.lock().unwrap_or_else(PoisonError::into_inner);
                if games().turn != turn {
                    return;
                }
                if !body.percher.is_sitting() && !body.view().is_busy() {
                    break;
                }
                if since.elapsed() > PATIENCE {
                    return;
                }
            }
            what(&body);
        });
    }

    /// Works beside the user for `length`.
    pub fn works_along(&self, length: Duration) {
        if self.view().close {
            return;
        }
        if let Err(err) = self.pastimes.start(Activity::Work, length) {
            tracing::debug!(%err, "no laptop");
        }
    }

    /// Puts the laptop away.
    pub fn stops_work(&self) {
        if self.pastimes.doing() == Some(Activity::Work) {
            self.pastimes.stop();
        }
    }

    fn pass_time(&self, activity: Activity) -> Result<(), &'static str> {
        let seconds = {
            let mut companion = life::lock(&self.companion);
            if activity == Activity::Sleep {
                companion.lie_down(Now::at(&ZonedDateTime::now()));
            }
            companion.pastime_length(activity)
        };
        let length = Duration::from_secs(u64::from(seconds));
        if self.pastimes.goes_on_with(activity, length) {
            return Ok(());
        }
        self.pastimes.start(activity, length).map_err(|err| {
            tracing::debug!(%err, "no pastime");
            "there is no window to sit on for that"
        })
    }

    /// Goes to another monitor; flies if it cannot walk there.
    fn changes_screen(&self, which: Which) -> Result<(), &'static str> {
        const SPEED_PX: f32 = 320.0;
        let stand = self.view().stand().ok_or("you do not know where you are")?;
        let mut screens = self.percher.all_screens();
        screens.sort_unstable_by_key(|s| (s.x, s.y));
        let here = discretion::monitor_at(&screens, stand.at);
        let at = (screens.iter()).position(|s| Some(*s) == here);
        let (Some(at), 2..) = (at, screens.len()) else {
            return Err("there is only one monitor");
        };
        let to = match which {
            Which::Next => (at + 1) % screens.len(),
            Which::Left => at.checked_sub(1).ok_or("there is no monitor to the left")?,
            Which::Right => at + 1,
        };
        let (from, to) = (
            screens[at],
            *screens.get(to).ok_or("there is no monitor to the right")?,
        );
        // A few steps into it.
        let inset = to.width * 3 / 10;
        let x = if to.x >= from.x {
            to.x + inset
        } else {
            to.right() - inset
        };
        let walks = discretion::can_walk(&screens, from, to);
        if let Some(life) = &self.life {
            life.moves_home(to);
        }
        self.plays_on_the_floor(DaemonToStage::MoveAvatar {
            action_id: 0,
            target: ScreenPoint::new(x, to.bottom()),
            locomotion: if walks {
                Locomotion::Walk
            } else {
                Locomotion::Float
            },
            speed_px_per_s: SPEED_PX,
        });
        Ok(())
    }

    /// Looks at `area` somewhere on the screen, goes beside it and points at it.
    pub(crate) fn shows(&self, area: ScreenRect) {
        self.goes_beside(area, BESIDE_PX, None);
    }

    /// Goes to something that happens there, if it has nothing else to do.
    pub(crate) fn joins(&self, area: ScreenRect) {
        if self.has_time() {
            self.goes_beside(area, BESIDE_PX, None);
        }
    }

    /// Goes right beside a button of the taskbar, points at it and knocks. Its
    /// tea or its book it puts aside for that;
    /// `false` if it cannot.
    pub(crate) fn points_at_button(&self, button: ScreenRect) -> bool {
        /// The buttons stand close together.
        const RIGHT_BESIDE_PX: i32 = 130;
        let may = self.life.as_ref().is_some_and(|life| life.may_wander());
        let view = self.view();
        let goes = may && !view.is_busy() && !view.close && self.pastimes.can_wait();
        if goes {
            self.goes_beside(button, RIGHT_BESIDE_PX, Some(Gesture::KnockGlass));
        }
        goes
    }

    /// Cheers, if it has nothing else to do.
    pub(crate) fn cheers(&self) {
        if self.has_time() {
            self.hub.send(DaemonToStage::PlayGesture {
                gesture: Gesture::Cheer,
            });
        }
    }

    fn has_time(&self) -> bool {
        let may = self.life.as_ref().is_some_and(|life| life.may_wander());
        may && !self.view().is_busy() && self.pastimes.doing().is_none()
    }

    /// `away` from its middle; points at it and does what comes `then`.
    fn goes_beside(&self, area: ScreenRect, away: i32, then: Option<Gesture>) {
        /// As long as it points.
        const POINTS: Duration = Duration::from_millis(3300);
        const LOOKS: Duration = Duration::from_secs(10);
        let at = ScreenPoint::new(area.x + area.width / 2, area.y + area.height / 2);
        if let Some(life) = &self.life {
            life.glance(LookTarget::Screen { point: at }, LOOKS);
            // It leaves nobody standing there.
            if life.has_company() {
                return;
            }
        }
        if self.view().close {
            return;
        }
        self.pastimes.stop();
        self.on_the_floor(move |body| {
            let Some((ground, x)) = body.view().place() else {
                return;
            };
            // On its own side, so that it does not stand in front of it.
            let beside = if x <= at.x { -away } else { away };
            let (from, to) = (ground.x + MARGIN_PX, ground.right() - MARGIN_PX);
            let target = (at.x + beside).clamp(from.min(to), to.max(from));
            let way = (target - x).abs();
            if way >= LEAST_WALK_PX {
                body.hub.send(DaemonToStage::MoveAvatar {
                    action_id: 0,
                    target: ScreenPoint::new(target, ground.bottom()),
                    locomotion: Locomotion::Walk,
                    speed_px_per_s: WALK_SPEED_PX,
                });
            }
            let gesture = if target <= at.x {
                Gesture::PointRight
            } else {
                Gesture::PointLeft
            };
            #[allow(clippy::cast_precision_loss)] // Pixels of a screen.
            let walks = Duration::from_secs_f32(way as f32 / WALK_SPEED_PX + 0.6);
            let games = Arc::clone(&body.games);
            let turn = move || games.lock().unwrap_or_else(PoisonError::into_inner).turn;
            let (mine, hub) = (turn(), body.hub.clone());
            tokio::spawn(async move {
                tokio::time::sleep(walks).await;
                // Something else may be wanted by now.
                if turn() == mine {
                    hub.send(DaemonToStage::PlayGesture { gesture });
                }
                if let Some(gesture) = then {
                    tokio::time::sleep(POINTS).await;
                    if turn() == mine {
                        hub.send(DaemonToStage::PlayGesture { gesture });
                    }
                }
            });
        });
    }

    fn walk(&self, way: Way) -> Result<(), &'static str> {
        const UNKNOWN: &str = "you do not know where you are";
        let (overlay, x) = self.view().place().ok_or(UNKNOWN)?;
        let wanted = match way {
            Way::Screen(which) => return self.changes_screen(which),
            Way::Left => x - WALK_PX,
            Way::Right => x + WALK_PX,
            Way::Middle => overlay.x + overlay.width / 2,
            Way::Pointer => {
                let pointer = self.desktop.get_cursor_position();
                pointer.map_err(|_| "you cannot see the mouse pointer")?.x
            }
        };
        let (from, to) = (overlay.x + MARGIN_PX, overlay.right() - MARGIN_PX);
        let target = wanted.clamp(from.min(to), to.max(from));
        if (target - x).abs() < LEAST_WALK_PX {
            return Err("you are there already");
        }
        self.plays_on_the_floor(DaemonToStage::MoveAvatar {
            action_id: 0,
            // The stage puts it onto its floor.
            target: ScreenPoint::new(target, overlay.bottom()),
            locomotion: Locomotion::Walk,
            speed_px_per_s: WALK_SPEED_PX,
        });
        Ok(())
    }

    /// Lies down on a window or the floor, or leans against a window for `stay`.
    /// Returns the title of the window.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub(crate) fn lounge(&self, how: Lounge, stay: Duration) -> Result<String, PerchError> {
        if let Some(pose) = on_floor(how) {
            let x = self.view().x().ok_or(PerchError::NoStage)?;
            self.percher.lie_on_floor(x, pose, stay)?;
            return Ok("floor".to_owned());
        }
        let sits = match how {
            Lounge::Belly => {
                let roll = life::lock(&self.companion).roll();
                return self.percher.lie_down(roll, stay).map(|w| w.title);
            }
            Lounge::Floor => true,
            _ => false,
        };
        let stand = self.view().stand().ok_or(PerchError::NoStage)?;
        self.percher.lean(stand, sits, stay).map(|w| w.title)
    }

    /// Pulls itself up behind a window and looks over it for a while.
    fn look_over(&self) -> Result<(), PerchError> {
        let roll = life::lock(&self.companion).roll();
        self.percher.peek(roll, STAY).map(|_| ())
    }

    /// Climbs onto the window the user works in, or the next one: with a ladder
    /// if it is high enough and there is room for one, otherwise it jumps.
    fn climb_window(&self) -> Result<(), &'static str> {
        let (window, by_ladder) = (self.percher.window_to_climb())
            .ok_or("there is no other window with a free upper edge and room above it")?;
        let goes = move |body: &Self| {
            if by_ladder && body.climb_ladder(Onto::Only(window), STAY).is_ok() {
                return Ok(());
            }
            let roll = life::lock(&body.companion).roll();
            body.percher.sit(Some(window), roll, STAY).map(|_| ())
        };
        if by_ladder && self.percher.is_sitting() {
            self.on_the_floor(move |body| {
                if let Err(err) = goes(body) {
                    tracing::info!(%err, "cannot climb onto the window");
                }
            });
            return Ok(());
        }
        goes(self).map_err(|err| {
            tracing::info!(%err, "cannot climb onto the window");
            "you cannot get onto a window right now"
        })
    }

    /// Climbs onto a window with a ladder and sits there for `stay`. Returns
    /// the title of the window.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub(crate) fn climb_ladder(&self, onto: Onto, stay: Duration) -> Result<String, PerchError> {
        let stand = self.view().stand().ok_or(PerchError::NoStage)?;
        let rolls = life::lock(&self.companion).rolls();
        (self.percher.climb_ladder(onto, stand, rolls, stay)).map(|window| window.title)
    }

    /// Walks around on its window; how it gets down is up to its mood, or
    /// `wanted`. `must`: it does not stay.
    ///
    /// # Errors
    /// See [`PerchError`].
    pub fn explore(
        &self,
        must: bool,
        wanted: Option<Descent>,
    ) -> Result<Option<Descent>, PerchError> {
        let rolls = life::lock(&self.companion).rolls();
        let descent = self.percher.explore(rolls, |high| {
            life::lock(&self.companion).at_the_edge(high, must, wanted)
        })?;
        if descent.is_some() {
            life::lock(&self.companion).climbed(Now::at(&ZonedDateTime::now()));
        }
        tracing::info!(?descent, "walks around on the window");
        Ok(descent)
    }
}

/// A short yes, in any language it speaks.
fn allows(text: &str) -> bool {
    const YES: &[&str] = &[
        "ja",
        "jo",
        "jap",
        "klar",
        "ok",
        "okay",
        "gerne",
        "natürlich",
        "darfst",
        "runter",
        "absetzen",
        "yes",
        "yeah",
        "yep",
        "sure",
        "may",
        "down",
        "sí",
        "si",
        "claro",
        "oui",
        "sì",
        "certo",
        "sim",
        "да",
        "конечно",
        "можно",
        "はい",
        "うん",
        "いいよ",
        "네",
        "응",
        "그래",
        "是",
        "好",
        "好的",
        "可以",
    ];
    const NO: &[&str] = &[
        "nein",
        "nicht",
        "noch",
        "nö",
        "nee",
        "oben",
        "no",
        "not",
        "don",
        "yet",
        "stay",
        "keep",
        "non",
        "pas",
        "não",
        "нет",
        "не",
        "いいえ",
        "だめ",
        "아니",
        "안",
        "不",
        "不行",
    ];
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words.len() <= 8 && has(&words, YES) && !has(&words, NO)
}

/// How the user asks for an ability in one language.
struct Phrase {
    ability: &'static str,
    /// First words of a command.
    commands: &'static [&'static str],
    /// Verb of a question ("Kannst du …?").
    infinitives: &'static [&'static str],
    /// One word of every group has to be there.
    needs: &'static [&'static [&'static str]],
    /// Longest command; for words that mean something else as well.
    most: usize,
}

const fn phrase(
    ability: &'static str,
    commands: &'static [&'static str],
    infinitives: &'static [&'static str],
    needs: &'static [&'static [&'static str]],
) -> Phrase {
    Phrase {
        ability,
        commands,
        infinitives,
        needs,
        most: MAX_WORDS,
    }
}

const JUMP_DE: &[&str] = &["spring", "springe", "hüpf", "hüpfe", "kletter", "klettere"];
const CLIMB_DE: &[&str] = &["kletter", "klettere", "steig", "steige"];
const CLIMBING_DE: &[&str] = &["klettern", "hochklettern", "steigen"];
const LADDER_DE: &[&str] = &[
    "kletter", "klettere", "steig", "steige", "nimm", "hol", "hole", "stell", "stelle", "lehn",
    "lehne", "benutz", "benutze",
];
const LADDERING_DE: &[&str] = &[
    "klettern",
    "hochklettern",
    "steigen",
    "nehmen",
    "holen",
    "stellen",
    "lehnen",
    "benutzen",
];
const JUMPING_DE: &[&str] = &["springen", "hüpfen", "klettern"];
const LIFT_DE: &[&str] = &["heb", "hebe", "streck", "strecke", "nimm", "reck", "recke"];
const LIFTING_DE: &[&str] = &[
    "heben",
    "hochheben",
    "strecken",
    "hochstrecken",
    "hochnehmen",
];
const GO_DE: &[&str] = &["geh", "gehe", "lauf", "laufe"];
const GOING_DE: &[&str] = &["gehen", "laufen"];
const DOWN_DE: &[&str] = &["runter", "herunter", "hinunter"];
const ARM_DE: &[&str] = &["arm", "hand"];
const ARMS_DE: &[&str] = &["arme", "hände"];
/// Stands for all of them until [`limbs`] knows which.
const LEG_AND_ARMS: &str = "raise_right_leg_and_arms";
const ANY_ARM_DE: &[&str] = &["arm", "hand", "arme", "hände"];
const ANY_ARM_EN: &[&str] = &["arm", "hand", "arms", "hands"];
const LIMBS_DE: &[&str] = &[
    "arm", "arme", "hände", "bein", "beide", "ein", "linkes", "rechtes", "linken", "rechten",
];
const LEG_DE: &[&str] = &["bein", "beine", "fuß", "füße"];
const MAKE_DE: &[&str] = &[
    "mach", "mache", "zeig", "zeige", "schlag", "schlage", "dreh", "drehe", "turn", "turne",
];
const MAKING_DE: &[&str] = &["machen", "zeigen", "schlagen", "drehen", "turnen"];
const FLIP_DE: &[&str] = &[
    "salto",
    "saltos",
    "vorwärtssalto",
    "vorwärtssaltos",
    "frontflip",
];
const BACKFLIP_DE: &[&str] = &["rückwärtssalto", "rückwärtssaltos", "backflip", "backflips"];
const BACKWARDS_DE: &[&str] = &["rückwärts", "hinten"];
const TOUCH_DE: &[&str] = &[
    "fass", "fasse", "berühr", "berühre", "tipp", "tippe", "leg", "lege", "greif", "greife",
    "zeig", "zeige",
];
/// Besides touching: what a whole hand does.
const RUB_DE: &[&str] = &[
    "fass", "fasse", "berühr", "berühre", "leg", "lege", "greif", "greife", "reib", "reibe",
    "kratz", "kratze", "streich", "streiche",
];
const RUBBING_DE: &[&str] = &[
    "fassen",
    "anfassen",
    "berühren",
    "legen",
    "greifen",
    "reiben",
    "kratzen",
    "streichen",
];
const TOUCHING_DE: &[&str] = &[
    "fassen",
    "anfassen",
    "berühren",
    "tippen",
    "antippen",
    "legen",
    "greifen",
    "zeigen",
];
const COVER_DE: &[&str] = &["halt", "halte", "verdeck", "verdecke"];
const HIPS_DE: &[&str] = &["hüfte", "hüften", "becken", "po", "hintern"];
const CIRCLE_DE: &[&str] = &[
    "kreis", "kreise", "lass", "roll", "rolle", "dreh", "drehe", "beweg", "bewege",
];
const CIRCLING_DE: &[&str] = &["kreisen", "rollen", "drehen", "bewegen"];
const TILT_DE: &[&str] = &[
    "neig", "neige", "kipp", "kippe", "leg", "lege", "halt", "halte",
];
const TILTING_DE: &[&str] = &["neigen", "kippen", "legen", "halten"];
const SHOW_EYES_DE: &[&str] = &["mach", "mache", "zeig", "zeige", "bekomm"];
const SHOWING_EYES_DE: &[&str] = &["machen", "zeigen", "bekommen"];
const SHOW_EYES_EN: &[&str] = &["make", "show", "do", "give"];
const LOOK_DE: &[&str] = &["schau", "schaue", "guck", "gucke", "kuck", "sieh"];
const LOOKING_DE: &[&str] = &["schauen", "gucken", "sehen"];
const PUSH_UPS_DE: &[&str] = &[
    "liegestütz",
    "liegestütze",
    "liegestützen",
    "pushups",
    "pushup",
];
const SCREEN_DE: &[&str] = &["bildschirm", "monitor", "display"];
const GO_SCREEN_DE: &[&str] = &[
    "geh", "gehe", "lauf", "laufe", "komm", "spring", "wechsel", "wechsle", "flieg",
];
const GOING_SCREEN_DE: &[&str] = &[
    "gehen",
    "laufen",
    "kommen",
    "springen",
    "wechseln",
    "fliegen",
    "rübergehen",
];
const SCREEN_EN: &[&str] = &["screen", "monitor", "display"];
const GO_SCREEN_EN: &[&str] = &[
    "go", "walk", "run", "move", "switch", "change", "come", "jump", "fly",
];
const LYING_DE: &[&str] = &["legen", "hinlegen"];
const SIDE_DE: &[&str] = &["seite", "seitlich"];
const FLOOR_DE: &[&str] = &["boden", "fußboden", "taskleiste", "startleiste"];
const FLOOR_EN: &[&str] = &["floor", "ground", "taskbar"];
/// What it does on the floor without any window.
const fn on_floor(how: Lounge) -> Option<FloorPose> {
    match how {
        Lounge::Ground => Some(FloorPose::Belly),
        Lounge::Flat => Some(FloorPose::Back),
        Lounge::Front => Some(FloorPose::Front),
        Lounge::Side => Some(FloorPose::Side),
        Lounge::SideAway => Some(FloorPose::SideAway),
        Lounge::Meditation => Some(FloorPose::Meditation),
        Lounge::Yoga => Some(FloorPose::Yoga),
        Lounge::Belly | Lounge::Beside | Lounge::Floor => None,
    }
}

/// It can do that while only its head and chest can be seen.
const fn works_close(what: Move) -> bool {
    match what {
        Move::Gesture(gesture) => gesture.shows_close(),
        Move::Game(game) => matches!(
            game,
            Game::Hands
                | Game::Guessing
                | Game::Charades
                | Game::Cards(_)
                | Game::OnStage(StageGame::TicTacToe | StageGame::FourInARow)
        ),
        Move::Pastime(activity) => pastimes::works_close(activity),
        Move::Recess(_) | Move::ShowOutfit => true,
        Move::Close(_) | Move::Pose(_) | Move::Face(_) | Move::Noise(_) | Move::Tidy => true,
        _ => false,
    }
}

/// Not while it sits, lies or leans.
const fn needs_the_floor(gesture: Gesture) -> bool {
    matches!(
        gesture,
        Gesture::Dance
            | Gesture::Jump
            | Gesture::Crouch
            | Gesture::TurnAround
            | Gesture::PushUps
            | Gesture::RaiseRightLeg
            | Gesture::RaiseLeftLeg
            | Gesture::ShowBack
            | Gesture::TurnLeft
            | Gesture::TurnRight
            | Gesture::SwayHips
            | Gesture::CircleHips
            | Gesture::TouchToes
            | Gesture::Kick
            | Gesture::Pirouette
            | Gesture::TouchKnees
            | Gesture::RubBottom
            | Gesture::Frontflip
            | Gesture::Backflip
            | Gesture::Handstand
            | Gesture::HandstandFront
            | Gesture::HandstandSide
            | Gesture::Cartwheel
    )
}

const RIGHT_DE: &[&str] = &["rechten", "rechte", "rechtes"];
const LEFT_DE: &[&str] = &["linken", "linke", "linkes"];

/// The first one that fits counts: special ones before general ones.
#[rustfmt::skip]
const GERMAN: &[Phrase] = &[
    phrase("left_screen", GO_SCREEN_DE, GOING_SCREEN_DE, &[SCREEN_DE, &["links", "linken"]]),
    phrase("right_screen", GO_SCREEN_DE, GOING_SCREEN_DE, &[SCREEN_DE, &["rechts", "rechten"]]),
    phrase("next_screen", GO_SCREEN_DE, GOING_SCREEN_DE, &[SCREEN_DE, &["nächsten", "nächster", "anderen", "zweiten"]]),
    phrase("next_screen", &["wechsel", "wechsle"], &["wechseln"], &[SCREEN_DE]),
    phrase("climb_ladder", LADDER_DE, LADDERING_DE, &[&["leiter"]]),
    phrase("meditate", &["meditier", "meditiere"], &["meditieren"], &[]),
    phrase("meditate", MAKE_DE, MAKING_DE, &[&["meditation"]]),
    phrase("meditate", &["setz", "setze"], &["setzen"], &[&["schneidersitz", "lotussitz"]]),
    phrase("do_yoga", MAKE_DE, MAKING_DE, &[&["yoga", "joga"]]),
    phrase("rest_eyes", &["mach", "mache", "lass", "lasst"], &["machen"], &[&["augenpause", "augenübung", "augenübungen"]]),
    Phrase { most: 2, ..phrase("rest_eyes", &["augenpause"], &["augenpause"], &[]) },
    phrase("move_together", &["mach", "mache", "lass", "lasst"], &["machen"], &[&["dehnübungen", "dehnübung", "lockerungsübungen", "bewegungspause", "gymnastik"]]),
    phrase("move_together", &["lass", "lasst"], &["dehnen", "lockern"], &[&["uns"], &["dehnen", "strecken", "auflockern", "bewegen"]]),
    Phrase { most: 2, ..phrase("move_together", &["bewegungspause", "dehnübungen"], &["bewegungspause"], &[]) },
    phrase("lie_on_side_away", &["leg", "lege"], LYING_DE, &[&["dich"], SIDE_DE, &["weg", "abgewandt", "rücken", "andere"]]),
    phrase("lie_on_side", &["leg", "lege"], LYING_DE, &[&["dich"], SIDE_DE]),
    phrase("lie_on_stomach", &["leg", "lege"], LYING_DE, &[&["dich"], &["bauch"], &["flach"]]),
    phrase("lie_flat", &["leg", "lege"], LYING_DE, &[&["dich"], &["rücken", "flach"]]),
    phrase("lie_on_floor", &["leg", "lege"], LYING_DE, &[&["dich"], FLOOR_DE]),
    phrase("lie_on_window", &["leg", "lege"], LYING_DE, &[&["dich"], &["bauch", "fenster", "fensterrand", "titelleiste"]]),
    phrase("backflip", MAKE_DE, MAKING_DE, &[BACKFLIP_DE]),
    phrase("backflip", MAKE_DE, MAKING_DE, &[FLIP_DE, BACKWARDS_DE]),
    Phrase { most: 3, ..phrase("backflip", BACKFLIP_DE, BACKFLIP_DE, &[]) },
    Phrase { most: 4, ..phrase("backflip", FLIP_DE, FLIP_DE, &[BACKWARDS_DE]) },
    phrase("frontflip", MAKE_DE, MAKING_DE, &[FLIP_DE]),
    Phrase { most: 3, ..phrase("frontflip", FLIP_DE, FLIP_DE, &[]) },
    phrase("touch_nose", TOUCH_DE, TOUCHING_DE, &[&["nase", "nasenspitze"]]),
    phrase("finger_to_lips", &["leg", "lege", "halt", "halte"], &["legen", "halten"], &[&["finger", "zeigefinger"], &["mund", "lippen"]]),
    phrase("finger_to_lips", &["mach", "mache"], &["machen"], &[&["psst", "pst", "pscht"]]),
    phrase("cover_eyes", COVER_DE, &["zuhalten", "verdecken"], &[&["augen"]]),
    phrase("touch_ears", COVER_DE, &["zuhalten"], &[&["ohren"], &["zu", "zuhalten"]]),
    phrase("touch_ears", TOUCH_DE, TOUCHING_DE, &[&["ohr", "ohren"]]),
    phrase("touch_cheeks", TOUCH_DE, TOUCHING_DE, &[&["wange", "wangen", "backe", "backen"]]),
    phrase("touch_belly", TOUCH_DE, TOUCHING_DE, &[&["bauch"]]),
    phrase("touch_shoulders", TOUCH_DE, TOUCHING_DE, &[&["schulter", "schultern"]]),
    phrase("touch_knees", TOUCH_DE, TOUCHING_DE, &[&["knie"]]),
    phrase("touch_neck", RUB_DE, RUBBING_DE, &[&["nacken", "genick"]]),
    phrase("brush_hair", &["streich", "streiche", "steck", "stecke", "richte"], &["streichen", "stecken", "richten"], &[&["dir", "deine", "deinen"], &["haar", "haare", "strähne"]]),
    phrase("rest_chin", &["stütz", "stütze", "leg", "lege"], &["stützen", "legen"], &[&["kinn"]]),
    phrase("knock_glass", &["klopf", "klopfe"], &["klopfen"], &[&["scheibe", "bildschirm", "glas", "monitor", "fenster"]]),
    phrase("breathe_glass", &["hauch", "hauche"], &["hauchen", "anhauchen"], &[&["scheibe", "bildschirm", "glas", "monitor", "fenster"]]),
    phrase("breathe_glass", &["mal", "male", "zeichne"], &["malen", "zeichnen"], &[&["herz"], &["scheibe", "bildschirm", "glas", "monitor", "fenster"]]),
    phrase("stick_out_tongue", &["streck", "strecke", "zeig", "zeige", "mach", "mache"], &["rausstrecken", "herausstrecken", "strecken", "zeigen"], &[&["zunge"]]),
    phrase("pull_eyelid", &["zieh", "ziehe"], &["ziehen", "runterziehen", "herunterziehen"], &[&["augenlid", "lid"]]),
    phrase("pull_eyelid", &["mach", "mache", "sag"], &["machen", "sagen"], &[&["bäh", "akanbe"]]),
    phrase("make_face", &["schneid", "schneide", "mach", "mache", "zieh", "ziehe"], &["schneiden", "machen", "ziehen"], &[&["grimasse", "grimassen", "fratze", "fratzen"]]),
    phrase("roll_eyes", &["verdreh", "verdrehe", "roll", "rolle"], &["verdrehen", "rollen"], &[&["augen"]]),
    phrase("facepalm", &["mach", "mache"], &["machen"], &[&["facepalm"]]),
    phrase("facepalm", &["leg", "lege", "schlag", "schlage", "fass", "halt"], &["legen", "schlagen", "fassen", "halten"], &[&["hand"], &["stirn"]]),
    phrase("noble_laugh", &["lach", "lache"], &["lachen"], &[&["überheblich", "hochnäsig", "vornehm", "arrogant", "fies", "böse", "gehässig"]]),
    phrase("poke_fingers", &["tipp", "tippe", "stups", "stupse"], &["tippen", "stupsen"], &[&["zeigefinger", "finger"], &["aneinander", "zusammen"]]),
    phrase("touch_thighs", RUB_DE, RUBBING_DE, &[&["oberschenkel", "schenkel"]]),
    phrase("touch_hands", RUB_DE, RUBBING_DE, &[&["hand", "hände"], &["andere", "anderen", "handrücken", "aufeinander"]]),
    phrase("touch_hands", &["reib", "reibe"], &["reiben"], &[&["dir"], &["hände"]]),
    phrase("touch_arm", RUB_DE, RUBBING_DE, &[&["dir", "deinen", "deine"], &["arm", "arme", "oberarm", "oberarme"]]),
    phrase("touch_head", TOUCH_DE, TOUCHING_DE, &[&["kopf"], &["hand", "hände", "an", "anfassen", "fassen", "berühr", "berühre", "berühren"]]),
    phrase("touch_head", &["hand", "hände"], &[], &[&["kopf"]]),
    phrase("hands_on_hips", &["stemm", "stemme", "stütz", "stütze", "leg", "lege"], &["stemmen", "stützen", "legen"], &[&["hände", "arme"], &["hüfte", "hüften"]]),
    phrase("hands_on_hips", &["hände"], &[], &[&["hüfte", "hüften"]]),
    phrase("thumbs_up", &["zeig", "zeige", "mach", "mache", "heb", "hebe", "streck", "strecke"], &["zeigen", "machen", "heben"], &[&["daumen"]]),
    Phrase { most: 3, ..phrase("thumbs_up", &["daumen"], &[], &[&["hoch"]]) },
    phrase("victory", MAKE_DE, MAKING_DE, &[&["victory", "victoryzeichen", "peace", "peacezeichen", "siegeszeichen"]]),
    phrase("check_time", &["schau", "schaue", "guck", "gucke", "sieh"], &["schauen", "gucken", "sehen"], &[&["handgelenk", "armbanduhr"]]),
    phrase("drink_water", &["trink", "trinke"], &["trinken"], &[&["wasser"]]),
    phrase("handstand", MAKE_DE, MAKING_DE, &[&["handstand"]]),
    Phrase { most: 4, ..phrase("handstand", &["handstand"], &["handstand"], &[]) },
    Phrase { most: 3, ..phrase("handstand", &["frontaler", "seitlicher", "frontal", "seitlich"], &[], &[&["handstand"]]) },
    phrase("pirouette", MAKE_DE, MAKING_DE, &[&["pirouette", "pirouetten"]]),
    Phrase { most: 3, ..phrase("pirouette", &["pirouette"], &["pirouette"], &[]) },
    phrase("cartwheel", MAKE_DE, MAKING_DE, &[&["rad", "räder", "radschlag", "akrobatik"]]),
    Phrase { most: 3, ..phrase("cartwheel", &["radschlag"], &["radschlag"], &[]) },
    phrase("show_back", &["zeig", "zeige", "dreh", "drehe"], &["zeigen", "drehen", "umdrehen"], &[&["rücken"]]),
    phrase("turn_around", &["dreh", "drehe"], &["drehen"], &[&["kreis", "runde", "runden", "achse", "selbst", "selber"]]),
    phrase("turn_left", &["dreh", "drehe"], &["drehen", "umdrehen"], &[&["dich"], &["links", "linke", "linken"]]),
    phrase("turn_right", &["dreh", "drehe"], &["drehen", "umdrehen"], &[&["dich"], &["rechts", "rechte", "rechten"]]),
    phrase("turn_left", MAKE_DE, MAKING_DE, &[&["vierteldrehung"], &["links"]]),
    phrase("turn_right", MAKE_DE, MAKING_DE, &[&["vierteldrehung"], &["rechts"]]),
    phrase("face_user", &["dreh", "drehe"], &["drehen", "umdrehen", "zurückdrehen"], &[&["dich"], &["mir", "zurück", "wieder", "zurückdrehen"]]),
    phrase("face_user", &["schau", "schaue", "guck", "gucke", "sieh"], &["schauen", "anschauen", "angucken"], &[&["mich"], &["an", "anschauen", "angucken"]]),
    phrase("show_back", &["dreh", "drehe"], &["umdrehen"], &[&["dich"], &["um", "umdrehen"]]),
    phrase("look_left", &["dreh", "drehe"], &["drehen"], &[&["kopf"], &["links", "linke", "linken"]]),
    phrase("look_right", &["dreh", "drehe"], &["drehen"], &[&["kopf"], &["rechts", "rechte", "rechten"]]),
    phrase("tilt_head_left", TILT_DE, TILTING_DE, &[&["kopf"], &["links", "linke", "linken"]]),
    phrase("tilt_head_right", TILT_DE, TILTING_DE, &[&["kopf"], &["rechts", "rechte", "rechten", "schief", "schräg", "seite"]]),
    phrase("look_up", &["heb", "hebe"], &["heben"], &[&["kopf"]]),
    phrase("look_down", &["senk", "senke"], &["senken"], &[&["kopf"]]),
    Phrase { most: 5, ..phrase("look_up", LOOK_DE, LOOKING_DE, &[&["oben", "hoch"]]) },
    Phrase { most: 5, ..phrase("look_down", LOOK_DE, LOOKING_DE, &[&["unten", "runter"]]) },
    Phrase { most: 5, ..phrase("look_left", LOOK_DE, LOOKING_DE, &[&["links"]]) },
    Phrase { most: 5, ..phrase("look_right", LOOK_DE, LOOKING_DE, &[&["rechts"]]) },
    phrase("circle_head", CIRCLE_DE, CIRCLING_DE, &[&["kopf"]]),
    phrase("sway_hips", &["schwing", "schwinge", "wackel", "wackle", "beweg", "bewege"], &["schwingen", "wackeln", "bewegen"], &[HIPS_DE]),
    phrase("circle_hips", CIRCLE_DE, CIRCLING_DE, &[HIPS_DE]),
    phrase("circle_shoulders", CIRCLE_DE, CIRCLING_DE, &[&["schulter", "schultern"]]),
    phrase("wiggle_fingers", &["wackel", "wackle", "beweg", "bewege", "zappel"], &["wackeln", "bewegen", "zappeln"], &[&["finger", "fingern"]]),
    phrase("bend_sideways", &["beug", "beuge", "neig", "neige", "lehn", "lehne"], &["beugen", "neigen", "lehnen"], &[&["dich", "oberkörper"], &["seite", "links", "rechts"]]),
    phrase("touch_toes", &["beug", "beuge", "bück", "bücke"], &["beugen", "bücken", "vorbeugen"], &[&["dich"]]),
    phrase("touch_toes", &["berühr", "berühre", "fass", "fasse"], &["berühren", "anfassen"], &[&["zehen", "zehenspitzen", "füße"]]),
    Phrase { most: 3, ..phrase("kick", &["tritt", "kick", "kicke"], &["treten", "kicken"], &[]) },
    phrase("push_ups", &["mach", "mache", "zeig", "zeige"], &["machen", "zeigen"], &[PUSH_UPS_DE]),
    phrase("push_ups", &["mach", "mache", "zeig", "zeige"], &["machen", "zeigen"], &[&["push"], &["ups", "up"]]),
    Phrase { most: 3, ..phrase("push_ups", PUSH_UPS_DE, &[], &[]) },
    phrase("lower_leg", &["nimm", "nehme", "stell", "stelle", "setz", "setze", "lass"], &["runternehmen", "absetzen", "abstellen"], &[LEG_DE, &["runter", "herunter", "ab", "runternehmen", "absetzen", "abstellen"]]),
    // Which ones, `limbs` finds out.
    phrase(LEG_AND_ARMS, LIFT_DE, LIFTING_DE, &[LEG_DE, ANY_ARM_DE]),
    phrase(LEG_AND_ARMS, LIMBS_DE, &[], &[LEG_DE, ANY_ARM_DE, &["hoch"]]),
    phrase("raise_left_leg", LIFT_DE, LIFTING_DE, &[LEFT_DE, LEG_DE]),
    phrase("raise_right_leg", LIFT_DE, LIFTING_DE, &[LEG_DE]),
    phrase("raise_right_leg", RIGHT_DE, &[], &[LEG_DE, &["hoch"]]),
    phrase("raise_left_leg", LEFT_DE, &[], &[LEG_DE, &["hoch"]]),
    phrase("raise_right_arm", LIFT_DE, LIFTING_DE, &[RIGHT_DE, ARM_DE]),
    phrase("raise_left_arm", LIFT_DE, LIFTING_DE, &[LEFT_DE, ARM_DE]),
    phrase("raise_right_arm", RIGHT_DE, &[], &[ARM_DE, &["hoch"]]),
    phrase("raise_left_arm", LEFT_DE, &[], &[ARM_DE, &["hoch"]]),
    phrase("raise_arms", LIFT_DE, LIFTING_DE, &[ARMS_DE]),
    phrase("raise_arms", ARMS_DE, &[], &[&["hoch"]]),
    phrase("raise_right_arm", &["heb", "hebe"], &["heben", "hochheben"], &[ARM_DE]),
    phrase("get_down", JUMP_DE, JUMPING_DE, &[DOWN_DE]),
    phrase("get_down", &["komm", "komme", "geh", "gehe"], &["runterkommen", "herunterkommen"], &[DOWN_DE]),
    phrase("get_down", &[], &["runterkommen", "herunterkommen", "runterspringen", "runterklettern"], &[]),
    phrase("climb_onto_window", CLIMB_DE, CLIMBING_DE, &[&["fenster"]]),
    phrase("jump_to_next_window", JUMP_DE, JUMPING_DE, &[&["fenster"]]),
    phrase("jump", &["spring", "springe", "hüpf", "hüpfe"], &["springen", "hüpfen"], &[]),
    phrase("point_left", &["zeig", "zeige", "deute"], &["zeigen", "deuten"], &[&["links"]]),
    phrase("point_right", &["zeig", "zeige", "deute"], &["zeigen", "deuten"], &[&["rechts"]]),
    phrase("come_close", &["komm", "komme"], &["kommen"], &[&["näher", "nah", "nahe", "ran", "heran"]]),
    Phrase { most: 6, ..phrase("step_back", GO_DE, GOING_DE, &[&["zurück", "zurückgehen"]]) },
    phrase("walk_left", GO_DE, GOING_DE, &[&["links"]]),
    phrase("walk_right", GO_DE, GOING_DE, &[&["rechts"]]),
    phrase("walk_to_middle", GO_DE, GOING_DE, &[&["mitte"]]),
    phrase("crouch", GO_DE, GOING_DE, &[&["hocke", "knie"]]),
    phrase("crouch", &["hock", "hocke", "duck", "ducke"], &["hocken", "hinhocken", "ducken"], &[&["dich"]]),
    phrase("come_here", &["komm", "komme"], &["kommen", "herkommen"], &[&["her", "hierher", "herkommen"]]),
    phrase("come_here", &["komm", "komme"], &["kommen"], &[&["zu"], &["mir"]]),
    phrase("shake_head", &["schüttel", "schüttle", "schüttele"], &["schütteln"], &[&["kopf"]]),
    phrase("shrug", &["zuck", "zucke"], &["zucken"], &[&["schultern", "achseln"]]),
    phrase("clap", &["klatsch", "klatsche"], &["klatschen"], &[]),
    phrase("turn_around", &["dreh", "drehe"], &["drehen", "umdrehen"], &[&["dich"]]),
    phrase("act_sulky", &["schmoll", "schmolle"], &["schmollen"], &[]),
    Phrase { most: 4, ..phrase("smile", &["lächel", "lächle", "lach"], &["lächeln"], &[]) },
    Phrase { most: 4, ..phrase("smirk", &["grins", "grinse"], &["grinsen"], &[]) },
    phrase("raise_eyebrow", &["zieh", "ziehe", "heb", "hebe"], &["ziehen", "hochziehen", "heben"], &[&["augenbraue", "augenbrauen", "braue"]]),
    phrase("look_surprised", LOOK_DE, LOOKING_DE, &[&["überrascht", "erstaunt"]]),
    phrase("look_sad", LOOK_DE, LOOKING_DE, &[&["traurig"]]),
    phrase("look_angry", LOOK_DE, LOOKING_DE, &[&["böse", "wütend", "grimmig"]]),
    phrase("sparkling_eyes", SHOW_EYES_DE, SHOWING_EYES_DE, &[&["funkelaugen", "sternenaugen", "sternchenaugen", "glitzeraugen"]]),
    phrase("heart_eyes", SHOW_EYES_DE, SHOWING_EYES_DE, &[&["herzaugen", "herzchenaugen"]]),
    phrase("dizzy_eyes", SHOW_EYES_DE, SHOWING_EYES_DE, &[&["spiralaugen", "kringelaugen"]]),
    phrase("puff_cheeks", &["blas", "blase", "pust", "puste", "plustere"], &["aufblasen", "aufpusten", "blasen", "pusten"], &[&["backen", "wangen"]]),
    Phrase { most: 4, ..phrase("cry_rivers", &["wein", "weine", "heul", "heule"], &["weinen", "heulen"], &[]) },
    phrase("look_sinister", LOOK_DE, LOOKING_DE, &[&["finster", "düster", "bedrohlich", "unheimlich"]]),
    Phrase { most: 3, ..phrase("nod", &["nick", "nicke"], &["nicken"], &[]) },
    phrase("dance", &["tanz", "tanze", "dance"], &["tanzen"], &[]),
    phrase("wave", &["wink", "winke", "wave"], &["winken"], &[]),
    phrase("bow", &["verbeug", "verbeuge"], &["verbeugen"], &[]),
    phrase("stretch", &["streck", "strecke"], &["strecken"], &[]),
    phrase("cheer", &["jubel", "juble"], &["jubeln"], &[]),
    phrase("watch_television", &["schau", "schaue", "guck", "gucke", "kuck", "sieh"], &["schauen", "gucken", "sehen"], &[&["fern", "fernsehen", "fernseher", "tv"]]),
    Phrase { most: 5, ..phrase("watch_television", &["schau", "schaue", "guck", "gucke", "kuck"], &["schauen", "gucken", "anschauen", "ansehen"], &[&["einen", "nen"], &["film"]]) },
    phrase("watch_television", &["mach", "mache", "schalt", "schalte"], &["anmachen", "einschalten"], &[&["fernseher"], &["an", "ein", "anmachen", "einschalten"]]),
    phrase("watch_television", &["setz", "setze", "leg", "lege", "geh"], &["setzen", "legen"], &[&["sofa", "couch"]]),
    phrase("sit_on_floor", &["setz", "setze"], &["setzen"], &[&["boden"]]),
    phrase("lean_on_window", &["lehn", "lehne"], &["anlehnen", "lehnen"], &[&["an", "anlehnen", "fenster"]]),
    phrase("sit_down", &["setz", "setze"], &["setzen", "hinsetzen"], &[&["dich", "hin"]]),
    phrase("sit_down", &["nimm"], &["nehmen"], &[&["platz"]]),
    Phrase { most: 2, ..phrase("sit_down", &["sitz", "platz"], &[], &[]) },
    phrase("get_down", &["steh", "stehe"], &["aufstehen"], &[&["auf", "aufstehen"]]),
    phrase("read_a_book", &["lies", "lese", "les"], &["lesen"], &[&["buch", "bisschen"]]),
    Phrase { most: 3, ..phrase("read_a_book", &["lies", "lese", "les"], &["lesen"], &[&["was", "etwas"]]) },
    phrase("drink_tea", &["trink", "trinke"], &["trinken"], &[&["tee", "kaffee"]]),
    phrase("go_fishing", GO_DE, &["angeln", "fischen"], &[&["angeln", "fischen"]]),
    Phrase { most: 3, ..phrase("go_fishing", &["angel", "angle", "fisch", "fische"], &[], &[]) },
    phrase("chase_firefly", &["jag", "jage", "fang", "spiel", "spiele"], &["jagen", "fangen", "spielen"], &[&["glühwürmchen"]]),
    phrase("play_ball", &["spiel", "spiele", "wirf", "fang", "hol"], &["spielen", "werfen", "fangen"], &[&["ball"]]),
    phrase("look_over_window", &["schau", "schaue", "guck", "gucke", "kuck", "zieh", "ziehe"], &["schauen", "drüberschauen", "gucken", "hochziehen"], &[&["fenster"], &["über", "übers", "hinter", "hoch", "drüber"]]),
    phrase("peek_from_corner", &["schau", "schaue", "guck", "gucke", "kuck"], &["schauen", "reinschauen", "hereinschauen", "gucken", "reingucken"], &[&["ecke"]]),
    phrase("work_along", &["hol", "hole", "nimm"], &["holen"], &[&["laptop"]]),
    phrase("work_along", &["arbeite"], &["arbeiten"], &[&["mit"], &["mir"]]),
    phrase("sleep", GO_DE, &["schlafen"], &[&["schlafen", "bett"]]),
    phrase("sleep", &["leg", "lege"], &["hinlegen"], &[&["dich"], &["hin", "schlafen"]]),
    Phrase { most: 4, ..phrase("sleep", &["schlaf", "schlafe"], &[], &[]) },
    Phrase { most: 4, ..phrase("sleep", &["gute"], &[], &[&["nacht"]]) },
];

const MAKE_EN: &[&str] = &["do", "show", "make"];
const LIFT_EN: &[&str] = &["raise", "lift"];
const PUT_EN: &[&str] = &["put", "hold"];
const ARM_EN: &[&str] = &["arm", "hand"];
const ARMS_EN: &[&str] = &["arms", "hands"];
const TOUCH_EN: &[&str] = &["touch", "put", "place", "lay"];
const RUB_EN: &[&str] = &["touch", "put", "place", "lay", "rub", "stroke", "scratch"];
const FLIP_EN: &[&str] = &[
    "flip",
    "flips",
    "somersault",
    "somersaults",
    "frontflip",
    "frontflips",
];
const LEG_EN: &[&str] = &["leg", "legs", "foot"];
const UP_EN: &[&str] = &["up"];
const GO_EN: &[&str] = &["walk", "go"];
const JUMP_EN: &[&str] = &["jump", "hop", "climb"];

/// In English command and infinitive are the same word.
#[rustfmt::skip]
const ENGLISH: &[Phrase] = &[
    phrase("climb_ladder", &["climb", "use", "take"], &["climb", "use", "take"], &[&["ladder"]]),
    phrase("meditate", &["meditate"], &["meditate"], &[]),
    phrase("do_yoga", &["do", "practice", "practise"], &["do", "practice", "practise"], &[&["yoga"]]),
    phrase("rest_eyes", &["let's", "lets", "let", "do", "take", "rest"], &["do", "take", "rest"], &[&["eye", "eyes"], &["rest", "break", "our"]]),
    phrase("move_together", &["let's", "lets", "let", "do"], &["do", "stretch"], &[&["together", "us", "let's", "lets", "exercises"], &["stretch", "stretches", "exercises", "loosen"]]),
    phrase("backflip", MAKE_EN, MAKE_EN, &[&["backflip", "backflips"]]),
    phrase("backflip", MAKE_EN, MAKE_EN, &[FLIP_EN, &["back", "backward", "backwards"]]),
    Phrase { most: 3, ..phrase("backflip", &["backflip"], &["backflip"], &[]) },
    phrase("frontflip", MAKE_EN, MAKE_EN, &[FLIP_EN]),
    Phrase { most: 3, ..phrase("frontflip", &["frontflip", "somersault"], &["frontflip", "somersault"], &[]) },
    phrase("touch_nose", TOUCH_EN, TOUCH_EN, &[&["your"], &["nose"]]),
    phrase("finger_to_lips", &["put", "hold"], &["put", "hold"], &[&["finger"], &["lips", "mouth"]]),
    phrase("cover_eyes", &["cover"], &["cover"], &[&["your"], &["eyes"]]),
    phrase("touch_ears", &["touch", "put", "cover"], &["touch", "put", "cover"], &[&["your"], &["ear", "ears"]]),
    phrase("touch_cheeks", TOUCH_EN, TOUCH_EN, &[&["your"], &["cheek", "cheeks"]]),
    phrase("touch_belly", TOUCH_EN, TOUCH_EN, &[&["your"], &["belly", "tummy", "stomach"]]),
    phrase("touch_shoulders", TOUCH_EN, TOUCH_EN, &[&["your"], &["shoulder", "shoulders"]]),
    phrase("touch_knees", TOUCH_EN, TOUCH_EN, &[&["your"], &["knee", "knees"]]),
    phrase("touch_neck", RUB_EN, RUB_EN, &[&["your"], &["neck", "nape"]]),
    phrase("brush_hair", &["tuck", "brush", "fix"], &["tuck", "brush", "fix"], &[&["your"], &["hair"]]),
    phrase("rest_chin", &["rest", "put", "prop"], &["rest", "put", "prop"], &[&["your"], &["chin"]]),
    phrase("knock_glass", &["knock", "tap"], &["knock", "tap"], &[&["glass", "screen", "window", "monitor"]]),
    phrase("breathe_glass", &["breathe"], &["breathe"], &[&["glass", "screen", "window", "monitor"]]),
    phrase("breathe_glass", &["draw"], &["draw"], &[&["heart"], &["glass", "screen", "window", "monitor"]]),
    phrase("stick_out_tongue", &["stick", "show", "put"], &["stick", "show", "put"], &[&["tongue"]]),
    phrase("pull_eyelid", &["pull"], &["pull"], &[&["eyelid"]]),
    phrase("make_face", &["make", "pull"], &["make", "pull"], &[&["face", "faces", "grimace"]]),
    phrase("roll_eyes", &["roll"], &["roll"], &[&["your"], &["eyes"]]),
    phrase("facepalm", &["do", "make", "facepalm"], &["do", "make", "facepalm"], &[&["facepalm"]]),
    phrase("facepalm", &["put", "lay", "slap"], &["put", "lay", "slap"], &[&["your"], &["hand"], &["forehead"]]),
    phrase("noble_laugh", &["laugh"], &["laugh"], &[&["haughtily", "arrogantly", "evilly", "evil", "smugly"]]),
    phrase("poke_fingers", &["poke", "tap"], &["poke", "tap"], &[&["fingers"], &["together"]]),
    phrase("touch_thighs", RUB_EN, RUB_EN, &[&["your"], &["thigh", "thighs"]]),
    phrase("touch_hands", RUB_EN, RUB_EN, &[&["your"], &["other", "together"], &["hand", "hands"]]),
    phrase("touch_hands", &["rub"], &["rub"], &[&["your"], &["hands"]]),
    phrase("touch_arm", RUB_EN, RUB_EN, &[&["your"], &["arm", "arms"]]),
    phrase("touch_head", TOUCH_EN, TOUCH_EN, &[&["your"], &["head"]]),
    phrase("hands_on_hips", &["put", "place", "hands"], &["put", "place"], &[&["hands"], &["hip", "hips"]]),
    phrase("thumbs_up", &["give", "show", "make"], &["give", "show", "make"], &[&["thumb", "thumbs"], &["up"]]),
    Phrase { most: 2, ..phrase("thumbs_up", &["thumbs"], &[], &[&["up"]]) },
    phrase("victory", &["show", "make", "do"], &["show", "make", "do"], &[&["peace", "victory"], &["sign"]]),
    phrase("check_time", &["look", "glance", "check"], &["look", "glance", "check"], &[&["your"], &["wrist", "wristwatch"]]),
    phrase("drink_water", &["drink", "have"], &["drink", "have"], &[&["water"]]),
    phrase("handstand", MAKE_EN, MAKE_EN, &[&["handstand"]]),
    Phrase { most: 4, ..phrase("handstand", &["handstand"], &["handstand"], &[]) },
    phrase("handstand", &["stand"], &["stand"], &[&["your"], &["hands"]]),
    phrase("pirouette", MAKE_EN, MAKE_EN, &[&["pirouette", "pirouettes"]]),
    Phrase { most: 3, ..phrase("pirouette", &["pirouette"], &["pirouette"], &[]) },
    phrase("cartwheel", MAKE_EN, MAKE_EN, &[&["cartwheel", "cartwheels", "acrobatics"]]),
    Phrase { most: 3, ..phrase("cartwheel", &["cartwheel"], &["cartwheel"], &[]) },
    phrase("face_user", &["turn"], &["turn"], &[&["back"], &["me"]]),
    phrase("show_back", &["show", "turn"], &["show", "turn"], &[&["your"], &["back"]]),
    phrase("face_user", &["turn"], &["turn"], &[&["to", "towards"], &["me"]]),
    Phrase { most: 4, ..phrase("face_user", &["face", "look"], &["face", "look"], &[&["me"]]) },
    phrase("show_back", &["turn"], &["turn"], &[&["around"]]),
    phrase("turn_around", &["spin"], &["spin"], &[]),
    phrase("turn_around", &["turn"], &["turn"], &[&["circle"]]),
    phrase("look_left", &["turn"], &["turn"], &[&["head"], &["left"]]),
    phrase("look_right", &["turn"], &["turn"], &[&["head"], &["right"]]),
    Phrase { most: 7, ..phrase("turn_left", &["turn", "face"], &["turn", "face"], &[&["left"]]) },
    Phrase { most: 7, ..phrase("turn_right", &["turn", "face"], &["turn", "face"], &[&["right"]]) },
    phrase("tilt_head_left", &["tilt"], &["tilt"], &[&["head"], &["left"]]),
    phrase("tilt_head_right", &["tilt"], &["tilt"], &[&["head"]]),
    phrase("look_up", &["raise", "lift"], &["raise", "lift"], &[&["head"]]),
    phrase("look_down", &["lower"], &["lower"], &[&["head"]]),
    Phrase { most: 2, ..phrase("look_up", &["look"], &[], &[&["up"]]) },
    Phrase { most: 3, ..phrase("look_down", &["look"], &[], &[&["down"]]) },
    Phrase { most: 5, ..phrase("look_left", &["look"], &["look"], &[&["left"]]) },
    Phrase { most: 5, ..phrase("look_right", &["look"], &["look"], &[&["right"]]) },
    phrase("circle_head", &["roll", "circle", "move"], &["roll", "circle", "move"], &[&["head"]]),
    phrase("circle_hips", &["circle", "roll"], &["circle", "roll"], &[&["hips", "hip"]]),
    phrase("sway_hips", &["swing", "sway", "shake", "wiggle", "move"], &["swing", "sway", "shake", "wiggle", "move"], &[&["hips", "hip"]]),
    phrase("circle_shoulders", &["circle", "roll"], &["circle", "roll"], &[&["shoulders"]]),
    phrase("wiggle_fingers", &["wiggle", "move"], &["wiggle", "move"], &[&["fingers"]]),
    phrase("touch_toes", &["touch"], &["touch"], &[&["toes"]]),
    phrase("touch_toes", &["bend"], &["bend"], &[&["over", "down", "forward"]]),
    phrase("bend_sideways", &["bend", "lean"], &["bend", "lean"], &[&["side", "sideways", "left", "right"]]),
    Phrase { most: 3, ..phrase("kick", &["kick"], &["kick"], &[]) },
    phrase("push_ups", &["do", "show"], &["do", "show"], &[&["pushups", "pushup"]]),
    phrase("push_ups", &["do", "show"], &["do", "show"], &[&["push"], &["ups", "up"]]),
    phrase("lower_leg", &["put", "lower", "take"], &["put", "lower", "take"], &[LEG_EN, &["down", "lower"]]),
    phrase(LEG_AND_ARMS, LIFT_EN, LIFT_EN, &[LEG_EN, ANY_ARM_EN]),
    phrase(LEG_AND_ARMS, PUT_EN, PUT_EN, &[LEG_EN, ANY_ARM_EN, UP_EN]),
    phrase("raise_left_leg", LIFT_EN, LIFT_EN, &[&["left"], LEG_EN]),
    phrase("raise_right_leg", LIFT_EN, LIFT_EN, &[LEG_EN]),
    phrase("raise_left_leg", PUT_EN, PUT_EN, &[&["left"], LEG_EN, UP_EN]),
    phrase("raise_right_leg", PUT_EN, PUT_EN, &[LEG_EN, UP_EN]),
    phrase("raise_right_arm", LIFT_EN, LIFT_EN, &[&["right"], ARM_EN]),
    phrase("raise_left_arm", LIFT_EN, LIFT_EN, &[&["left"], ARM_EN]),
    phrase("raise_right_arm", PUT_EN, PUT_EN, &[&["right"], ARM_EN, UP_EN]),
    phrase("raise_left_arm", PUT_EN, PUT_EN, &[&["left"], ARM_EN, UP_EN]),
    phrase("raise_arms", LIFT_EN, LIFT_EN, &[ARMS_EN]),
    phrase("raise_arms", PUT_EN, PUT_EN, &[ARMS_EN, UP_EN]),
    phrase("raise_arms", ARMS_EN, &[], &[UP_EN]),
    phrase("raise_right_arm", LIFT_EN, LIFT_EN, &[ARM_EN]),
    phrase("get_down", &["jump", "hop", "climb", "get", "come"], &["jump", "hop", "climb", "get", "come"], &[&["down"]]),
    phrase("climb_onto_window", &["climb"], &["climb"], &[&["window"]]),
    phrase("jump_to_next_window", JUMP_EN, JUMP_EN, &[&["window"]]),
    phrase("jump", &["jump", "hop"], &["jump", "hop"], &[]),
    phrase("point_left", &["point"], &["point"], &[&["left"]]),
    phrase("point_right", &["point"], &["point"], &[&["right"]]),
    phrase("left_screen", GO_SCREEN_EN, GO_SCREEN_EN, &[SCREEN_EN, &["left"]]),
    phrase("right_screen", GO_SCREEN_EN, GO_SCREEN_EN, &[SCREEN_EN, &["right"]]),
    phrase("next_screen", GO_SCREEN_EN, GO_SCREEN_EN, &[SCREEN_EN, &["next", "other", "second"]]),
    phrase("walk_left", GO_EN, GO_EN, &[&["left"]]),
    phrase("walk_right", GO_EN, GO_EN, &[&["right"]]),
    phrase("come_close", &["come", "move", "get"], &["come", "move", "get"], &[&["closer", "close", "nearer"]]),
    Phrase { most: 5, ..phrase("step_back", &["step", "go", "move"], &["step", "go", "move"], &[&["back"]]) },
    phrase("walk_to_middle", GO_EN, GO_EN, &[&["middle", "center", "centre"]]),
    Phrase { most: 5, ..phrase("come_here", &["come"], &["come"], &[&["here", "over"]]) },
    phrase("shake_head", &["shake"], &["shake"], &[&["head"]]),
    phrase("shrug", &["shrug"], &["shrug"], &[]),
    phrase("clap", &["clap"], &["clap"], &[]),
    phrase("crouch", &["crouch", "squat", "duck"], &["crouch", "squat", "duck"], &[]),
    phrase("act_sulky", &["sulk", "pout"], &["sulk", "pout"], &[]),
    Phrase { most: 4, ..phrase("smile", &["smile"], &["smile"], &[]) },
    Phrase { most: 4, ..phrase("smirk", &["smirk", "grin"], &["smirk", "grin"], &[]) },
    phrase("raise_eyebrow", LIFT_EN, LIFT_EN, &[&["eyebrow", "eyebrows", "brow"]]),
    phrase("look_surprised", &["look"], &["look"], &[&["surprised"]]),
    phrase("look_sad", &["look"], &["look"], &[&["sad"]]),
    phrase("look_angry", &["look"], &["look"], &[&["angry", "grim"]]),
    phrase("sparkling_eyes", SHOW_EYES_EN, SHOW_EYES_EN, &[&["sparkling", "sparkly", "star", "starry"], &["eyes"]]),
    phrase("heart_eyes", SHOW_EYES_EN, SHOW_EYES_EN, &[&["heart"], &["eyes"]]),
    phrase("dizzy_eyes", SHOW_EYES_EN, SHOW_EYES_EN, &[&["spiral", "dizzy", "swirly"], &["eyes"]]),
    phrase("puff_cheeks", &["puff"], &["puff"], &[&["cheeks"]]),
    Phrase { most: 4, ..phrase("cry_rivers", &["cry", "weep"], &["cry", "weep"], &[]) },
    phrase("look_sinister", &["look"], &["look"], &[&["sinister", "menacing", "scary"]]),
    phrase("nod", &["nod"], &["nod"], &[]),
    phrase("dance", &["dance"], &["dance"], &[]),
    phrase("wave", &["wave"], &["wave"], &[]),
    phrase("bow", &["bow"], &["bow"], &[]),
    phrase("stretch", &["stretch"], &["stretch"], &[]),
    phrase("cheer", &["cheer"], &["cheer"], &[]),
    phrase("watch_television", &["watch"], &["watch"], &[&["tv", "telly", "television"]]),
    Phrase { most: 5, ..phrase("watch_television", &["watch"], &["watch"], &[&["a"], &["film", "movie"]]) },
    phrase("watch_television", &["turn", "switch"], &["turn", "switch"], &[&["on"], &["tv", "telly", "television"]]),
    phrase("watch_television", &["sit", "lie", "lay"], &["sit", "lie", "lay"], &[&["sofa", "couch"]]),
    phrase("sit_on_floor", &["sit"], &["sit"], &[&["floor", "ground"]]),
    phrase("lean_on_window", &["lean"], &["lean"], &[&["window", "against", "on"]]),
    phrase("lie_on_side_away", &["lie", "lay"], &["lie", "lay"], &[&["side"], &["away", "back"]]),
    phrase("lie_on_side", &["lie", "lay"], &["lie", "lay"], &[&["side", "sideways"]]),
    phrase("lie_on_stomach", &["lie", "lay"], &["lie", "lay"], &[&["flat"], &["belly", "stomach", "tummy"]]),
    phrase("lie_flat", &["lie", "lay"], &["lie", "lay"], &[&["back", "flat"]]),
    phrase("lie_on_floor", &["lie", "lay"], &["lie", "lay"], &[FLOOR_EN]),
    phrase("lie_on_window", &["lie", "lay"], &["lie", "lay"], &[&["belly", "stomach", "tummy", "window", "windows"]]),
    Phrase { most: 3, ..phrase("lie_on_window", &["lie", "lay"], &[], &[&["down"]]) },
    phrase("sit_down", &["sit", "take"], &["sit", "take"], &[&["down", "seat"]]),
    Phrase { most: 4, ..phrase("get_down", &["stand", "get"], &["stand"], &[&["up"]]) },
    phrase("read_a_book", &["read"], &["read"], &[&["book"]]),
    Phrase { most: 3, ..phrase("read_a_book", &["read"], &[], &[&["something", "bit"]]) },
    phrase("drink_tea", &["drink", "have"], &["drink", "have"], &[&["tea", "coffee"]]),
    phrase("go_fishing", GO_EN, GO_EN, &[&["fishing"]]),
    phrase("go_fishing", &["fish"], &["fish"], &[]),
    phrase("chase_firefly", &["chase", "catch", "play"], &["chase", "catch", "play"], &[&["firefly", "fireflies"]]),
    phrase("play_ball", &["play", "throw", "catch", "get"], &["play", "throw", "catch"], &[&["ball", "catch"]]),
    phrase("look_over_window", &["peek", "look", "pull"], &["peek", "look", "pull"], &[&["window"], &["over", "behind"]]),
    phrase("peek_from_corner", &["peek", "look"], &["peek", "look"], &[&["corner"]]),
    phrase("work_along", &["get", "take"], &["get"], &[&["laptop"]]),
    phrase("work_along", &["work"], &["work"], &[&["with"], &["me"]]),
    phrase("sleep", GO_EN, GO_EN, &[&["sleep", "bed"]]),
    phrase("sleep", &["take"], &["take"], &[&["nap"]]),
    Phrase { most: 3, ..phrase("sleep", &["sleep"], &["sleep"], &[]) },
    Phrase { most: 3, ..phrase("sleep", &["good"], &[], &[&["night"]]) },
];

/// Recognises "Heb deinen rechten Arm!", "Kannst du tanzen?" and "Can you
/// dance?". The model often only claims to do it, so the body starts without
/// waiting for it. Everything else is left to the model.
#[must_use]
pub fn hear(text: &str, language: Language) -> Option<&'static Ability> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() || words.len() > MAX_WORDS {
        return None;
    }
    let phrase = if language == Language::De {
        hear_german(&words)
    } else {
        hear_english(&words).or_else(|| hear_german(&words))
    };
    let name = phrase?.ability;
    if name == LEG_AND_ARMS {
        return limbs(&words);
    }
    if name == "handstand" {
        let pair = |a: &str, b: &str| words.windows(2).any(|w| w == [a, b]);
        if has(
            &words,
            &[
                "seitlich",
                "seitlichen",
                "seitlicher",
                "seite",
                "profil",
                "sideways",
                "side",
                "profile",
            ],
        ) {
            return ability("handstand_side");
        }
        if has(
            &words,
            &[
                "frontal",
                "frontalen",
                "frontaler",
                "vorne",
                "vorn",
                "front",
                "forward",
            ],
        ) || pair("zu", "mir")
            || pair("mich", "an")
            || pair("facing", "me")
        {
            return ability("handstand_front");
        }
    }
    ability(name)
}

/// Which leg and which arms: "das linke Bein und beide Arme". A side counts for
/// what comes next, and for what follows without one; otherwise it is the right one.
fn limbs(words: &[&str]) -> Option<&'static Ability> {
    let (mut is_left, mut leg, mut arms) = (false, false, "right_arm");
    for word in words {
        match *word {
            "links" | "linke" | "linken" | "linkes" | "left" => is_left = true,
            "rechts" | "rechte" | "rechten" | "rechtes" | "right" => is_left = false,
            "arm" | "hand" => arms = if is_left { "left_arm" } else { "right_arm" },
            "arme" | "hände" | "arms" | "hands" => arms = "arms",
            w if LEG_DE.contains(&w) || LEG_EN.contains(&w) => leg = is_left,
            _ => {}
        }
    }
    let leg = if leg { "left" } else { "right" };
    ability(&format!("raise_{leg}_leg_and_{arms}"))
}

fn has(words: &[&str], list: &[&str]) -> bool {
    words.iter().any(|w| list.contains(w))
}

impl Phrase {
    fn fits(&self, words: &[&str]) -> bool {
        self.needs.iter().all(|group| has(words, group))
    }
}

fn hear_german(words: &[&str]) -> Option<&'static Phrase> {
    const BEFORE: [&str; 19] = [
        "bitte",
        "mal",
        "los",
        "komm",
        "jetzt",
        "und",
        "dann",
        "doch",
        "hey",
        "hallo",
        "ok",
        "okay",
        "so",
        "ja",
        "nochmal",
        "nudgeling",
        "please",
        "nun",
        "bitteschön",
    ];
    const ASKS: [&str; 10] = [
        "kannst",
        "könntest",
        "kannste",
        "sollst",
        "solltest",
        "würdest",
        "willst",
        "magst",
        "lass",
        "darfst",
    ];
    const NO: [&str; 8] = [
        "nicht", "nie", "kein", "keine", "keinen", "ohne", "stopp", "hör",
    ];
    if has(words, &NO) {
        return None;
    }
    GERMAN.iter().find(|phrase| {
        if !phrase.fits(words) {
            return false;
        }
        let commanded = words.len() <= phrase.most
            && words.iter().enumerate().any(|(i, w)| {
                phrase.commands.contains(w)
                    && (i == 0
                        || BEFORE.contains(&words[i - 1])
                        || (phrase.ability == "dance" && has(words, &["zeig", "mach", "führ"])))
            });
        let asked = has(words, phrase.infinitives)
            && has(words, &ASKS)
            && has(words, &["du", "kannste", "uns", "dich"])
            && !has(words, &["ich", "wo", "wann", "warum", "wie"]);
        commanded || asked
    })
}

fn hear_english(words: &[&str]) -> Option<&'static Phrase> {
    const BEFORE: [&str; 17] = [
        "please",
        "now",
        "and",
        "then",
        "hey",
        "hi",
        "hello",
        "ok",
        "okay",
        "so",
        "yes",
        "again",
        "just",
        "come",
        "on",
        "nudgeling",
        "s",
    ];
    const NO: [&str; 12] = [
        "not", "don", "never", "no", "stop", "without", "why", "how", "when", "where", "did",
        "ahead",
    ];
    if has(words, &NO) {
        return None;
    }
    ENGLISH.iter().find(|phrase| {
        if !phrase.fits(words) {
            return false;
        }
        words.iter().enumerate().any(|(i, w)| {
            let before = i.checked_sub(1).map(|i| words[i]);
            let commanded = phrase.commands.contains(w)
                && words.len() <= phrase.most
                && before.is_none_or(|w| BEFORE.contains(&w));
            let verb = phrase.infinitives.contains(w);
            let asked = verb
                && has(words, &["can", "could", "would", "will"])
                && before.is_some_and(|w| matches!(w, "you" | "please" | "to" | "a"));
            let shown = verb && has(words, &["do", "show"]) && before == Some("a");
            commanded || asked || shown
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::companion::needs::Temperament;
    use nudgeling_brain::mood::Personality;
    use nudgeling_desktop::MockDesktop;
    use nudgeling_protocol::ScreenRect;

    fn heard(text: &str, language: Language) -> Option<&'static str> {
        hear(text, language).map(|a| a.name)
    }

    #[test]
    fn understands_that_it_may_put_its_leg_down() {
        for yes in [
            "Ja!",
            "Na klar, darfst du.",
            "Okay, runter damit",
            "Yes, you may.",
            "はい",
        ] {
            assert!(allows(yes), "{yes}");
        }
        for no in [
            "Nein.",
            "Ja, aber noch nicht!",
            "Bleib oben",
            "Not yet",
            "Wie spät ist es?",
        ] {
            assert!(!allows(no), "{no}");
        }
    }

    #[test]
    fn every_phrase_names_an_ability() {
        for phrase in GERMAN.iter().chain(ENGLISH) {
            assert!(ability(phrase.ability).is_some(), "{}", phrase.ability);
        }
        let mut names: Vec<_> = ABILITIES.iter().map(|a| a.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ABILITIES.len());
        // The model hears of every one, in the tool and in the prompt.
        let tool = spec().parameters.to_string();
        for ability in &ABILITIES {
            assert!(tool.contains(ability.name));
            assert!(guide(PromptLanguage::De).contains(ability.german));
            assert!(guide(PromptLanguage::En).contains(ability.english));
        }
    }

    #[test]
    fn hears_when_it_should_move() {
        for (text, name) in [
            ("Tanz!", "dance"),
            ("Tanz mal für mich", "dance"),
            ("Bitte tanze", "dance"),
            ("Kannst du tanzen?", "dance"),
            ("Lass uns tanzen", "dance"),
            ("Zeig mir einen Tanz", "dance"),
            ("Hey Nudgeling, tanz mal!", "dance"),
            ("Wink mal", "wave"),
            ("Verbeuge dich", "bow"),
            ("Streck dich mal", "stretch"),
            ("Heb deinen rechten Arm", "raise_right_arm"),
            ("Heb dein linkes Bein", "raise_left_leg"),
            ("Kannst du mal ein Bein heben?", "raise_right_leg"),
            ("Mach mal Liegestütze!", "push_ups"),
            ("Nimm dein Bein wieder runter", "lower_leg"),
            ("Mach ein paar Push-ups", "push_ups"),
            ("Heb mal die linke Hand!", "raise_left_arm"),
            ("Kannst du bitte deinen linken Arm heben?", "raise_left_arm"),
            ("Heb den Arm", "raise_right_arm"),
            ("Heb ein Bein und beide Arme!", "raise_right_leg_and_arms"),
            (
                "Heb das linke Bein und die Arme gleichzeitig",
                "raise_left_leg_and_arms",
            ),
            (
                "Heb deinen rechten Arm und dein linkes Bein",
                "raise_left_leg_and_right_arm",
            ),
            (
                "Kannst du das rechte Bein und den linken Arm heben?",
                "raise_right_leg_and_left_arm",
            ),
            ("Arme und ein Bein hoch!", "raise_right_leg_and_arms"),
            ("Hebe beide Arme", "raise_arms"),
            ("Hände hoch!", "raise_arms"),
            ("Rechten Arm hoch!", "raise_right_arm"),
            ("Zeig nach links", "point_left"),
            ("Nick mal", "nod"),
            ("Schmoll mal ein bisschen", "act_sulky"),
            ("Grins mal!", "smirk"),
            ("Zieh mal die Augenbraue hoch", "raise_eyebrow"),
            ("Kannst du böse gucken?", "look_angry"),
            ("Schüttel den Kopf", "shake_head"),
            ("Zuck mit den Schultern", "shrug"),
            ("Klatsch in die Hände", "clap"),
            ("Spring!", "jump"),
            ("Spring auf das nächste Fenster", "jump_to_next_window"),
            (
                "Kannst du auf ein anderes Fenster springen?",
                "jump_to_next_window",
            ),
            ("Kletter auf ein Fenster", "climb_onto_window"),
            ("Kannst du auf das Fenster klettern?", "climb_onto_window"),
            ("Kletter vom Fenster runter", "get_down"),
            ("Spring runter vom Fenster", "get_down"),
            ("Komm runter", "get_down"),
            ("Komm her", "come_here"),
            ("Komm näher", "come_close"),
            ("Kannst du ganz nah zu mir kommen?", "come_close"),
            ("Geh wieder zurück", "step_back"),
            ("Lauf zum nächsten Bildschirm", "next_screen"),
            ("Geh bitte auf den anderen Monitor", "next_screen"),
            ("Kannst du auf den anderen Bildschirm gehen?", "next_screen"),
            ("Wechsel mal den Bildschirm", "next_screen"),
            ("Geh auf den linken Monitor", "left_screen"),
            ("Geh nach rechts auf den anderen Bildschirm", "right_screen"),
            ("Komm mal zu mir", "come_here"),
            ("Geh in die Mitte", "walk_to_middle"),
            ("Geh bitte nach rechts", "walk_right"),
            ("Geh in die Hocke", "crouch"),
            ("Dreh dich im Kreis", "turn_around"),
            ("Dreh dich mal um dich selbst", "turn_around"),
            ("Dreh dich um", "show_back"),
            ("Dreh dich bitte mal um!", "show_back"),
            ("Kannst du dich mal umdrehen?", "show_back"),
            ("Zeig mir deinen Rücken", "show_back"),
            ("Dreh dich mit dem Rücken zu mir", "show_back"),
            ("Dreh dich wieder zu mir", "face_user"),
            ("Dreh dich wieder um", "face_user"),
            ("Schau mich an", "face_user"),
            ("Dreh dich nach links", "turn_left"),
            ("Dreh dich bitte mal nach rechts!", "turn_right"),
            ("Kannst du dich wieder nach links drehen?", "turn_left"),
            ("Mach eine Vierteldrehung nach rechts", "turn_right"),
            ("Dreh deinen Kopf nach links", "look_left"),
            ("Neig den Kopf nach links", "tilt_head_left"),
            ("Leg den Kopf schief", "tilt_head_right"),
            ("Heb den Kopf", "look_up"),
            ("Schau nach unten", "look_down"),
            ("Kreise mal mit dem Kopf", "circle_head"),
            ("Beweg deine Hüfte", "sway_hips"),
            ("Kannst du mit den Hüften wackeln?", "sway_hips"),
            ("Lass die Hüften kreisen", "circle_hips"),
            ("Roll mal die Schultern", "circle_shoulders"),
            ("Wackel mit den Fingern", "wiggle_fingers"),
            ("Beug dich zur Seite", "bend_sideways"),
            ("Berühr deine Zehen", "touch_toes"),
            ("Mach einen Rückwärtssalto!", "backflip"),
            ("Mach einen Salto rückwärts", "backflip"),
            ("Salto rückwärts!", "backflip"),
            ("Kannst du einen Salto?", "frontflip"),
            ("Mach mal einen normalen Salto", "frontflip"),
            ("Kannst du einen Vorwärtssalto machen?", "frontflip"),
            ("Fass dir mal an die Nase", "touch_nose"),
            (
                "Kannst du dir mit dem Finger an die Nase fassen?",
                "touch_nose",
            ),
            ("Kannst du mit der Hand deine Nase berühren?", "touch_nose"),
            ("Leg den Finger auf den Mund", "finger_to_lips"),
            ("Halt dir die Augen zu", "cover_eyes"),
            ("Kannst du dir die Ohren zuhalten?", "touch_ears"),
            ("Berühr deine Wangen", "touch_cheeks"),
            ("Leg die Hand auf den Kopf", "touch_head"),
            ("Leg die Hände auf den Bauch", "touch_belly"),
            ("Fass dir an die Schultern", "touch_shoulders"),
            ("Berühre deine Knie", "touch_knees"),
            ("Kratz dich mal am Nacken", "touch_neck"),
            ("Leg die Hände auf die Oberschenkel", "touch_thighs"),
            ("Streich dir mal die Haare hinters Ohr", "brush_hair"),
            ("Kannst du dein Kinn auf die Hand stützen?", "rest_chin"),
            ("Klopf mal an die Scheibe", "knock_glass"),
            ("Kannst du die Scheibe anhauchen?", "breathe_glass"),
            ("Mal ein Herz auf die Scheibe", "breathe_glass"),
            ("Streck mal die Zunge raus", "stick_out_tongue"),
            ("Mach mal Herzaugen", "heart_eyes"),
            ("Kannst du Funkelaugen machen?", "sparkling_eyes"),
            ("Zeig mir Spiralaugen", "dizzy_eyes"),
            ("Blas die Backen auf", "puff_cheeks"),
            ("Kannst du mal die Backen aufblasen?", "puff_cheeks"),
            ("Wein mal!", "cry_rivers"),
            ("Guck mal finster", "look_sinister"),
            ("Kannst du mir die Zunge rausstrecken?", "stick_out_tongue"),
            ("Zieh dein Augenlid runter", "pull_eyelid"),
            ("Schneid mal Grimassen", "make_face"),
            ("Kannst du eine Grimasse schneiden?", "make_face"),
            ("Verdreh die Augen", "roll_eyes"),
            ("Leg die Hand auf die Stirn", "facepalm"),
            ("Mach mal einen Facepalm", "facepalm"),
            ("Lach mal überheblich", "noble_laugh"),
            ("Tipp die Zeigefinger aneinander", "poke_fingers"),
            ("Leg eine Hand auf die andere", "touch_hands"),
            ("Kannst du deine andere Hand berühren?", "touch_hands"),
            ("Reib dir die Hände", "touch_hands"),
            ("Fass dir an den Arm", "touch_arm"),
            ("Kannst du dir die Arme reiben?", "touch_arm"),
            ("Stemm die Hände in die Hüften", "hands_on_hips"),
            ("Daumen hoch!", "thumbs_up"),
            ("Zeig mir das Peace-Zeichen", "victory"),
            ("Schau mal auf dein Handgelenk", "check_time"),
            ("Trink ein Glas Wasser", "drink_water"),
            ("Kannst du einen Handstand machen?", "handstand"),
            ("Mach einen Handstand frontal zu mir", "handstand_front"),
            ("Handstand von vorne", "handstand_front"),
            ("Frontaler Handstand!", "handstand_front"),
            (
                "Mach einen Handstand mit dem Gesicht zu mir",
                "handstand_front",
            ),
            (
                "Kannst du einen seitlichen Handstand machen?",
                "handstand_side",
            ),
            ("Handstand von der Seite", "handstand_side"),
            ("Dreh eine Pirouette", "pirouette"),
            ("Schlag ein Rad", "cartwheel"),
            ("Setz dich", "sit_down"),
            ("Setz dich mal hin", "sit_down"),
            ("Setz dich auf den Boden", "sit_on_floor"),
            ("Lehn dich mal an", "lean_on_window"),
            ("Fang das Glühwürmchen!", "chase_firefly"),
            ("Leg dich auf den Bauch", "lie_on_window"),
            ("Leg dich auf ein Fenster", "lie_on_window"),
            ("Kannst du dich auf das Fenster legen?", "lie_on_window"),
            ("Leg dich auf die Taskleiste", "lie_on_floor"),
            ("Leg dich bitte mit dem Bauch auf den Boden", "lie_on_floor"),
            ("Leg dich flach auf den Boden", "lie_flat"),
            ("Kannst du dich auf den Rücken legen?", "lie_flat"),
            ("Leg dich flach auf den Bauch", "lie_on_stomach"),
            ("Leg dich auf die Seite", "lie_on_side"),
            ("Kannst du dich seitlich hinlegen?", "lie_on_side"),
            ("Leg dich auf die Seite, weg von mir", "lie_on_side_away"),
            (
                "Leg dich auf die Seite mit dem Rücken zu mir",
                "lie_on_side_away",
            ),
            ("Meditier mal ein bisschen", "meditate"),
            ("Setz dich in den Schneidersitz", "meditate"),
            ("Mach mal Yoga", "do_yoga"),
            ("Lass uns eine Augenpause machen", "rest_eyes"),
            ("Augenpause!", "rest_eyes"),
            ("Mach mit mir Dehnübungen", "move_together"),
            ("Lass uns uns kurz dehnen", "move_together"),
            ("Kannst du eine Bewegungspause machen?", "move_together"),
            ("Kannst du Joga machen?", "do_yoga"),
            ("Kletter mit der Leiter auf ein Fenster", "climb_ladder"),
            ("Stell eine Leiter ans Fenster", "climb_ladder"),
            ("Steh auf", "get_down"),
            ("Schau fern", "watch_television"),
            ("Kannst du Fernsehen gucken?", "watch_television"),
            ("Schau dir einen Film an", "watch_television"),
            ("Mach mal den Fernseher an", "watch_television"),
            ("Setz dich aufs Sofa", "watch_television"),
            ("Leg dich auf die Couch", "watch_television"),
            ("Lies ein Buch", "read_a_book"),
            ("Lies mal was", "read_a_book"),
            ("Trink einen Tee", "drink_tea"),
            ("Trink einen Kaffee", "drink_tea"),
            ("Geh angeln", "go_fishing"),
            ("Kannst du angeln?", "go_fishing"),
            ("Schau mal über das Fenster", "look_over_window"),
            ("Zieh dich am Fenster hoch", "look_over_window"),
            ("Schau mal aus der Ecke", "peek_from_corner"),
            ("Kannst du aus der Ecke reinschauen?", "peek_from_corner"),
            ("Geh schlafen", "sleep"),
            ("Gute Nacht!", "sleep"),
        ] {
            assert_eq!(heard(text, Language::De), Some(name), "{text}");
        }
        for text in [
            "Tanz nicht!",
            "Meine Nase läuft",
            "Halt die Ohren steif",
            "Drück mir die Daumen",
            "Fass dir nicht an die Nase",
            "Hör auf zu tanzen",
            "Der Tanz war schön",
            "Ich war gestern tanzen",
            "Kannst du mir sagen, wo ich tanzen lernen kann?",
            "Ich winke dir",
            "Nick ist mein bester Freund",
            "Heb das Fenster auf",
            "Schieb das Fenster nach links",
            "Mein rechter Arm tut weh",
            "Komm, erzähl mir was",
            "Dreh die Musik lauter",
            "Mein Rücken tut weh",
            "Schau mal nach, wie das Wetter wird",
            "Zeig mir den Kreis",
            "Mach das Fenster zu",
            "Can you stretch?",
            "Lies mir vor, was da steht",
            "Ich gehe jetzt schlafen",
            "Hast du gut geschlafen?",
            "Setz das Fenster nach links",
            "Gute Idee",
            "",
        ] {
            assert_eq!(heard(text, Language::De), None, "{text}");
        }
    }

    #[test]
    fn hears_english_unless_it_speaks_german() {
        for (text, name) in [
            ("Dance!", "dance"),
            ("Can you dance for me?", "dance"),
            ("Could you please wave?", "wave"),
            ("Show me a bow", "bow"),
            ("Let's dance!", "dance"),
            ("Do a dance", "dance"),
            ("Tanz mal", "dance"),
            ("Raise your right arm", "raise_right_arm"),
            ("Lift your left leg", "raise_left_leg"),
            (
                "Raise your left leg and both arms",
                "raise_left_leg_and_arms",
            ),
            (
                "Can you lift your left arm and right leg?",
                "raise_right_leg_and_left_arm",
            ),
            ("Put your hands and a leg up", "raise_right_leg_and_arms"),
            ("Put your leg down", "lower_leg"),
            ("Can you do some push-ups?", "push_ups"),
            ("Can you lift your left hand?", "raise_left_arm"),
            ("Put your hands up", "raise_arms"),
            ("Hands up!", "raise_arms"),
            ("Jump to the next window", "jump_to_next_window"),
            ("Climb onto a window", "climb_onto_window"),
            ("Jump!", "jump"),
            ("Get down from there", "get_down"),
            ("Come here", "come_here"),
            ("Come closer", "come_close"),
            ("Step back please", "step_back"),
            ("Go to the next screen", "next_screen"),
            ("Can you walk to the other monitor?", "next_screen"),
            ("Move to the left screen", "left_screen"),
            ("Look over the window", "look_over_window"),
            ("Peek from the corner", "peek_from_corner"),
            ("Please turn around", "show_back"),
            ("Show me your back", "show_back"),
            ("Turn back to me", "face_user"),
            ("Turn to the left", "turn_left"),
            ("Can you turn right, please?", "turn_right"),
            ("Turn your head to the left", "look_left"),
            ("Look at me", "face_user"),
            ("Spin around", "turn_around"),
            ("Tilt your head", "tilt_head_right"),
            ("Turn your head to the right", "look_right"),
            ("Swing your hips", "sway_hips"),
            ("Can you do a backflip?", "backflip"),
            ("Do a somersault", "frontflip"),
            ("Do a flip backwards", "backflip"),
            ("Touch your nose", "touch_nose"),
            ("Can you put your finger on your nose?", "touch_nose"),
            ("Put a finger to your lips", "finger_to_lips"),
            ("Cover your eyes", "cover_eyes"),
            ("Put your hand on your head", "touch_head"),
            ("Scratch your neck", "touch_neck"),
            ("Tuck your hair behind your ear", "brush_hair"),
            ("Rest your chin on your hand", "rest_chin"),
            ("Knock on the glass", "knock_glass"),
            ("Breathe on the screen", "breathe_glass"),
            ("Can you draw a heart on the glass?", "breathe_glass"),
            ("Stick out your tongue", "stick_out_tongue"),
            ("Make heart eyes", "heart_eyes"),
            ("Show me your sparkling eyes", "sparkling_eyes"),
            ("Make dizzy eyes", "dizzy_eyes"),
            ("Puff out your cheeks", "puff_cheeks"),
            ("Cry for me", "cry_rivers"),
            ("Look scary", "look_sinister"),
            ("Pull down your eyelid", "pull_eyelid"),
            ("Can you make a face?", "make_face"),
            ("Roll your eyes", "roll_eyes"),
            ("Put your hand on your forehead", "facepalm"),
            ("Laugh haughtily", "noble_laugh"),
            ("Poke your fingers together", "poke_fingers"),
            ("Put your hands on your thighs", "touch_thighs"),
            ("Touch your other hand", "touch_hands"),
            ("Rub your arms", "touch_arm"),
            ("Hands on your hips!", "hands_on_hips"),
            ("Give me a thumbs up", "thumbs_up"),
            ("Make a peace sign", "victory"),
            ("Look at your wrist", "check_time"),
            ("Drink some water", "drink_water"),
            ("Do a handstand", "handstand"),
            ("Do a handstand facing me", "handstand_front"),
            ("Handstand in profile", "handstand_side"),
            ("Show me a pirouette", "pirouette"),
            ("Could you do a cartwheel?", "cartwheel"),
            ("Shake your head", "shake_head"),
            ("Go to the left", "walk_left"),
            ("Sit down, please", "sit_down"),
            ("Sit on the floor", "sit_on_floor"),
            ("Lean against the window", "lean_on_window"),
            ("Lie on your belly", "lie_on_window"),
            ("Lie on a window", "lie_on_window"),
            ("Lie down!", "lie_on_window"),
            ("Can you lie down on the window?", "lie_on_window"),
            ("Lie down on the taskbar", "lie_on_floor"),
            ("Lie on your belly on the floor", "lie_on_floor"),
            ("Lie flat on the floor", "lie_flat"),
            ("Lie on your back", "lie_flat"),
            ("Lie flat on your stomach", "lie_on_stomach"),
            ("Lie on your side", "lie_on_side"),
            ("Lie on your side facing away from me", "lie_on_side_away"),
            ("Can you meditate?", "meditate"),
            ("Do some yoga", "do_yoga"),
            ("Let's take an eye break", "rest_eyes"),
            ("Let's stretch together", "move_together"),
            ("Climb onto the window with a ladder", "climb_ladder"),
            ("Catch the firefly!", "chase_firefly"),
            ("Watch some TV", "watch_television"),
            ("Can you watch a movie?", "watch_television"),
            ("Turn on the television", "watch_television"),
            ("Sit down on the sofa", "watch_television"),
            ("Can you read a book?", "read_a_book"),
            ("Go fishing", "go_fishing"),
            ("Have some tea", "drink_tea"),
            ("Drink coffee", "drink_tea"),
            ("Good night", "sleep"),
        ] {
            assert_eq!(heard(text, Language::En), Some(name), "{text}");
        }
        for text in [
            "Don't dance!",
            "The dance was nice",
            "Did you wave at me?",
            "A heat wave is coming",
            "Move the window left",
            "Raise your voice",
            "Look up the weather",
            "Turn the music down",
            "Go right ahead",
            "Read what is on the screen",
            "Good idea",
        ] {
            assert_eq!(heard(text, Language::En), None, "{text}");
        }
    }

    fn body(desktop: Arc<MockDesktop>) -> Body {
        let hub = StageHub::new();
        let companion = life::load_companion(None, Temperament::Playful, 5);
        let percher = Percher::new(desktop.clone(), hub.clone());
        Body {
            pastimes: Pastimes::new(hub.clone(), Arc::clone(&companion), percher.clone()),
            percher,
            desktop,
            hub,
            mood: Arc::new(Mutex::new(DefaultMoodEngine::new(
                Personality::default(),
                1,
            ))),
            companion,
            stage: Arc::default(),
            games: Arc::default(),
            life: None,
        }
    }

    fn get(name: &str) -> &'static Ability {
        ability(name).expect("known")
    }

    #[test]
    fn mostly_does_it_and_gives_in_when_asked_again() {
        let body = body(Arc::new(MockDesktop::new()));
        let mut refused = 0;
        for _ in 0..300 {
            match body.asked(get("raise_right_arm")) {
                Answer::Does => {}
                Answer::Refuses(_) => {
                    refused += 1;
                    assert_eq!(body.asked(get("raise_right_arm")), Answer::Does);
                }
                answer => panic!("{answer:?}"),
            }
        }
        assert!((1..60).contains(&refused), "{refused}");
    }

    #[test]
    fn says_what_is_not_possible() {
        let body = body(Arc::new(MockDesktop::new()));
        assert!(matches!(body.asked(get("get_down")), Answer::Cannot(_)));
        assert!(body.does(Move::NextWindow).is_err());
        assert!(body.does(Move::Walk(Way::Left)).is_err(), "no stage yet");
        *body.stage.lock().expect("lock") =
            StageView::at(ScreenRect::new(-1000, 0, 2000, 800), 900, false);
        assert!(body.does(Move::Walk(Way::Left)).is_ok());
        assert!(body.does(Move::Walk(Way::Right)).is_err(), "at the end");
        *body.stage.lock().expect("lock") =
            StageView::at(ScreenRect::new(-1000, 0, 2000, 800), 0, true);
        assert!(matches!(body.asked(get("nod")), Answer::Cannot(_)), "busy");
    }

    #[tokio::test]
    async fn lies_down_from_its_seat_with_the_menu_open() {
        let desktop = Arc::new(MockDesktop::new());
        let body = body(Arc::clone(&desktop));
        body.hub.has_stage_for_test();
        let screen = ScreenRect::new(0, 0, 1920, 1080);
        body.percher.stage_connected(screen, vec![screen]);
        let window = nudgeling_protocol::WindowId(1);
        desktop.insert_window(nudgeling_desktop::WindowInfo {
            id: window,
            title: "w".into(),
            app_id: "test".into(),
            process_id: 1,
            rect: ScreenRect::new(300, 500, 1000, 500),
            is_maximized: false,
            is_foreground: true,
        });
        // The user types it into the menu.
        *body.stage.lock().expect("lock") = StageView::at(screen, 700, false).with_menu();
        for (name, on_floor) in [("lie_on_window", false), ("lie_on_floor", true)] {
            let stay = Duration::from_secs(60);
            body.percher.sit(Some(window), 0.5, stay).expect("sits");
            body.percher.stage_seated(Some(window));
            // It may say no, but only once.
            let answer = match body.asked(get(name)) {
                Answer::Refuses(_) => body.asked(get(name)),
                answer => answer,
            };
            assert_eq!(answer, Answer::Does, "{name}");
            let lies = body.percher.floor_pose() == Some(FloorPose::Belly);
            assert_eq!((lies, body.percher.lies()), (on_floor, !on_floor), "{name}");
        }
    }

    #[test]
    fn face_to_face_there_is_no_room_for_a_sofa() {
        let body = body(Arc::new(MockDesktop::new()));
        let mut stage = body.hub.subscribe_commands();
        let close = |on| DaemonToStage::ComeClose { on };
        *body.stage.lock().expect("lock") =
            StageView::at(ScreenRect::new(0, 0, 2000, 800), 900, false);
        assert!(matches!(body.asked(get("step_back")), Answer::Cannot(_)));
        assert_eq!(body.asked(get("come_close")), Answer::Does);
        let mut sent = std::iter::from_fn(|| stage.try_recv().ok());
        assert!(sent.any(|m| m == close(true)));
        assert_eq!(body.note_close(PromptLanguage::En), None);
        {
            let mut view = body.stage.lock().expect("lock");
            *view = StageView::at(ScreenRect::new(0, 0, 2000, 800), 900, true);
            view.close = true;
        }
        assert!(body.note_close(PromptLanguage::De).is_some());
        for name in [
            "watch_television",
            "sleep",
            "dance",
            "walk_left",
            "sit_down",
            "go_fishing",
        ] {
            let answer = body.asked(get(name));
            assert_eq!(answer, Answer::Cannot(TOO_CLOSE), "{name}");
        }
        body.works_along(Duration::from_secs(60));
        assert_eq!(body.pastimes.doing(), None);
        assert_eq!(body.asked(get("play_rock_paper_scissors")), Answer::Does);
        for name in [
            "nod",
            "breathe_glass",
            "move_together",
            "play_charades",
            "play_mau_mau",
            "drink_tea",
            "read_a_book",
            "show_outfit",
        ] {
            assert_ne!(body.asked(get(name)), Answer::Cannot(TOO_CLOSE), "{name}");
        }
        assert_eq!(body.asked(get("step_back")), Answer::Does);
        let mut sent = std::iter::from_fn(|| stage.try_recv().ok());
        assert!(sent.any(|m| m == close(false)));
    }

    #[tokio::test]
    async fn raises_a_leg_and_arms_at_once() {
        let body = body(Arc::new(MockDesktop::new()));
        let mut sent = body.hub.subscribe_commands();
        let both = get("raise_left_leg_and_arms");
        assert_eq!(body.does(both.what), Ok(()));
        let gestures: Vec<_> = std::iter::from_fn(|| sent.try_recv().ok())
            .filter_map(|m| match m {
                DaemonToStage::PlayGesture { gesture } => Some(gesture),
                _ => None,
            })
            .collect();
        assert_eq!(gestures, [Gesture::RaiseLeftLeg, Gesture::RaiseArms]);
    }

    #[tokio::test(start_paused = true)]
    async fn gets_down_first_and_then_does_it() {
        let desktop = Arc::new(MockDesktop::new());
        let body = body(Arc::clone(&desktop));
        body.hub.has_stage_for_test();
        let mut sent = body.hub.subscribe_commands();
        let screen = ScreenRect::new(0, 0, 2000, 1000);
        body.percher.stage_connected(screen, vec![screen]);
        *body.stage.lock().expect("lock") = StageView::at(screen, 900, false);
        let mut after = async |moves: &[Move]| {
            body.percher
                .lie_on_floor(900, FloorPose::Belly, Duration::from_secs(600))
                .expect("lies");
            for what in moves {
                assert_eq!(body.does(*what), Ok(()));
            }
            assert!(!body.percher.is_sitting());
            tokio::time::sleep(Duration::from_secs(3)).await;
            std::iter::from_fn(|| sent.try_recv().ok())
                .filter(|m| !matches!(m, DaemonToStage::LieOnFloor { .. }))
                .collect::<Vec<_>>()
        };
        let down = DaemonToStage::LeaveSeat {
            window: nudgeling_protocol::WindowId::FLOOR,
            window_gone: false,
            stumbles: false,
        };
        let flip = Move::Gesture(Gesture::Backflip);
        let shows = |gesture| DaemonToStage::PlayGesture { gesture };
        let sent = after(&[flip]).await;
        assert_eq!(sent, [down.clone(), shows(Gesture::Backflip)]);
        assert!(body.view().stunt.is_some());
        // Only the last wish counts.
        let sent = after(&[flip, Move::Gesture(Gesture::Dance)]).await;
        assert_eq!(sent.first(), Some(&down));
        assert_eq!(sent.last(), Some(&shows(Gesture::Dance)));
        assert!(!sent.contains(&shows(Gesture::Backflip)));
    }

    #[test]
    fn goes_to_another_monitor() {
        let body = body(Arc::new(MockDesktop::new()));
        let mut sent = body.hub.subscribe_commands();
        let (left, right) = (
            ScreenRect::new(-1920, 0, 1920, 1080),
            ScreenRect::new(0, 0, 2560, 1440),
        );
        let above = ScreenRect::new(200, -1080, 1920, 1080);
        let mut goes = |screens: &[ScreenRect], x: i32, which| -> Result<_, &str> {
            body.percher.stage_connected(right, screens.to_vec());
            *body.stage.lock().expect("lock") = StageView::at(right, x, false);
            body.does(Move::Walk(Way::Screen(which)))?;
            match sent.try_recv() {
                Ok(DaemonToStage::MoveAvatar {
                    target, locomotion, ..
                }) => Ok((target, locomotion)),
                other => panic!("{other:?}"),
            }
        };
        assert!(goes(&[right], 900, Which::Next).is_err(), "only one");
        let both = [right, left];
        let (at, how) = goes(&both, 900, Which::Next).expect("goes");
        assert!(left.x < at.x && at.x < left.right() && how == Locomotion::Walk);
        assert_eq!(goes(&both, 900, Which::Left), Ok((at, how)));
        assert!(goes(&both, 900, Which::Right).is_err());
        let (at, how) = goes(&[right, above], 900, Which::Next).expect("goes");
        assert!(at.y == above.bottom() && how == Locomotion::Float);
    }

    #[test]
    fn begins_games() {
        let body = body(Arc::new(MockDesktop::new()));
        let mut stage = body.hub.subscribe_commands();
        // Busy or not, it always wants to play.
        *body.stage.lock().expect("lock") =
            StageView::at(ScreenRect::new(0, 0, 2000, 800), 900, true);
        for (name, game) in [
            ("play_hide_and_seek", StageGame::HideAndSeek),
            ("play_tic_tac_toe", StageGame::TicTacToe),
            ("play_four_in_a_row", StageGame::FourInARow),
        ] {
            assert_eq!(body.asked(get(name)), Answer::Does);
            assert_eq!(
                stage.try_recv().expect("sent"),
                DaemonToStage::StartGame { game }
            );
        }
        let guess = get("guess_the_number");
        assert_eq!(body.asked(guess), Answer::Does);
        let heard = body
            .games
            .lock()
            .expect("lock")
            .guessing
            .hear("50", Language::De);
        assert!(heard.is_some(), "the game runs");
        assert!(guess.result(&Answer::Does).contains("never name one"));
        let hands = get("play_rock_paper_scissors");
        assert_eq!(body.asked(hands), Answer::Does);
        let round = body
            .games
            .lock()
            .expect("lock")
            .hands
            .hear("Stein", Language::De);
        assert!(round.is_some(), "waits for a hand");
    }

    #[test]
    fn tells_the_model_what_happened() {
        let nod = get("nod");
        let no = Answer::Refuses(Excuse::Tired);
        assert!(nod.result(&no).contains("too tired"));
        assert!(nod.result(&Answer::Does).starts_with("you now nod"));
        let [call, result] = nod.exchange(&Answer::Does, 7);
        assert_eq!(call.tool_calls[0].name, TOOL);
        assert_eq!(call.tool_calls[0].arguments, json!({"action": "nod"}));
        assert_eq!(
            result.tool_call_id.as_deref(),
            Some(call.tool_calls[0].id.as_str())
        );
    }
}

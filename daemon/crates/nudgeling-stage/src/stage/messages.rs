//! Routes the messages of the daemon.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nudgeling_figure::thing::{Place, Thing};
use nudgeling_protocol::{
    Accessory, Activity, BlossomColor, DaemonToStage, Expression, MenuPage, StageGame, WornAt,
};
use nudgeling_stage_ui::{CharadesView, DropView, Nook, NotepadView, Page};

use super::{Request, Stage};
use crate::controller::{Exploration, gesture_of};
use crate::geom::from_point;
use crate::hands::Round;
use crate::icon_play::{Copy, places};
use crate::interaction::Kind;
use crate::ui_model::{
    Album, AudioDevices, Bond, Everyday, InnerLife, Shortcuts, UiCommand, Voice, WeatherPlace,
};

impl Stage {
    pub fn on_message(&mut self, message: DaemonToStage) {
        self.route(message);
        // What it caused must not wait: the next message may start something new.
        self.handle_events();
    }

    fn route(&mut self, message: DaemonToStage) {
        use DaemonToStage as M;
        let c = &mut self.controller;
        match message {
            M::PeekOverWindow { window, rect, spot }
                if self.game.covers(window, rect, from_point(spot), c) =>
            {
                return;
            }
            M::LeaveSeat { .. } => self.game.loses_cover(),
            _ => {}
        }
        if matches!(
            message,
            M::MoveAvatar { .. }
                | M::PushWindow(_)
                | M::PullWindow(_)
                | M::SitOnWindow { .. }
                | M::LieOnFloor { .. }
                | M::LeanOnWindow { .. }
                | M::PeekOverWindow { .. }
                | M::Avatar { .. }
        ) {
            self.game.cancel(c);
        }
        if matches!(
            message,
            M::MoveAvatar { .. }
                | M::PushWindow(_)
                | M::PullWindow(_)
                | M::SitOnWindow { .. }
                | M::LieOnFloor { .. }
                | M::LeanOnWindow { .. }
                | M::PeekOverWindow { .. }
                | M::PlayWithIcon { .. }
                | M::PlayBall { .. }
                | M::PlayRhythm
                | M::Avatar { .. }
                | M::StartActivity { .. }
                | M::PeekFromCorner
                | M::Leave
        ) {
            if !matches!(message, M::StartActivity { .. } | M::PeekFromCorner) {
                self.corner.cancel(c);
            }
            self.cancel_closeup();
            self.chase.stop();
            self.rhythm.stop(&mut self.outgoing);
        }
        let is_showing = self.is_showing();
        let c = &mut self.controller;
        match message {
            // Handled by the connection.
            M::Hello { .. } | M::ConsoleAnswer { .. } => {}
            M::MoveAvatar {
                target,
                locomotion,
                speed_px_per_s,
                ..
            } => {
                let target = from_point(target);
                if !self.doorway.enter(target, speed_px_per_s, c) {
                    c.move_to(target, locomotion, speed_px_per_s);
                }
            }
            M::PushWindow(msg) => self
                .interaction
                .begin(Kind::Push, msg, c, &mut self.outgoing),
            M::PullWindow(msg) => self
                .interaction
                .begin(Kind::Pull, msg, c, &mut self.outgoing),
            M::WindowMoved {
                action_id,
                window_rect,
                velocity_px_per_s,
                ..
            } => {
                self.interaction
                    .window_moved(action_id, window_rect, velocity_px_per_s, c);
            }
            M::ReleaseWindow { action_id, outcome } => {
                self.interaction.release(action_id, outcome, c)
            }
            M::LieOnFloor { at, pose } => c.lie_on_floor(from_point(at), pose),
            M::SitOnWindow {
                window,
                seat,
                lies,
                ladder,
            } => match ladder {
                Some(ladder) => c.climb_onto(
                    window,
                    from_point(seat),
                    lies,
                    from_point(ladder.edge),
                    ladder.height as f32,
                ),
                None => c.sit_on(window, from_point(seat), lies),
            },
            M::LeanOnWindow {
                window,
                at,
                side,
                sits,
            } => c.lean_on(window, from_point(at), side, sits),
            M::SeatMoved { window, seat } => c.move_seat(window, from_point(seat)),
            M::ExploreWindow {
                window,
                seat,
                edge,
                height,
                descent,
                thought,
            } => {
                let plan = Exploration {
                    seat: from_point(seat),
                    edge: from_point(edge.unwrap_or(seat)),
                    depth: height as f32,
                    descent,
                    thought: thought.unwrap_or_default(),
                };
                c.explore(window, plan);
            }
            M::LeaveSeat {
                window_gone: true,
                stumbles,
                ..
            } => c.lose_support(stumbles),
            M::LeaveSeat { .. } => c.stop_peeking(),
            M::SqueezeBetween { left, right } => c.squeeze_between(left as f32, right as f32),
            M::ShoveAside { edge, to } => c.shove_aside(edge as f32, to.sign() as f32),
            M::SqueezeEnds => c.squeeze_ends(),
            M::PlayWithIcon {
                side,
                pixels,
                at,
                bin,
            } => {
                let copy = Copy {
                    side: side.into(),
                    pixels: pixels.into(),
                };
                let (from, bin) = places(at, bin);
                self.icon_play.start(copy, from, bin, c);
            }
            M::PeekOverWindow { window, rect, spot } => {
                c.peek_over(window, rect, from_point(spot));
            }
            M::ClickSwitchReady => {
                self.tells_clicks = true;
                self.clicks.repeat();
            }
            M::Cursor { position } => self.streamed_pointer = Some(from_point(position)),
            M::StageSettings {
                ragdoll_falls,
                figure_size,
                blossom,
                blossom_color,
                accessory,
                ref accessories,
                comic_effects,
                keepsakes,
                ..
            } => {
                // A second client can join to invite a visitor. The daemon
                // resets its view and broadcasts settings on every hello.
                // Report the host again even when it hasn't moved or resized.
                self.last_state = None;
                c.ragdoll_falls = ragdoll_falls;
                self.emotes.switch(comic_effects);
                c.draw_faces(comic_effects);
                self.keepsakes.switch(keepsakes);
                let color = blossom_color.unwrap_or_default();
                let worn = (self.blossom, self.accessory);
                self.blossom = if blossom == Some(true) {
                    color_name(color)
                } else {
                    ""
                };
                c.rig_mut().set_blossom(self.blossom);
                let name = accessory_name(accessory);
                self.accessory = if name == "glasses" {
                    let frames = ["glasses", "glasses_gold", "glasses_cat"];
                    if frames.contains(&self.accessory) {
                        self.accessory
                    } else {
                        frames[crate::geom::Rng::default().pick(frames.len())]
                    }
                } else {
                    name
                };
                c.rig_mut().set_accessory(self.accessory);
                if worn != (self.blossom, self.accessory) {
                    self.face_due = Some(super::FACE_AFTER_S);
                }
                self.ui.accessories.clone_from(accessories);
                self.ui.settings = Some(message);
                self.size_share = f32::from(figure_size).clamp(30.0, 300.0) / 100.0;
                if !self.closeup.is_large() {
                    self.resize_figure(self.size_share);
                }
            }
            M::VoiceStatus {
                state,
                can_listen,
                thinks,
                problem,
            } => {
                self.ui.voice = Some(Voice {
                    state,
                    can_listen,
                    thinks,
                    problem,
                })
            }
            M::StartActivity {
                activity: Activity::Sleep,
                ..
            } => {
                self.pastime.stop(c);
                self.bedtime.start();
            }
            M::StartActivity {
                activity: Activity::Television,
                at,
                show,
            } => {
                self.bedtime.stop(c);
                self.pastime.watch_television(show, at.map(from_point), c);
            }
            M::StartActivity {
                activity: Activity::Cards,
                at,
                ..
            } => {
                self.bedtime.stop(c);
                self.pastime.play_cards(at.map(from_point), c);
            }
            M::CardTable { table } => {
                let table = table.map(std::sync::Arc::from);
                let language = self.language();
                self.pastime.set_cards(table.clone(), language);
                self.ui.cards = table;
            }
            M::StartActivity { activity, at, .. } => {
                self.bedtime.stop(c);
                self.pastime.start(activity, at.map(from_point), c);
            }
            M::LandCatch { catch } => self.pastime.lands(catch),
            #[allow(clippy::cast_precision_loss)]
            M::MoveSeat { by } => self.seat_moves(by as f32),
            M::HoldClose { thing } => {
                let is_close = self.closeup.is_to_talk();
                self.pastime.hold_close(thing.filter(|_| is_close));
            }
            M::StopActivity => {
                self.bedtime.stop(c);
                self.pastime.stop(c);
            }
            M::InnerLife {
                needs,
                feeling,
                wish,
            } => {
                self.ui.inner = Some(InnerLife {
                    needs,
                    feeling,
                    wish,
                })
            }
            M::Character {
                lines,
                has_changed,
                traits,
                story,
            } => {
                self.ui.character = lines;
                self.ui.traits = traits;
                self.ui.story = story;
                self.ui.character_changed = has_changed;
            }
            M::Clocks { alarms, pomodoro } => {
                self.ui.alarms = alarms;
                self.ui.pomodoro = pomodoro;
            }
            M::Everyday {
                appointments,
                meeting,
                morning_summary,
                evening_chat,
                closes_at,
                drink_minutes,
                eyes_minutes,
                moves_minutes,
                stays_on_monitor,
                in_public,
                still_in_public,
            } => {
                c.stays_on_monitor =
                    stays_on_monitor || meeting.is_some() || in_public && still_in_public;
                self.ui.everyday = Everyday {
                    appointments,
                    meeting,
                    morning_summary,
                    evening_chat,
                    closes_at,
                    drink_minutes,
                    eyes_minutes,
                    moves_minutes,
                    stays_on_monitor,
                    in_public,
                    still_in_public,
                };
            }
            M::OnlineFigures { items, failed: _ } => self.ui.online_figures = Some(items),
            M::Memories { items } => self.ui.memories = items,
            M::Talks { items } => self.ui.talks = items,
            M::SetMood(mood) => {
                c.set_mood(mood.label, mood.energy);
                self.ui.mood = Some(mood.label);
            }
            M::SetPosture { posture } => c.set_posture(posture),
            M::SetAttention { attention } => c.set_attention(attention),
            M::SetExpression {
                expression,
                weight,
                fade_ms,
            } => {
                self.emotes
                    .thinks(expression == Expression::Focused && weight > 0.0);
                c.set_expression(expression, weight, fade_ms);
            }
            M::LookAt { target } => c.set_look_target(target),
            M::StandAtDoor if self.options.guest => self.doorway.stand_at_door(c),
            M::Leave => self.doorway.leave(c),
            M::StandAtDoor => {}
            M::Packs { items } => self.ui.gallery = items,
            M::Things { items, worn } => {
                if worn.as_ref() != self.thing.as_ref().map(|(name, _)| name) {
                    self.thing = items
                        .iter()
                        .find(|item| Some(&item.name) == worn.as_ref())
                        .and_then(load_thing);
                    let thing = self.thing.as_ref().map(|(_, thing)| Arc::clone(thing));
                    c.rig_mut().set_thing(thing);
                }
                self.ui.things = items;
                self.ui.worn_thing = worn;
            }
            M::Dances { files } => {
                self.dances = files.into_iter().map(PathBuf::from).collect();
                c.rig_mut().add_dances(&self.dances);
            }
            M::Bond {
                title,
                days,
                progress,
            } => {
                self.ui.bond = Some(Bond {
                    title,
                    days,
                    progress,
                })
            }
            M::Wardrobes { figures } => {
                self.wardrobes = figures;
                self.dress();
            }
            M::ShoePlaces { figures } => self.shoe_places = figures,
            M::SwitchGarment { id, on } => {
                if self.ui.wardrobe.iter().any(|garment| garment.id == id) {
                    self.switch_garment(id, on);
                }
            }
            M::Avatar { file } => {
                let path = self
                    .options
                    .figures
                    .find(&file)
                    .filter(|_| !self.is_model_fixed);
                if let Some(path) = path
                    && c.change_model(path.clone())
                {
                    self.requests.push(Request::LoadModel(path));
                }
            }
            // Its hands are busy with the ball, or nobody would see them.
            M::PlayGesture { .. }
                if self.ball.is_playing() || self.corner.is_playing() || is_showing => {}
            M::PlayGesture { gesture }
                if self.closeup.is_face_to_face() && !gesture.shows_close() => {}
            M::ComeClose { on } => self.come_close(on && !self.options.guest),
            M::WantsFood { food } => self.treat.is_wanted(food),
            M::TakeFood { food } => self.serve(food),
            M::LowerLeg => c.lower_leg(),
            M::ShowFind { find } => {
                let is_busy = self.ball.is_playing() || self.corner.is_playing() || is_showing;
                if !is_busy {
                    self.find = Some(find);
                    c.play(nudgeling_figure::Gesture::ShowFind);
                }
            }
            M::PlayGesture { gesture } => {
                c.play(gesture_of(gesture));
                if c.is_pushing_away() {
                    self.shove.push(c.pushes_to(), c.height_px());
                } else if c.is_flinging_away() {
                    self.shove.fling(c.flings_to());
                } else {
                    self.shove.stop();
                }
            }
            M::GreetFriend { how, meet } => {
                if !self.ball.is_playing()
                    && !self.corner.is_playing()
                    && !self.closeup.is_playing()
                {
                    c.greet(how, from_point(meet));
                }
            }
            M::Charades {
                choices,
                wrong,
                round,
                rounds,
                score,
            } => {
                self.ui.charades = Some(CharadesView {
                    choices,
                    wrong,
                    round,
                    rounds,
                    score,
                });
            }
            M::CharadesOver => self.ui.charades = None,
            M::PlayHands => {
                self.make_room();
                let c = &mut self.controller;
                self.hands.start(&mut self.closeup, c);
            }
            M::HandRound {
                user,
                buddy,
                count,
                wins,
                is_last,
            } => {
                self.make_room();
                let round = Round {
                    user,
                    buddy,
                    count,
                    wins,
                    is_last,
                };
                let c = &mut self.controller;
                self.hands.play(round, &mut self.closeup, c);
            }
            M::TossCoin { heads } => {
                self.make_room();
                self.stop_showing();
                let c = &mut self.controller;
                self.coin.start(heads, &mut self.closeup, c);
            }
            M::RollDice { numbers } => self.dice.start(&numbers),
            M::SetLight { evening } => self.light.set(evening),
            M::SetRide { how } => c.set_ride(how),
            M::ChasePointer {
                seconds,
                swats,
                firefly,
            } => {
                if firefly {
                    self.bedtime.stop(c);
                    self.pastime.stop(c);
                }
                self.chase.start(seconds, swats, firefly, c);
                self.close_menu();
            }
            M::PlayRhythm => {
                self.bedtime.stop(c);
                self.pastime.stop(c);
                self.rhythm.start(c);
                self.close_menu();
            }
            M::FriendBoard { board } => self.board.between(board, self.options.guest),
            M::FriendBall { throw } => self.toss.set(throw),
            M::PlayBall { skill } => {
                self.bedtime.stop(c);
                self.pastime.stop(c);
                self.ball.start(skill, c, &mut self.outgoing);
                self.close_menu();
            }
            M::Fitness { skill } => c.set_fitness(skill),
            M::StartGame { game } => {
                if game == StageGame::HideAndSeek {
                    self.close_menu();
                }
                self.start_game(game);
            }
            M::PeekFromCorner => {
                self.game.cancel(c);
                self.ball.stop(c, &mut self.outgoing);
                self.bedtime.stop(c);
                self.pastime.stop(c);
                self.corner.start(c);
                self.close_menu();
            }
            M::Music { beat } => self.groove.set_beat(beat),
            M::Tasks { items } => self.ui.tasks = items,
            M::Notepad {
                sheets,
                open,
                is_writing,
                can_undo,
                is_reading,
            } => {
                self.ui.notepad = Some(Arc::new(NotepadView {
                    sheets,
                    open,
                    is_writing,
                    can_undo,
                    is_reading,
                }));
            }
            M::ShowNotepad => self.open_menu(Page::Notepad),
            M::ShowMenu { page } => self.open_menu(match page {
                MenuPage::Diary => Page::Diary,
                MenuPage::Nook => Page::Nook,
            }),
            M::DropOffered {
                name,
                can_look,
                can_read,
            } => {
                // Its buttons are where the menu would be.
                self.close_menu();
                if self.ring.close() {
                    self.commands.push_back(UiCommand::CloseRing);
                }
                self.ui.dropped = Some(DropView {
                    name,
                    can_look,
                    can_read,
                });
            }
            M::DropSettled => self.ui.dropped = None,
            M::Shortcuts {
                talk,
                layer,
                hide,
                choosing,
                needs_modifier,
                is_behind,
            } => {
                self.is_behind = is_behind;
                self.ui.shortcuts = Some(Shortcuts {
                    talk,
                    layer,
                    hide,
                    choosing,
                    needs_modifier,
                });
            }
            M::AudioDevices {
                outputs,
                inputs,
                output,
                input,
            } => {
                self.ui.audio = Some(AudioDevices {
                    outputs,
                    inputs,
                    output,
                    input,
                });
            }
            M::FigureName { chosen } => self.ui.chosen_name = chosen,
            M::TakePhoto { id, after_ms } => self.photos.wants(id, after_ms),
            M::RequestPortrait => self.portrait_due = Some(0.0),
            M::WeatherPlace {
                name,
                is_located,
                can_locate,
                problem,
            } => {
                self.ui.weather = WeatherPlace {
                    name,
                    is_located,
                    can_locate,
                    problem,
                }
            }
            M::Album {
                skills,
                catches,
                finds,
                firsts,
                pages,
            } => {
                self.ui.album = Album {
                    skills,
                    catches,
                    finds,
                    firsts,
                    pages,
                }
            }
            M::ShowBubble { text, duration_ms } => {
                self.commands
                    .push_back(UiCommand::ShowBubble { text, duration_ms });
            }
            M::ShowSources {
                queries,
                pages,
                duration_ms,
                problem,
            } => self.has_searched(queries, pages, duration_ms, problem),
            M::SearchAccess { has_key, problem } => {
                self.ui.search = nudgeling_stage_ui::SearchAccess { has_key, problem };
            }
            M::Keepsakes { items, spot } => {
                self.keepsakes.set(&items, spot);
                self.ui.nook.spots = items;
                self.ui.nook.has_place = spot.is_some();
            }
            M::Nook { pieces, is_settled } => {
                self.ui.nook = Nook {
                    pieces,
                    is_settled,
                    ..std::mem::take(&mut self.ui.nook)
                };
            }
            M::ShowNote {
                text,
                duration_ms,
                look,
            } => self.commands.push_back(UiCommand::ShowNote {
                text,
                duration_ms,
                look,
            }),
            M::AskConfirmation {
                id,
                text,
                timeout_ms,
                offers_session,
                from_corner,
            } => {
                let question = UiCommand::Ask {
                    id,
                    text,
                    timeout_ms,
                    offers_session,
                };
                if from_corner {
                    self.ask_from_corner(id, question);
                } else {
                    self.commands.push_back(question);
                }
            }
            M::CloseConfirmation { id } => {
                self.is_answered(id);
                self.commands.push_back(UiCommand::CloseQuestion(id));
            }
            M::SpeakViseme {
                utterance_id,
                frames,
            } => c.speak(utterance_id, frames),
            M::SpeechBeats {
                utterance_id,
                beats,
            } => c.set_beats(utterance_id, beats),
            M::StopSpeaking { utterance_id } => c.stop_speaking(utterance_id),
        }
    }
}

impl Stage {
    /// Whatever it does ends, so that its hands are free.
    pub(super) fn make_room(&mut self) {
        let c = &mut self.controller;
        self.corner.cancel(c);
        self.game.cancel(c);
        self.ball.stop(c, &mut self.outgoing);
        self.bedtime.stop(c);
        self.pastime.stop(c);
        self.close_menu();
    }
}

fn load_thing(item: &nudgeling_protocol::Thing) -> Option<(String, Arc<Thing>)> {
    let place = match item.place {
        WornAt::Head => Place::Head,
        WornAt::Eyes => Place::Eyes,
    };
    match Thing::load(Path::new(&item.file), place) {
        Ok(thing) => Some((item.name.clone(), Arc::new(thing))),
        Err(err) => {
            tracing::warn!(name = item.name, "cannot wear this: {err}");
            None
        }
    }
}

const fn accessory_name(accessory: Accessory) -> &'static str {
    match accessory {
        Accessory::None => "none",
        Accessory::Glasses => "glasses",
        Accessory::Headphones => "headphones",
        Accessory::PartyHat => "party_hat",
        Accessory::TopHat => "top_hat",
        Accessory::Crown => "crown",
    }
}

const fn color_name(color: BlossomColor) -> &'static str {
    match color {
        BlossomColor::Pink => "pink",
        BlossomColor::White => "white",
        BlossomColor::Blue => "blue",
        BlossomColor::Yellow => "yellow",
    }
}

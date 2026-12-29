//! Texts of the menu and of the buttons in German and English. What the
//! figure says comes from the daemon. A help with a line break is short up to
//! there; the settings unfold the rest on a click.

use nudgeling_protocol::{
    Accessory, Activity, BlossomColor, FigureVoice, Food, Language, MakesRoom, MoodLabel,
    UiLanguage,
};

macro_rules! texts {
    ($($name:ident: $de:literal, $en:literal;)+) => {
        /// A text of the program.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[allow(missing_docs)]
        pub enum T { $($name,)+ }

        impl T {
            /// Every text.
            pub const ALL: &[T] = &[$(T::$name,)+];

            /// The text in `language`.
            #[must_use]
            pub const fn get(self, language: UiLanguage) -> &'static str {
                match self { $(T::$name => language.pick($de, $en),)+ }
            }
        }
    };
}

texts! {
    Settings: "Einstellungen", "Settings";
    Figure: "Figur", "Figure";
    Behaviour: "Verhalten", "Behavior";
    Daily: "Tagesablauf", "Daily life";
    VoiceTab: "Stimme und Ton", "Voice and sound";
    Privacy: "Privatsphäre", "Privacy";
    System: "System", "System";
    SearchSetting: "Suchen …", "Search …";
    ClearSearch: "Suche leeren", "Clear the search";
    Found: "Gefunden", "Found";
    NothingFound: "Dazu gibt es keine Einstellung.", "There is no setting for that.";
    MoreAbout: "Mehr dazu", "More about it";
    WhoItIs: "Wer sie ist", "Who it is";
    HowItLooks: "Aussehen", "Looks";
    Extras: "Extras", "Extras";
    OwnLife: "Eigenleben", "A life of its own";
    OnTheDesktop: "Auf dem Desktop", "On the desktop";
    MusicAndGames: "Musik und Spiele", "Music and games";
    CalmTimes: "Ruhe", "Quiet";
    MorningEvening: "Morgens und abends", "Morning and evening";
    Hints: "Hinweise", "Hints";
    Speaking: "Sprechen", "Speaking";
    ListeningGroup: "Zuhören", "Listening";
    Sounds: "Geräusche", "Sounds";
    WhatItNotices: "Was es bemerkt", "What it notices";
    WhatItKeeps: "Was es sich merkt", "What it remembers";
    WhatGoesOut: "Was ins Internet geht", "What goes to the internet";
    NoSecrets: "Keine Geheimnisse", "No secrets";
    FullAccess: "Voller Zugriff ohne Nachfragen", "Full access without asking";
    FullAccessHelp: "Achtung: Damit schaltest du den Schutz deiner Privatsphäre ab. Deine Figur sieht sich deinen Bildschirm, einzelne Fenster, Dateien und auf Zuruf die Kamera an, ohne zu fragen. Ab und zu schaut sie von selbst hin und sagt laut etwas zu dem, was du gerade tust. Fenstertitel merkt sie sich 30 Tage. Wer mithört, kann Privates mitbekommen. Alles bleibt auf diesem Computer, Bilder werden nicht gespeichert. Gilt, bis du es wieder ausschaltest.", "Careful: this switches off the protection of your privacy. Your companion looks at your screen, at single windows, into files and, when told to, through the camera, without asking. Now and then it looks by itself and says something aloud about what you are doing. It remembers window titles for 30 days. Whoever is in earshot may hear private things. Everything stays on this computer, and pictures are not stored. Lasts until you switch it off again.";
    FullAccessSure: "Verstanden, alles erlauben", "Understood, allow everything";
    FullAccessOnlyHere: "Geht nur, wenn ausschließlich ein Sprachmodell auf diesem Computer antwortet.", "Only possible if nothing but a language model on this computer answers.";
    OthersWatch: "Wenn andere zusehen", "When others watch";
    Program: "Programm", "Program";
    Performance: "Leistung", "Performance";
    Keys: "Tasten", "Keys";
    FilesAndVersions: "Dateien und Versionen", "Files and versions";
    ChooseFigure: "Figur wählen", "Choose a figure";
    Charades: "Scharade", "Charades";
    CharadesCount: "Runde {round} von {rounds} · erraten: {score}", "Round {round} of {rounds} · guessed: {score}";
    CharadesHint: "Tipp", "Hint";
    CharadesStop: "Aufhören", "Stop";
    RingCards: "Karten", "Cards";
    PlayCards: "Karten spielen", "Play cards";
    MauMau: "Mau-Mau", "Mau-Mau";
    Blackjack: "Blackjack", "Blackjack";
    LastCard: "Last Card", "Last Card";
    CardsYou: "Du", "You";
    CardsHost: "Figur", "Figure";
    CardsGuest: "Besuch", "Visitor";
    CardsYourTurn: "Du bist dran", "Your turn";
    CardsTurn: "{name} ist dran", "It is {name}'s turn";
    CardsYouWin: "Du hast gewonnen!", "You win!";
    CardsWins: "{name} gewinnt", "{name} wins";
    CardsEven: "Unentschieden", "A draw";
    CardsDealt: "Es wird gemischt und ausgeteilt", "Shuffling and dealing";
    CardsNextRound: "Gleich geht es weiter", "Next round soon";
    CardsRoundWon: "Diese Runde geht an dich", "You win this round";
    CardsRoundLost: "Diese Runde ist verloren", "You lose this round";
    CardsBlackjack: "Blackjack!", "Blackjack!";
    CardsBust: "Mehr als 21 – verloren", "More than 21 – you lose";
    CardsRound: "Runde {round} von {rounds}", "Round {round} of {rounds}";
    CardsOne: "1 Karte", "1 card";
    CardsCount: "{count} Karten", "{count} cards";
    CardsCookie: "1 Keks", "1 cookie";
    CardsCookies: "{count} Kekse", "{count} cookies";
    CardsTotal: "Deine Karten: {total}", "Your cards: {total}";
    CardsWish: "Was soll als Nächstes kommen?", "What has to come next?";
    CardsDraw: "Ziehen", "Draw";
    CardsStock: "Kartenstapel", "Stock of cards";
    CardsDrawMany: "{count} ziehen", "Draw {count}";
    CardsKeep: "Behalten", "Keep it";
    CardsHit: "Noch eine Karte", "Another card";
    CardsStand: "Genug", "Enough";
    CardsAgain: "Nochmal", "Again";
    LookInside: "Dateien ansehen", "Look into the files";
    Reading: "Wird gelesen …", "Reading …";
    BrokenFigure: "Diese Datei lässt sich nicht als Figur lesen.", "This file cannot be read as a figure.";
    NotAFigure: "Als Figur lässt sie sich nicht verwenden.", "It cannot be used as a figure.";
    BrokenPack: "Diesen Ordner lässt das Programm aus.", "The program leaves this folder out.";
    FileSize: "Größe der Datei", "Size of the file";
    Triangles: "Dreiecke", "Triangles";
    Wings: "Flügel", "Wings";
    WingsNone: "Keine eigenen Flügelbewegungen", "No wing motions of its own";
    WingsComplete: "Falten, Schlagen und Gleiten", "Folding, beating and gliding";
    WingsIncomplete: "Unvollständig, darum stehen sie still", "Incomplete, so they stay still";
    Expressions: "Gesichtsausdrücke", "Expressions";
    Garments: "Zum An- und Ausziehen", "To put on and take off";
    MissingBones: "Fehlende Knochen", "Missing bones";
    NothingOfIt: "Keine", "None";
    ContentFolders: "Inhaltsordner", "Content folders";
    NoContentFolders: "Es gibt noch keinen. Wie man einen macht, steht in docs/PACKS.md.", "There is none yet. docs/PACKS.md says how to make one.";
    PackDances: "Tänze", "Dances";
    PackLines: "Sätze", "Lines";
    Name: "Name", "Name";
    NameHelp: "Darauf hört die Figur.\nLeer gilt der Name aus ihrer Datei.", "It listens to this name.\nEmpty: the name in its file.";
    GiveName: "Übernehmen", "Apply";
    FigureLanguage: "Sprache der Figur", "Language of the figure";
    Memories: "Erinnerungen", "Memories";
    TicTacToe: "Tic-Tac-Toe", "Tic-tac-toe";
    RingFeed: "Füttern", "Feed";
    RingPlay: "Spielen", "Play";
    RingMoreGames: "Mehr Spiele", "More games";
    RingBusy: "Beschäftigen", "Keep busy";
    RingDay: "Alltag", "Your day";
    RingAway: "Platz machen", "Make room";
    RingHands: "Schere, Stein …", "Rock, paper …";
    RingFirefly: "Glühwürmchen", "Firefly";
    RingInvite: "Einladen", "Invite";
    RingRhythm: "Im Takt", "To the beat";
    RingReminders: "Erinnerungen", "Reminders";
    RingBehind: "Nach hinten", "Behind";
    RingFront: "Nach vorn", "To front";
    RingHide: "Ausblenden", "Hide";
    Timer: "Timer", "Timer";
    Pomodoro: "Pomodoro", "Pomodoro";
    PomodoroHelp: "25 Minuten arbeiten, 5 Minuten Pause, und wieder von vorn.", "Work for 25 minutes, rest for 5, and again.";
    CancelAlarm: "Wecker löschen", "Delete the alarm";
    PomodoroGoal: "Ziel, wenn du magst …", "A goal, if you like …";
    Reminders: "Erinnerungen und Wecker", "Reminders and alarms";
    RemindOf: "Woran? Zum Beispiel: Wasser trinken", "What about? For example: drink water";
    AtATime: "Zu einer Uhrzeit", "At a time";
    AgainAndAgain: "Immer wieder", "Again and again";
    EveryDaysHelp: "Ohne Tag klingelt es nur einmal.", "Without a day it rings only once.";
    EveryHelp: "In der Ruhezeit bleibt es still. Bei Trinken oder Strecken macht es selbst mit.", "It stays silent in quiet hours. For drinking or stretching it joins in itself.";
    SetReminder: "Erinnerung stellen", "Set the reminder";
    RemindersHelp: "Du kannst auch einfach sagen: „Erinner mich alle zwei Stunden ans Trinken“.", "You can also just say: “remind me every two hours to drink”.";
    HourEarlier: "Eine Stunde früher", "One hour earlier";
    HourLater: "Eine Stunde später", "One hour later";
    MinutesEarlier: "Fünf Minuten früher", "Five minutes earlier";
    MinutesLater: "Fünf Minuten später", "Five minutes later";
    MoreOften: "Öfter", "More often";
    LessOften: "Seltener", "Less often";
    Appointments: "Termine", "Appointments";
    NewAppointment: "Was? Zum Beispiel: Zahnarzt", "What? For example: dentist";
    DropAppointment: "Termin löschen", "Delete the appointment";
    NoAppointments: "Kein Termin steht an.", "No appointment is coming up.";
    DayEarlier: "Einen Tag früher", "One day earlier";
    DayLater: "Einen Tag später", "One day later";
    Shorter: "Kürzer", "Shorter";
    Longer: "Länger", "Longer";
    When: "Wann", "When";
    AtOclock: "Um", "At";
    HowLong: "Wie lange", "How long";
    HowOften: "Alle", "Every";
    IsMeeting: "Besprechung", "Meeting";
    IsMeetingHelp: "So lange ist es still und bleibt hinter den Fenstern. Erinnerungen zeigt es nur stumm an.", "Meanwhile it is silent and stays behind the windows. Reminders only show up without sound.";
    AddAppointment: "Termin eintragen", "Add the appointment";
    AppointmentsHelp: "Zehn Minuten vorher erinnert es dich. Du kannst auch einfach sagen: „Ich habe morgen um 14 Uhr eine Stunde Meeting“.", "It reminds you ten minutes before. You can also just say: “I have a meeting tomorrow at 14:00 for an hour”.";
    MeetingUntil: "Besprechung bis", "Meeting until";
    MeetingNow: "Es ist still und bleibt aus dem Weg.", "It is silent and out of the way.";
    EndMeeting: "Beenden", "End it";
    InPublic: "Vor Publikum", "Others are watching";
    InPublicHelp: "Für Streams und Vorträge.\nErinnerungen, Fenstertitel, Tagebuch und Termine behält es für sich. Das Menü selbst zeigt sie weiter.", "For streams and talks.\nIt keeps memories, window titles, diary and appointments to itself. The menu itself still shows them.";
    InPublicNow: "Privates behält es für sich.", "It keeps private things to itself.";
    EndPublic: "Ausschalten", "Switch off";
    StillInPublic: "Dabei am Platz bleiben", "Stay put meanwhile";
    StillInPublicHelp: "Vor Publikum läuft es nicht von selbst herum.", "It does not wander about then.";
    StayHere: "Auf diesem Monitor bleiben", "Stay on this monitor";
    StayHereHelp: "Wechselt nicht mehr von selbst.\nTrägst du es auf einen anderen, bleibt es dort.", "No longer changes by itself.\nIf you carry it to another one, it stays there.";
    MorningSummary: "Überblick am Morgen", "Morning summary";
    MorningSummaryHelp: "Wetter, Termine und offene Aufgaben.\nEs sagt sie zur ersten Begrüßung des Tages.", "Weather, appointments and open tasks.\nIt tells them with the first greeting of the day.";
    EveningChat: "Plausch am Abend", "Evening chat";
    EveningChatHelp: "Fragt einmal, wie dein Tag war.\nDie Antwort kommt ins Tagebuch.", "Asks once how your day was.\nThe answer goes into the diary.";
    Coin: "Münze", "Coin";
    Dice: "Würfel", "Die";
    GuessNumber: "Zahl raten", "Guess a number";
    PlayBall: "Ball spielen", "Play ball";
    Visitors: "Bekommt Besuch", "Has visitors";
    VisitorsHelp: "Ab und zu kommt eine andere Figur vorbei.\nSie bleibt ein paar Minuten. Solange braucht die Grafikkarte mehr Speicher. Rechtsklick schickt sie heim.", "Now and then another figure drops in.\nIt stays for a few minutes. Meanwhile the graphics card needs more memory. A right-click sends it home.";
    Mischief: "Darf Streiche spielen", "May play pranks";
    MischiefHelp: "Ab und zu schubst sie den Mauszeiger weg, stellt sich vor das Fenster oder vertauscht zwei Symbole auf dem Desktop. Die Symbole kommen von selbst zurück an ihren Platz; Dateien und Programme rührt sie nie an.", "Now and then it shoves the mouse pointer away, steps in front of the window or swaps two icons on the desktop. The icons go back to their places by themselves; it never touches files or programs.";
    FourInARow: "Vier gewinnt", "Four in a row";
    Column: "Spalte", "Column";
    Read: "Lesen", "Read";
    DrinkTea: "Tee trinken", "Drink tea";
    Fish: "Angeln", "Fish";
    Sleep: "Schlafen", "Sleep";
    Television: "Fernsehen", "Watch television";
    WorkAlong: "Mitarbeiten", "Work along";
    Notepad: "Notizblock", "Notepad";
    NewSheet: "Neues Blatt", "New sheet";
    EmptySheet: "Leeres Blatt", "Empty sheet";
    WriteHere: "Schreib los, oder sag unten, womit deine Figur anfangen soll …", "Start writing, or say below what your companion should begin with …";
    SheetWish: "Was soll deine Figur tun?", "What should your companion do?";
    TellWish: "Auftrag geben", "Give the task";
    GoOnWriting: "Weiterschreiben", "Write on";
    ImproveText: "Verbessern", "Improve";
    ShortenText: "Kürzen", "Shorten";
    OnlyMarked: "Es geht nur um den markierten Teil.", "This is only about the marked part.";
    WritingNow: "Deine Figur schreibt … Du kannst weitertippen.", "Your companion is writing … You can go on typing.";
    StopWriting: "Stopp", "Stop";
    UndoWriting: "Zurücknehmen", "Take back";
    ReadAloud: "Vorlesen", "Read aloud";
    StopReading: "Aufhören", "Stop reading";
    CopyAll: "Kopieren", "Copy";
    Copied: "Kopiert!", "Copied!";
    CodeFont: "Code-Schrift", "Code font";
    ThrowAway: "Wegwerfen", "Throw away";
    ReallyThrowAway: "Wirklich weg?", "Really?";
    NotepadAlone: "Zum Mitschreiben braucht deine Figur ein Sprachmodell auf diesem Computer.", "To write along, your companion needs a language model on this computer.";
    DropQuestion: "Was soll ich damit machen?", "What should I do with it?";
    DropNote: "Auf den Notizblock", "Onto the notepad";
    DropTasks: "Als Aufgabe merken", "Make it a task";
    DropLook: "Nur ansehen", "Just look at it";
    DropNothing: "Doch nichts", "Never mind";
    Tasks: "Aufgaben", "Tasks";
    NewTask: "Neue Aufgabe …", "New task …";
    AddTask: "Aufgabe hinzufügen", "Add the task";
    TaskDone: "Erledigt", "Done";
    DropTask: "Streichen", "Remove";
    NoTasks: "Nichts zu tun. Schön!", "Nothing to do. Nice!";
    TasksHelp: "Du kannst auch einfach sagen: „Setz Milch kaufen auf die Liste“.", "You can also just say: “add buy milk to my list”.";
    Album: "Album", "Album";
    Skills: "Was es gelernt hat", "What it learned";
    SkillsHelp: "Wächst mit der Übung.", "Grows with practice.";
    Catches: "Geangelt", "Fished";
    CatchesHelp: "Mit mehr Übung beißen seltenere Dinge an.", "With more practice rarer things bite.";
    Firsts: "Erste Male", "First times";
    Wears: "Zubehör", "To wear";
    WearsHelp: "Mit der Freundschaft kommt mehr dazu.", "More comes with the friendship.";
    WearsAllHelp: "Ihr habt alles gesammelt.", "You collected all of it.";
    Nothing: "Nichts", "Nothing";
    Glasses: "Brille", "Glasses";
    Headphones: "Kopfhörer", "Headphones";
    PartyHat: "Partyhut", "Party hat";
    TopHat: "Zylinder", "Top hat";
    Crown: "Krone", "Crown";
    DanceAlong: "Zu Musik tanzen", "Dance to music";
    DanceAlongHelp: "Achtet nur auf die Lautstärke am Computer.\nVom Ton wird nichts gespeichert.", "Only pays attention to how loud it is.\nNothing of the sound is stored.";
    ComicEffects: "Kleine Zeichen", "Little signs";
    ComicEffectsHelp: "Herzen, Noten, Schweiß und Fragezeichen.\nSie erscheinen über dem Kopf.", "Hearts, notes, sweat and a question mark.\nThey show up above its head.";
    Keepsakes: "Andenken aufstellen", "Set up keepsakes";
    KeepsakesHelp: "Kissen, Pflanze und Tasse am Lieblingsplatz.\nSie stammen aus eurer gemeinsamen Zeit.", "Cushion, plant and cup at its favorite spot.\nThey come from your time together.";
    WatchGames: "Beim Spielen zuschauen", "Watch you play";
    WatchGamesHelp: "Sitzt mit Popcorn oder Controller dabei.\nDas geht auf einem anderen Bildschirm, solange ein Spiel einen ganzen ausfüllt.", "Sits by with popcorn or a controller.\nThat is on another screen, while a game fills a whole one.";
    CommentGames: "Dabei das Spiel kommentieren", "Comment on the game";
    CommentGamesHelp: "Macht dafür alle paar Minuten ein Bild vom Spiel, ohne zu fragen. Es bleibt auf diesem Computer und wird nicht gespeichert. Braucht ein Sprachmodell, das sehen kann, und freien Grafikspeicher.", "Takes a picture of the game every few minutes without asking. It stays on this computer and is not stored. Needs a language model that can see, and free graphics memory.";
    WatchGame: "Zuschauen", "Watch";
    Weather: "Wetter", "Weather";
    Off: "Aus", "Off";
    Town: "Dein Ort", "Your town";
    FindTown: "Suchen", "Find";
    Locate: "Standort automatisch bestimmen", "Find my location automatically";
    Located: "Automatischer Standort", "Automatic location";
    NotLocated: "Windows verrät den Standort nicht. Erlaube ihn in den Windows-Einstellungen unter Datenschutz und Sicherheit → Standort, auch für Desktop-Apps, oder tippe deinen Ort ein.", "Windows does not tell the location. Allow it in the Windows settings under Privacy & security → Location, for desktop apps as well, or type your town.";
    DropTown: "Ort löschen", "Delete the place";
    NoSuchTown: "Diesen Ort finde ich nicht.", "I cannot find this place.";
    WeatherUnreachable: "Der Wetterdienst antwortet nicht. Bist du mit dem Internet verbunden?", "The weather service does not answer. Are you connected to the internet?";
    WeatherHelp: "Frag einfach: „Wie wird das Wetter?“ Regen, Schnee, Gewitter, Hitze oder Frost erwähnt die Figur auch von selbst, höchstens einmal am Tag.", "Just ask: “What's the weather like?” Rain, snow, storms, heat or frost it also mentions by itself, once a day at most.";
    WeatherSource: "Der Ort geht an Open-Meteo.com, danach nur noch seine ungefähren Koordinaten. Beim automatischen Standort gehen nur diese hinaus, auf etwa einen Kilometer gerundet. Ohne Ort wird nichts abgefragt. Wetterdaten: Open-Meteo.com, CC BY 4.0.", "The place goes to Open-Meteo.com, after that only its approximate coordinates. With the automatic location only those are sent, rounded to about a kilometre. Without a place nothing is requested. Weather data by Open-Meteo.com, CC BY 4.0.";
    NoticeComputer: "Akku und Auslastung bemerken", "Notice battery and load";
    NoticeComputerHelp: "Sagt Bescheid, wenn der Akku leer wird.\nUnd wenn der Computer lange schwitzt.", "Tells you when the battery runs low.\nAnd when the computer works hard for long.";
    StartWithSystem: "Mit Windows starten", "Start with Windows";
    StartWithSystemHelp: "Ist gleich da, wenn du dich anmeldest.", "Is there as soon as you sign in.";
    Rest: "Energie", "Energy";
    Hunger: "Hunger", "Hunger";
    RestNeed: "Wie ausgeruht die Figur ist. Schlafen, eine Tasse Tee oder Fernsehen auf dem Sofa helfen.", "How rested the figure is. Sleep, a cup of tea or television on the sofa help.";
    HungerNeed: "Voll heißt satt. Gib ihr einen Apfel, Kuchen oder ein Onigiri. Ist sie satt, lehnt sie auch mal ab.", "Full means it is not hungry. Give it an apple, cake or a rice ball. If it is full, it may say no.";
    ClosenessNeed: "Streicheln und miteinander reden.", "Pet it and talk with it.";
    FunNeed: "Spielt zusammen: Schere, Stein, Papier, Verstecken, Ball oder Karten.", "Play together: rock paper scissors, hide and seek, ball or cards.";
    CuriosityNeed: "Abwechslung. Zieh ihr etwas anderes an, seht zusammen einen Film, trag sie an einen anderen Platz, spiel mit ihr oder erzähl ihr etwas. Lesen hilft auch.", "Variety. Give it something else to wear, watch a film together, carry it to another place, play with it or tell it something. Reading helps, too.";
    Closeness: "Nähe", "Closeness";
    Fun: "Spaß", "Fun";
    Curiosity: "Neues", "Novelty";
    WishesFor: "Wunsch", "Wish";
    Character: "Charakter", "Character";
    CharacterHelp: "Wächst damit, wie du mit ihr umgehst.\nDas dauert seine Zeit. Jede Figur hat ihren eigenen Charakter.", "Grows with how you treat the figure.\nThat takes its time. Every figure has its own character.";
    CharacterReset: "Auf Ursprung zurücksetzen", "Back to its origin";
    CharacterResetSure: "Wirklich? Alles Gelernte geht verloren", "Really? All it learned is lost";
    ReadTitles: "Fenstertitel ansehen", "Look at window titles";
    ReadTitlesHelp: "Erkennt daran grob, was du gerade machst.\nDafür wird kein Titel gespeichert.", "Tells roughly what you are doing.\nNo title is stored for that.";
    RememberTitles: "Fenstertitel merken", "Remember window titles";
    RememberTitlesHelp: "Du stimmst zu, dass Nudgeling Titel und Dauer deiner Fenster 30 Tage lang auf diesem Computer speichert und dem Sprachmodell mitgibt, auch einem Anbieter im Internet, falls du einen eingerichtet hast. Private Browserfenster und Passwortmanager bleiben außen vor. Beim Ausschalten wird alles gelöscht.", "You agree that Nudgeling stores title and duration of your windows on this computer for 30 days and gives them to the language model, also to a provider on the internet if you set one up. Private browser windows and password managers are left out. Switching it off deletes everything.";
    FigureVoice: "Stimme der Figur", "Voice of the figure";
    Pace: "Sprechtempo", "Speaking pace";
    Foley: "Leise Geräusche", "Quiet sounds";
    FoleyHelp: "Schritte, Tippen, die Tasse, Stift und Münzen.\nPassend zu dem, was deine Figur tut. Still in der Ruhezeit und bei Vollbild.", "Steps, typing, the cup, pen and discs in games.\nAs your companion does it. Silent in the quiet hours and in full screen.";
    FoleyVolume: "Lautstärke der Geräusche", "Volume of the sounds";
    Noises: "Laute ohne Worte", "Sounds without words";
    NoisesHelp: "Kichern, Seufzen, Gähnen oder ein „Hmpf!“\nMit der eigenen Stimme. Still in der Ruhezeit, bei Vollbild, in Terminen und wenn andere zusehen.", "Giggles, sighs, yawns or a “Hmph!”\nWith its own voice. Silent in the quiet hours, in full screen, during appointments and when others watch.";
    NoisesVolume: "Lautstärke der Laute", "Volume of those sounds";
    VoiceVivian: "Hell und ein bisschen frech.", "Bright and a little cheeky.";
    VoiceSerena: "Warm und sanft.", "Warm and gentle.";
    VoiceOnoAnna: "Leicht und verspielt.", "Light and playful.";
    VoiceSohee: "Warm und gefühlvoll.", "Warm and full of feeling.";
    VoiceRyan: "Männlich, voller Schwung.", "Male, full of energy.";
    VoiceAiden: "Männlich, sonnig und klar.", "Male, sunny and clear.";
    VoiceDylan: "Männlich, jung und natürlich.", "Male, young and natural.";
    VoiceEric: "Männlich, lebhaft und etwas rau.", "Male, lively and a little husky.";
    VoiceUncleFu: "Männlich, tief und ruhig.", "Male, deep and calm.";
    LooksForUpdates: "Nach neuen Versionen sehen", "Look for new versions";
    LooksForUpdatesHelp: "Sieht täglich nach und fragt dich.\nGeladen wird nur nach deinem Ja. Es geht um Nudgeling selbst und einmal in der Woche um llama.cpp und CrispASR, in denen die Modelle laufen. Dafür wird GitHub gefragt.", "Checks daily and asks you.\nNothing is loaded without your yes. It is about Nudgeling itself and, once a week, about llama.cpp and CrispASR, which run the models. GitHub is asked for that.";
    LookNow: "Neue Versionen", "New versions";
    LookNowHelp: "Sieht sofort nach.", "Checks right now.";
    LookNowDo: "Nachsehen", "Check";
    Wardrobe: "Garderobe", "Wardrobe";
    WardrobeHelp: "Das bringt die Datei der Figur mit. Die Namen stehen so darin.", "This comes with the file of the figure. The names are those in it.";
    WardrobeNeeded: "Bleibt an, darunter ist nichts.", "Stays on, there is nothing below it.";
    WardrobeShoes: "Schuhe", "Shoes";
    WardrobeLooks: "Aussehen", "Look";
    WardrobeOriginal: "Original", "Original";
    Diary: "Tagebuch", "Diary";
    DiaryHelp: "Abends schreibt Nudgeling auf, wie der Tag war.", "In the evening it writes down how the day was.";
    DiaryAll: "Alle Seiten", "All pages";
    ReallyRemove: "Entfernen?", "Remove?";
    RemovePhoto: "Bild entfernen", "Remove the picture";
    TearOut: "Seite entfernen", "Remove the page";
    LooksUp: "Im Internet nachsehen", "Look things up";
    LooksUpHelp: "Fragst du etwas, das Nudgeling nicht weiß, sucht es über Exa oder bei Wikipedia, bei Fragen zum laufenden Lied nur bei Wikipedia. Ins Internet gehen nur die Suchwörter.", "If you ask something Nudgeling does not know, it searches with Exa or the Wikipedia, about the song that is playing only the Wikipedia. Only the words to search for go to the internet.";
    NoticeTyping: "Tippen bemerken", "Notice typing";
    NoticeTypingHelp: "Zählt nur Tastendrücke.\nSo stört es dich nicht. Welche Tasten es sind, erfährt Nudgeling nie.", "Only counts key presses.\nThat way it does not disturb you. Nudgeling never learns which keys.";
    StrictNeeds: "Strenge Bedürfnisse", "Strict needs";
    StrictNeedsHelp: "Die Figur kann hungern.\nSie kann sich auch vernachlässigt fühlen, und die Freundschaft lässt nach. Nur wenn du das möchtest.", "The figure can starve.\nIt can also feel neglected, and the friendship fades. Only if you want that.";
    FixedPhrases: "Ohne Sprachmodell", "No language model";
    FixedPhrasesHelp: "Es antwortet kein Sprachmodell. Feste Befehle gehen trotzdem, zum Beispiel „Timer 10 Minuten“, „Setz dich“ oder „Wirf eine Münze“.", "No language model answers. Fixed commands still work, such as “timer 10 minutes”, “sit down” or “flip a coin”.";
    NoConnection: "Keine Verbindung", "No connection";
    Resting: "Macht Platz für dein Spiel", "Makes room for your game";
    RestingHelp: "Stimme und Sprachmodell geben den Grafikspeicher frei, solange du spielst. Danach kommen sie von selbst zurück. Abschalten kannst du das unter System.", "Voice and language model leave the graphics memory to your game and come back by themselves. You can switch this off under System.";
    WakingUp: "Wird gerade wach …", "Waking up …";
    VoiceMissing: "Stimme fehlt", "Voice missing";
    Ready: "Bereit", "Ready";
    ListensForName: "Hört auf seinen Namen", "Listens for its name";
    Listening: "Hört zu", "Listening";
    VoiceOff: "Stimme aus", "Voice off";
    Cheerful: "gut gelaunt", "cheerful";
    Playful: "verspielt", "playful";
    Excited: "aufgeregt", "excited";
    Calm: "entspannt", "relaxed";
    Sleepy: "müde", "tired";
    Bored: "gelangweilt", "bored";
    Grumpy: "mürrisch", "grumpy";
    SaySomething: "Sag etwas …", "Say something …";
    Send: "Senden", "Send";
    Apple: "Apfel", "Apple";
    Cake: "Kuchen", "Cake";
    Onigiri: "Onigiri", "Onigiri";
    Tea: "Tee", "Tea";
    HideAndSeek: "Verstecken", "Hide and seek";
    Dance: "Tanzen", "Dance";
    Quit: "Beenden", "Quit";
    Back: "Zurück", "Back";
    Close: "Schließen", "Close";
    UserWon: "Du hast gewonnen!", "You won!";
    AvatarWon: "Ich hab gewonnen!", "I won!";
    Draw: "Unentschieden.", "It's a draw.";
    NewRound: "Neue Runde", "New round";
    Thinking: "Hm, lass mich überlegen …", "Hm, let me think …";
    YourDisc: "Du bist dran (Gold)", "Your turn (gold)";
    YourTurn: "Du bist dran (×)", "Your turn (×)";
    Field: "Feld", "Field";
    AddFigures: "Eigene Figuren hinzufügen …", "Add your own figures …";
    AddFiguresHelp: "Lege .glb- oder .vrm-Dateien in den Ordner, dann stehen sie hier.", "Put .glb or .vrm files into the folder, then they show up here.";
    MoreFigures: "Weitere Figuren", "More figures";
    MoreFiguresNow: "aus dem Internet", "from the internet";
    MoreFiguresHelp: "Aus der Sammlung otakusoul-data auf GitHub. Vor dem Laden siehst du Größe, Urheber und Lizenz.", "From the collection otakusoul-data on GitHub. Before loading you see size, author and license.";
    LooksForFigures: "Ich sehe nach, welche es gibt …", "Looking which there are …";
    NoFigureList: "Die Liste lässt sich gerade nicht laden. Bist du mit dem Internet verbunden?", "The list cannot be loaded right now. Are you connected to the internet?";
    NoFigureFound: "So heißt keine.", "None has that name.";
    SearchFigure: "Name suchen", "Search a name";
    FanFigure: "Fan-Figur", "Fan figure";
    Take: "Nehmen", "Take";
    Language: "Sprache", "Language";
    FigureLanguageHelp: "So spricht und schreibt die Figur, und so versteht sie dich.", "The figure speaks and writes it, and understands you in it.";
    Size: "Größe", "Size";
    RagDoll: "Stoffpuppe", "Rag doll";
    RagDollHelp: "Hängt und fällt schlaff.\nSonst fängt sie sich ab.", "Hangs and falls limply.\nOtherwise it catches itself.";
    Blossom: "Blüte im Haar", "Blossom in the hair";
    BlossomHelp: "Dein Freundschaftsgeschenk.", "Your gift of friendship.";
    BlossomColor: "Farbe der Blüte", "Color of the blossom";
    Pink: "Rosa", "Pink";
    White: "Weiß", "White";
    Yellow: "Gelb", "Yellow";
    Blue: "Blau", "Blue";
    Load: "Laden …", "Load …";
    MoreDances: "Mehr Tänze", "More dances";
    MoreDancesHelp: "Acht weitere aus dem Internet.\nQuelle und Lizenz siehst du vorher.", "Eight more from the internet.\nYou see source and license first.";
    FollowWindows: "Bei gezogenen Fenstern mitmachen", "Join in when you drag windows";
    FollowWindowsHelp: "Läuft ab und zu einem Fenster hinterher, das du ziehst, und springt auf.\nSchiebst du zwei Fenster zusammen, klemmt sie dazwischen fest.", "Now and then runs after a window you drag and hops on.\nPush two windows together and it gets caught in between.";
    NudgeWindows: "Fenster anstupsen", "Nudge windows";
    NudgeWindowsHelp: "Schiebt ab und zu ein Fenster.\nManchmal macht es eins kurz schmaler oder lugt dahinter hervor. Höchstens zweimal pro Stunde.", "Pushes a window now and then.\nSometimes it makes one narrower for a while or peeks over it. At most twice an hour.";
    Lively: "Lebhaft", "Lively";
    LivelyHelp: "Kommt von selbst näher und schaut dir zu.\nEs bemerkt auch neue Fenster.", "Comes closer by itself and watches you.\nIt notices new windows as well.";
    Until: "bis", "to";
    FromEarlier: "Beginn früher", "Start earlier";
    FromLater: "Beginn später", "Start later";
    ToEarlier: "Ende früher", "End earlier";
    ToLater: "Ende später", "End later";
    QuietHours: "Ruhezeit", "Quiet hours";
    QuietHoursHelp: "Dann meldet es sich nicht von selbst.\nNur beim Start grüßt es ohne Ton. Gleiche Zeiten heißen: keine Ruhezeit.", "It does not speak up by itself then.\nIt only greets without sound when it starts. Equal times mean no quiet hours.";
    RememberTalks: "Gespräche merken", "Remember conversations";
    RememberTalksHelp: "Schreibt auf, worüber ihr redet.\nDanach fragt sie auch einmal nach, wie etwas war, das du vorhattest. Das steht auf diesem Computer. Du kannst alles ansehen und löschen.", "Writes down what you talk about.\nIt also asks once how something went that you had ahead of you. That is on this computer. You can look at all of it and delete it.";
    ShowMemories: "Erinnerungen ansehen", "Look at memories";
    KeepTalks: "Gespräche aufbewahren (Tage)", "Keep conversations (days)";
    KeepTalksHelp: "Wort für Wort, damit es darauf zurückkommen kann.\nDanach werden sie von selbst gelöscht. Sie stehen nur auf diesem Computer und in keiner Sicherung. Fragst du nach früher, liest das Sprachmodell die passenden Stellen.", "Word for word, so that it can come back to them.\nAfter that they are deleted by themselves. They are only on this computer and in no backup. If you ask about earlier, the language model reads the parts that fit.";
    KeepTalksSure: "Das löscht ältere Gespräche sofort. Klick noch einmal, wenn du das willst.", "This deletes older conversations at once. Click again if you want that.";
    ShowTalks: "Gespräche ansehen", "Look at conversations";
    Talks: "Gespräche", "Conversations";
    TalksHelp: "Was es sich daraus gemerkt hat, steht bei den Erinnerungen.", "What it remembered from them is with its memories.";
    NoTalks: "Es ist kein Gespräch aufbewahrt.", "No conversation is kept.";
    ForgetAll: "Alle Gespräche löschen", "Delete all conversations";
    ForgetAllSure: "Wirklich alle löschen?", "Really delete all?";
    NothingYet: "Noch nichts. Erzähl mir etwas!", "Nothing yet. Tell me something!";
    Forget: "Vergessen", "Forget";
    ReallyForget: "Vergessen?", "Forget?";
    ModelsLoading: "Die Modelle werden geladen. Das dauert ein paar Augenblicke.", "The models are loading. This takes a few moments.";
    VoiceFailed: "Die Stimme konnte nicht starten. Pfade und Modelle stehen in voice.toml, der Grund im Ordner logs (System → Datenordner öffnen).", "The voice could not start. Paths and models are in voice.toml, the reason is in the folder logs (System → open the data folder).";
    NoMicrophone: "Kein Mikrofon gefunden oder in voice.toml ausgeschaltet. Schreiben geht immer.", "No microphone found or switched off in voice.toml. Typing always works.";
    NoSpeakers: "Es gibt gerade kein Wiedergabegerät. Deine Figur schreibt so lange und spricht, sobald eines da ist.", "There is no playback device right now. Your figure writes until there is one, then it speaks.";
    LittleMemory: "Der Grafikspeicher war beim Laden zu voll. Ein Teil der Modelle rechnet deshalb auf dem Prozessor, Antworten dauern länger. Schließe Programme, die viel davon brauchen, und starte Nudgeling neu.", "The graphics memory was too full when the models loaded. Some of them run on the processor, so answers take longer. Close programs that need a lot of it and start Nudgeling again.";
    VoiceDisabled: "Die Stimme ist in voice.toml ausgeschaltet.", "The voice is switched off in voice.toml.";
    Volume: "Lautstärke", "Volume";
    Microphone: "Mikrofon", "Microphone";
    MicrophoneHelp: "Aus heißt: Das Gerät ist geschlossen.", "Off means: the device is closed.";
    Speakers: "Wiedergabegerät", "Playback device";
    MicrophoneDevice: "Aufnahmegerät", "Recording device";
    DeviceOfSystem: "Wie im System", "As in the system";
    DeviceGone: "Dieses Gerät ist gerade nicht da. So lange gilt das des Systems.", "This device is not there right now. Until it is back, that of the system is used.";
    SpeakersHelp: "Darüber spricht deine Figur. „Wie im System“ folgt dem Standardgerät und wechselt mit ihm.", "Your figure speaks through it. “As in the system” follows the default device and changes with it.";
    MicrophoneDeviceHelp: "Damit hört dich deine Figur. Wechselst du das Wiedergabegerät, lässt Windows das Mikrofon oft, wie es war. Wähle es dann hier.", "Your figure hears you with it. When you change the playback device, Windows often leaves the microphone as it was. Choose it here then.";
    NeedsName: "Nur auf Namen hören", "Only when called by name";
    NeedsNameHelp: "Antwortet erst, wenn du es beim Namen rufst.", "Answers only after you call it by its name.";
    BargeIn: "Unterbrechen erlauben", "Allow interrupting";
    BargeInHelp: "Du kannst dazwischenreden.\nOhne Headset besser aus, sonst hört es sich selbst.", "You can cut in.\nBetter off without a headset, or it hears itself.";
    TalkKey: "Sprechtaste", "Key to talk";
    TalkKeyHelp: "Halte sie gedrückt und sprich.\nSo lange ist das Mikrofon offen, auch wenn es sonst aus ist.", "Hold it and speak.\nThe microphone is open for as long, even if it is off otherwise.";
    LayerKey: "Hinter die Fenster und zurück", "Behind the windows and back";
    LayerKeyHelp: "Diese Taste wechselt zwischen beidem.", "This key switches between the two.";
    HideKey: "Verstecken und zurückholen", "Hide and bring back";
    HideKeyHelp: "Versteckt die Figur oder holt sie zurück.", "Hides the figure or brings it back.";
    ChooseKey: "Taste wählen", "Choose a key";
    PressKey: "Drück jetzt deine Taste … (Esc: abbrechen)", "Press your key now … (Esc: cancel)";
    DropKey: "Taste entfernen", "Remove the key";
    KeyNeedsModifier: "Diese Taste brauchst du zum Schreiben. Nimm Strg, Alt oder Windows dazu.", "You need this key to type. Add Ctrl, Alt or Windows.";
    MenuLanguage: "Sprache des Menüs", "Language of the menu";
    MenuLanguageHelp: "Die Figur hat ihre eigene, unter Figur.", "The figure has its own, under Figure.";
    LeanGraphics: "Sparsame Grafik", "Lean graphics";
    LeanGraphicsHelp: "Braucht weniger Speicher.\nEs sieht etwas anders aus. Startet die Figur neu.", "Needs less memory.\nIt looks slightly different. Restarts the figure.";
    MakesRoom: "Grafikspeicher für Spiele freigeben", "Free graphics memory for games";
    MakesRoomAlways: "Immer", "Always";
    MakesRoomAuto: "Automatisch", "Automatic";
    MakesRoomNever: "Nie", "Never";
    MakesRoomAlwaysHelp: "Macht Platz, sobald ein Spiel startet.\nFüllt es den Bildschirm, gehen Stimme und Sprachmodell. Bis es endet, gibt es nur feste Sätze ohne Stimme.", "Makes room as soon as a game starts.\nWhen it fills the screen, voice and language model go. Until it ends there are only fixed phrases without a voice.";
    MakesRoomAutoHelp: "Macht nur Platz, wenn es knapp wird.\nSonst bleiben Stimme und Sprachmodell beim Spielen da. Machen sie Platz, dann bis zum Ende des Spiels.", "Makes room only when it runs short.\nOtherwise voice and language model stay while you play. If they go, then until the game ends.";
    MakesRoomNeverHelp: "Alles bleibt geladen.\nAuch wenn ein Spiel dadurch ruckelt.", "Everything stays loaded.\nEven if a game stutters because of it.";
    Open: "Öffnen", "Open";
    About: "Über Nudgeling", "About Nudgeling";
    AboutText: "Kleine Gesellschaft für deinen Desktop.", "Little company for your desktop.";
    AboutLicence: "Freie Software unter der MIT-Lizenz. Die Lizenzen aller Teile stehen in THIRD-PARTY.txt im Programmordner.", "Free software under the MIT licence. The licences of all parts are in THIRD-PARTY.txt in the program folder.";
    WhatIsNew: "Was ist neu?", "What is new?";
    NotReleased: "Noch unveröffentlicht", "Not released yet";
    ThisVersion: "deine Version", "your version";
    ChangesAdded: "Neu", "New";
    ChangesChanged: "Geändert", "Changed";
    ChangesRemoved: "Entfernt", "Removed";
    ChangesFixed: "Behoben", "Fixed";
    ChangesSecurity: "Sicherheit", "Security";
    DataFolder: "Datenordner", "Data folder";
    DataFolderHelp: "Eigene Figuren, voice.toml, apps.toml und Protokolle.", "Your own figures, voice.toml, apps.toml and logs.";
    Yes: "Ja", "Yes";
    No: "Nein", "No";
    YesForSession: "Ja, für diese Sitzung", "Yes, for this session";
}

/// Languages of the menu, each by its own name.
pub const UI_LANGUAGES: [(UiLanguage, &str); 2] =
    [(UiLanguage::De, "Deutsch"), (UiLanguage::En, "English")];

/// A language of the figure by its own name.
#[must_use]
pub const fn spoken_name(language: Language) -> &'static str {
    match language {
        Language::De => "Deutsch",
        Language::En => "English",
        Language::Fr => "Français",
        Language::Es => "Español",
        Language::It => "Italiano",
        Language::Pt => "Português",
        Language::Ru => "Русский",
        Language::Zh => "中文",
        Language::Ja => "日本語",
        Language::Ko => "한국어",
    }
}

/// The size of a file in words: "1,5 MB".
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn bytes(language: UiLanguage, bytes: u64) -> String {
    let (number, unit) = match bytes {
        0..1_000 => return format!("{bytes} B"),
        1_000..1_000_000 => (bytes as f64 / 1e3, "kB"),
        _ => (bytes as f64 / 1e6, "MB"),
    };
    let number = format!("{number:.1}");
    match language {
        UiLanguage::De => format!("{} {unit}", number.replace('.', ",")),
        UiLanguage::En => format!("{number} {unit}"),
    }
}

/// The text for a snack.
#[must_use]
pub const fn food(food: Food) -> T {
    match food {
        Food::Apple => T::Apple,
        Food::Cake => T::Cake,
        Food::Onigiri => T::Onigiri,
        Food::Tea => T::Tea,
    }
}

/// How a voice sounds.
#[must_use]
pub const fn figure_voice(voice: FigureVoice) -> T {
    match voice {
        FigureVoice::Vivian => T::VoiceVivian,
        FigureVoice::Serena => T::VoiceSerena,
        FigureVoice::OnoAnna => T::VoiceOnoAnna,
        FigureVoice::Sohee => T::VoiceSohee,
        FigureVoice::Ryan => T::VoiceRyan,
        FigureVoice::Aiden => T::VoiceAiden,
        FigureVoice::Dylan => T::VoiceDylan,
        FigureVoice::Eric => T::VoiceEric,
        FigureVoice::UncleFu => T::VoiceUncleFu,
    }
}

/// What a voice is called, in every language.
#[must_use]
pub const fn name_of_voice(voice: FigureVoice) -> &'static str {
    match voice {
        FigureVoice::Vivian => "Vivian",
        FigureVoice::Serena => "Serena",
        FigureVoice::OnoAnna => "Ono Anna",
        FigureVoice::Sohee => "Sohee",
        FigureVoice::Ryan => "Ryan",
        FigureVoice::Aiden => "Aiden",
        FigureVoice::Dylan => "Dylan",
        FigureVoice::Eric => "Eric",
        FigureVoice::UncleFu => "Uncle Fu",
    }
}

/// Name of a choice and what it does.
#[must_use]
pub const fn makes_room(choice: MakesRoom) -> (T, T) {
    match choice {
        MakesRoom::Always => (T::MakesRoomAlways, T::MakesRoomAlwaysHelp),
        MakesRoom::Auto => (T::MakesRoomAuto, T::MakesRoomAutoHelp),
        MakesRoom::Never => (T::MakesRoomNever, T::MakesRoomNeverHelp),
    }
}

/// Name of something it does for a while.
#[must_use]
pub const fn activity(activity: Activity) -> T {
    match activity {
        Activity::Read => T::Read,
        Activity::Tea => T::DrinkTea,
        Activity::Fish => T::Fish,
        Activity::Sleep => T::Sleep,
        Activity::Work => T::WorkAlong,
        Activity::Watch => T::WatchGame,
        Activity::Television => T::Television,
        Activity::Cards => T::PlayCards,
    }
}

/// Name of a mood.
#[must_use]
pub const fn mood(mood: MoodLabel) -> T {
    match mood {
        MoodLabel::Cheerful => T::Cheerful,
        MoodLabel::Playful => T::Playful,
        MoodLabel::Excited => T::Excited,
        MoodLabel::Calm => T::Calm,
        MoodLabel::Sleepy => T::Sleepy,
        MoodLabel::Bored => T::Bored,
        MoodLabel::Grumpy => T::Grumpy,
    }
}

/// Name of something to wear.
#[must_use]
pub const fn accessory(accessory: Accessory) -> T {
    match accessory {
        Accessory::None => T::Nothing,
        Accessory::Glasses => T::Glasses,
        Accessory::Headphones => T::Headphones,
        Accessory::PartyHat => T::PartyHat,
        Accessory::TopHat => T::TopHat,
        Accessory::Crown => T::Crown,
    }
}

/// Name of a color of the blossom.
#[must_use]
pub const fn blossom(color: BlossomColor) -> T {
    match color {
        BlossomColor::Pink => T::Pink,
        BlossomColor::White => T::White,
        BlossomColor::Yellow => T::Yellow,
        BlossomColor::Blue => T::Blue,
    }
}

/// With a capital letter at the start.
#[must_use]
pub fn capitalized(words: &str) -> String {
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// The line about the friendship, without the heart.
#[must_use]
pub fn together(language: UiLanguage, title: &str, days: u32) -> String {
    let title = capitalized(title);
    let word = match (language, days) {
        (UiLanguage::De, 1) => "Tag zusammen",
        (UiLanguage::De, _) => "Tage zusammen",
        (UiLanguage::En, 1) => "day together",
        (UiLanguage::En, _) => "days together",
    };
    format!("{title} · {days} {word}")
}

/// A full hour of the day.
#[must_use]
pub fn clock(language: UiLanguage, minutes: u16) -> String {
    let hour = minutes / 60;
    match language {
        UiLanguage::De => format!("{hour} Uhr"),
        UiLanguage::En => format!("{hour}:00"),
    }
}

/// A time of day.
#[must_use]
pub fn time(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// How long something takes.
#[must_use]
pub fn length(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// A day from today on.
#[must_use]
pub fn day(language: UiLanguage, ahead: u16) -> String {
    match (language, ahead) {
        (UiLanguage::De, 0) => "heute".to_owned(),
        (UiLanguage::De, 1) => "morgen".to_owned(),
        (UiLanguage::De, 2) => "übermorgen".to_owned(),
        (UiLanguage::De, days) => format!("in {days} Tagen"),
        (UiLanguage::En, 0) => "today".to_owned(),
        (UiLanguage::En, 1) => "tomorrow".to_owned(),
        (UiLanguage::En, days) => format!("in {days} days"),
    }
}

/// Short and full names of the days, Monday first.
#[must_use]
pub const fn weekdays(language: UiLanguage) -> [(&'static str, &'static str); 7] {
    match language {
        UiLanguage::De => [
            ("Mo", "Montag"),
            ("Di", "Dienstag"),
            ("Mi", "Mittwoch"),
            ("Do", "Donnerstag"),
            ("Fr", "Freitag"),
            ("Sa", "Samstag"),
            ("So", "Sonntag"),
        ],
        UiLanguage::En => [
            ("Mon", "Monday"),
            ("Tue", "Tuesday"),
            ("Wed", "Wednesday"),
            ("Thu", "Thursday"),
            ("Fri", "Friday"),
            ("Sat", "Saturday"),
            ("Sun", "Sunday"),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_exists_in_every_language() {
        for (language, name) in UI_LANGUAGES {
            assert!(!name.is_empty());
            for text in T::ALL {
                assert!(!text.get(language).trim().is_empty(), "{text:?}");
            }
        }
        for language in Language::ALL {
            assert!(!spoken_name(language).is_empty());
        }
    }

    #[test]
    fn friendship_and_hours_are_worded() {
        assert_eq!(
            together(UiLanguage::De, "gute Freunde", 1),
            "Gute Freunde · 1 Tag zusammen"
        );
        assert_eq!(together(UiLanguage::En, "", 2), " · 2 days together");
        assert_eq!(clock(UiLanguage::De, 1320), "22 Uhr");
        assert_eq!(clock(UiLanguage::En, 480), "8:00");
        assert_eq!(time(485), "08:05");
        assert_eq!((length(45), length(60)), ("45 min".into(), "1 h".into()));
        assert_eq!(length(90), "1 h 30 min");
        assert_eq!(day(UiLanguage::De, 1), "morgen");
        assert_eq!(day(UiLanguage::En, 3), "in 3 days");
    }
}

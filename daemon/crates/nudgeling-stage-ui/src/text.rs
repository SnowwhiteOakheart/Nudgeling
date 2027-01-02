//! Texts of the menu and of the buttons in every language of the menu. What the
//! figure says comes from the daemon. A help with a line break is short up to
//! there; the settings unfold the rest on a click.

use nudgeling_protocol::{
    Accessory, Activity, BlossomColor, Ears, FigureVoice, Food, Language, MakesRoom, MoodLabel,
    UiLanguage,
};

macro_rules! texts {
    ($($name:ident: $de:literal, $en:literal, $zh:literal;)+) => {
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
                match self { $(T::$name => language.pick($de, $en, $zh),)+ }
            }
        }
    };
}

texts! {
    Settings: "Einstellungen", "Settings", "设置";
    Figure: "Figur", "Figure", "角色";
    Behaviour: "Verhalten", "Behavior", "行为";
    Daily: "Tagesablauf", "Daily life", "日常";
    VoiceTab: "Stimme und Ton", "Voice and sound", "语音和声音";
    Privacy: "Privatsphäre", "Privacy", "隐私";
    System: "System", "System", "系统";
    SearchSetting: "Suchen …", "Search …", "搜索……";
    ClearSearch: "Suche leeren", "Clear the search", "清除搜索";
    Found: "Gefunden", "Found", "搜索结果";
    NothingFound: "Dazu gibt es keine Einstellung.", "There is no setting for that.", "没有相关的设置。";
    MoreAbout: "Mehr dazu", "More about it", "了解更多";
    WhoItIs: "Wer sie ist", "Who it is", "它是谁";
    HowItLooks: "Aussehen", "Looks", "外观";
    Extras: "Extras", "Extras", "附加内容";
    OwnLife: "Eigenleben", "A life of its own", "自己的生活";
    OnTheDesktop: "Auf dem Desktop", "On the desktop", "在桌面上";
    MusicAndGames: "Musik und Spiele", "Music and games", "音乐和游戏";
    CalmTimes: "Ruhe", "Quiet", "安静";
    MorningEvening: "Morgens und abends", "Morning and evening", "早晨和晚上";
    Breaks: "Pausen", "Breaks", "休息";
    Hints: "Hinweise", "Hints", "提示";
    Speaking: "Sprechen", "Speaking", "说话";
    ListeningGroup: "Zuhören", "Listening", "聆听";
    Sounds: "Geräusche", "Sounds", "声响";
    WhatItNotices: "Was es bemerkt", "What it notices", "它会注意到什么";
    WhatItKeeps: "Was es sich merkt", "What it remembers", "它会记住什么";
    WhatGoesOut: "Was ins Internet geht", "What goes to the internet", "什么会发送到互联网";
    NoSecrets: "Keine Geheimnisse", "No secrets", "毫无秘密";
    FullAccess: "Voller Zugriff ohne Nachfragen", "Full access without asking", "完全访问，不再询问";
    FullAccessHelp: "Achtung: Damit schaltest du den Schutz deiner Privatsphäre ab. Deine Figur sieht sich deinen Bildschirm, einzelne Fenster, Dateien und auf Zuruf die Kamera an, ohne zu fragen. Ab und zu schaut sie von selbst hin und sagt laut etwas zu dem, was du gerade tust. Fenstertitel und gespielte Lieder merkt sie sich 30 Tage, das kannst du oben einzeln ausschalten. Wer mithört, kann Privates mitbekommen. Alles bleibt auf diesem Computer, Bilder werden nicht gespeichert. Gilt, bis du es wieder ausschaltest.", "Careful: this switches off the protection of your privacy. Your companion looks at your screen, at single windows, into files and, when told to, through the camera, without asking. Now and then it looks by itself and says something aloud about what you are doing. It remembers window titles and the songs you play for 30 days, which you can switch off one by one above. Whoever is in earshot may hear private things. Everything stays on this computer, and pictures are not stored. Lasts until you switch it off again.", "注意：这会关闭对你隐私的保护。你的角色会不经询问就查看你的屏幕、单个窗口和文件，并在你要求时使用摄像头。它偶尔会自己看一眼，并对你正在做的事大声发表看法。窗口标题和播放过的歌曲会保留 30 天，你可以在上方逐项关闭。旁边的人可能会听到私密内容。一切都留在这台电脑上，图片不会保存。此设置一直有效，直到你把它关掉。";
    FullAccessSure: "Verstanden, alles erlauben", "Understood, allow everything", "明白，全部允许";
    FullAccessOnlyHere: "Geht nur, wenn ausschließlich ein Sprachmodell auf diesem Computer antwortet.", "Only possible if nothing but a language model on this computer answers.", "只有当仅由这台电脑上的语言模型回答时才可用。";
    OthersWatch: "Wenn andere zusehen", "When others watch", "有别人在看时";
    Program: "Programm", "Program", "程序";
    Performance: "Leistung", "Performance", "性能";
    Keys: "Tasten", "Keys", "按键";
    FilesAndVersions: "Dateien und Versionen", "Files and versions", "文件和版本";
    ChooseFigure: "Figur wählen", "Choose a figure", "选择角色";
    Charades: "Scharade", "Charades", "你演我猜";
    CharadesCount: "Runde {round} von {rounds} · erraten: {score}", "Round {round} of {rounds} · guessed: {score}", "第 {round}/{rounds} 轮 · 猜对：{score}";
    CharadesHint: "Tipp", "Hint", "提示";
    CharadesStop: "Aufhören", "Stop", "不玩了";
    RingCards: "Karten", "Cards", "纸牌";
    PlayCards: "Karten spielen", "Play cards", "打牌";
    MauMau: "Mau-Mau", "Mau-Mau", "Mau-Mau";
    Blackjack: "Blackjack", "Blackjack", "21点";
    LastCard: "Last Card", "Last Card", "Last Card";
    CardsYou: "Du", "You", "你";
    CardsHost: "Figur", "Figure", "角色";
    CardsGuest: "Besuch", "Visitor", "客人";
    CardsYourTurn: "Du bist dran", "Your turn", "轮到你了";
    CardsTurn: "{name} ist dran", "It is {name}'s turn", "轮到{name}了";
    CardsYouWin: "Du hast gewonnen!", "You win!", "你赢了！";
    CardsWins: "{name} gewinnt", "{name} wins", "{name}赢了";
    CardsEven: "Unentschieden", "A draw", "平局";
    CardsDealt: "Es wird gemischt und ausgeteilt", "Shuffling and dealing", "正在洗牌和发牌";
    CardsNextRound: "Gleich geht es weiter", "Next round soon", "马上开始下一轮";
    CardsRoundWon: "Diese Runde geht an dich", "You win this round", "这一轮你赢了";
    CardsRoundLost: "Diese Runde ist verloren", "You lose this round", "这一轮你输了";
    CardsBlackjack: "Blackjack!", "Blackjack!", "21点！";
    CardsBust: "Mehr als 21 – verloren", "More than 21 – you lose", "超过 21 点，输了";
    CardsRound: "Runde {round} von {rounds}", "Round {round} of {rounds}", "第 {round}/{rounds} 轮";
    CardsOne: "1 Karte", "1 card", "1 张牌";
    CardsCount: "{count} Karten", "{count} cards", "{count} 张牌";
    CardsCookie: "1 Keks", "1 cookie", "1 块饼干";
    CardsCookies: "{count} Kekse", "{count} cookies", "{count} 块饼干";
    CardsTotal: "Deine Karten: {total}", "Your cards: {total}", "你的点数：{total}";
    CardsWish: "Was soll als Nächstes kommen?", "What has to come next?", "接下来要出什么？";
    CardsDraw: "Ziehen", "Draw", "摸牌";
    CardsStock: "Kartenstapel", "Stock of cards", "牌堆";
    CardsDrawMany: "{count} ziehen", "Draw {count}", "摸 {count} 张";
    CardsKeep: "Behalten", "Keep it", "留着";
    CardsHit: "Noch eine Karte", "Another card", "再来一张";
    CardsStand: "Genug", "Enough", "够了";
    CardsAgain: "Nochmal", "Again", "再来一局";
    LookInside: "Dateien ansehen", "Look into the files", "查看文件内容";
    Reading: "Wird gelesen …", "Reading …", "正在读取……";
    BrokenFigure: "Diese Datei lässt sich nicht als Figur lesen.", "This file cannot be read as a figure.", "无法把这个文件作为角色读取。";
    NotAFigure: "Als Figur lässt sie sich nicht verwenden.", "It cannot be used as a figure.", "它不能用作角色。";
    BrokenPack: "Diesen Ordner lässt das Programm aus.", "The program leaves this folder out.", "程序会跳过这个文件夹。";
    FileSize: "Größe der Datei", "Size of the file", "文件大小";
    Triangles: "Dreiecke", "Triangles", "三角面";
    Wings: "Flügel", "Wings", "翅膀";
    WingsNone: "Keine eigenen Flügelbewegungen", "No wing motions of its own", "没有自带的翅膀动作";
    WingsComplete: "Falten, Schlagen und Gleiten", "Folding, beating and gliding", "收拢、扇动和滑翔";
    WingsIncomplete: "Unvollständig, darum stehen sie still", "Incomplete, so they stay still", "不完整，所以翅膀不动";
    Expressions: "Gesichtsausdrücke", "Expressions", "表情";
    Garments: "Zum An- und Ausziehen", "To put on and take off", "可穿脱的衣物";
    MissingBones: "Fehlende Knochen", "Missing bones", "缺少的骨骼";
    NothingOfIt: "Keine", "None", "无";
    ContentFolders: "Inhaltsordner", "Content folders", "内容文件夹";
    NoContentFolders: "Es gibt noch keinen. Wie man einen macht, steht in docs/PACKS.md.", "There is none yet. docs/PACKS.md says how to make one.", "还没有。制作方法见 docs/PACKS.md。";
    PackDances: "Tänze", "Dances", "舞蹈";
    PackLines: "Sätze", "Lines", "台词";
    Name: "Name", "Name", "名字";
    NameHelp: "Darauf hört die Figur.\nLeer gilt der Name aus ihrer Datei.", "It listens to this name.\nEmpty: the name in its file.", "角色听到这个名字会回应。\n留空则使用文件中的名字。";
    GiveName: "Übernehmen", "Apply", "应用";
    FigureLanguage: "Sprache der Figur", "Language of the figure", "角色的语言";
    Memories: "Erinnerungen", "Memories", "记忆";
    TicTacToe: "Tic-Tac-Toe", "Tic-tac-toe", "井字棋";
    RingFeed: "Füttern", "Feed", "喂食";
    RingPlay: "Spielen", "Play", "玩耍";
    RingMoreGames: "Mehr Spiele", "More games", "更多游戏";
    RingBusy: "Beschäftigen", "Keep busy", "找点事做";
    RingDay: "Alltag", "Your day", "日常";
    RingAway: "Platz machen", "Make room", "让开";
    RingHands: "Schere, Stein …", "Rock, paper …", "石头剪刀布";
    RingFirefly: "Glühwürmchen", "Firefly", "萤火虫";
    RingComeClose: "Näher kommen", "Come closer", "靠近点";
    RingStepBack: "Zurückgehen", "Step back", "退后";
    RingInvite: "Einladen", "Invite", "邀请";
    RingRhythm: "Im Takt", "To the beat", "跟着节拍";
    RingReminders: "Erinnerungen", "Reminders", "提醒";
    RingBehind: "Nach hinten", "Behind", "到后面";
    RingFront: "Nach vorn", "To front", "到前面";
    RingDress: "Umziehen", "Clothes", "换装";
    RingHide: "Ausblenden", "Hide", "隐藏";
    Timer: "Timer", "Timer", "计时器";
    Pomodoro: "Pomodoro", "Pomodoro", "番茄钟";
    PomodoroHelp: "25 Minuten arbeiten, 5 Minuten Pause, und wieder von vorn.", "Work for 25 minutes, rest for 5, and again.", "工作 25 分钟，休息 5 分钟，如此循环。";
    CancelAlarm: "Wecker löschen", "Delete the alarm", "删除闹钟";
    PomodoroGoal: "Ziel, wenn du magst …", "A goal, if you like …", "想要的话，写个目标……";
    Reminders: "Erinnerungen und Wecker", "Reminders and alarms", "提醒和闹钟";
    RemindOf: "Woran? Zum Beispiel: Wasser trinken", "What about? For example: drink water", "提醒什么？例如：喝水";
    AtATime: "Zu einer Uhrzeit", "At a time", "在某个时间";
    AgainAndAgain: "Immer wieder", "Again and again", "反复提醒";
    EveryDaysHelp: "Ohne Tag klingelt es nur einmal.", "Without a day it rings only once.", "不选日期就只响一次。";
    EveryHelp: "In der Ruhezeit bleibt es still. Bei Trinken oder Strecken macht es selbst mit.", "It stays silent in quiet hours. For drinking or stretching it joins in itself.", "安静时段不会出声。喝水或伸展时，它会跟着一起做。";
    SetReminder: "Erinnerung stellen", "Set the reminder", "设置提醒";
    RemindersHelp: "Du kannst auch einfach sagen: „Erinner mich alle zwei Stunden ans Trinken“.", "You can also just say: “remind me every two hours to drink”.", "你也可以直接说：“每两个小时提醒我喝水”。";
    HourEarlier: "Eine Stunde früher", "One hour earlier", "提前一小时";
    HourLater: "Eine Stunde später", "One hour later", "推后一小时";
    MinutesEarlier: "Fünf Minuten früher", "Five minutes earlier", "提前五分钟";
    MinutesLater: "Fünf Minuten später", "Five minutes later", "推后五分钟";
    MoreOften: "Öfter", "More often", "更频繁";
    LessOften: "Seltener", "Less often", "不那么频繁";
    Appointments: "Termine", "Appointments", "日程";
    NewAppointment: "Was? Zum Beispiel: Zahnarzt", "What? For example: dentist", "什么事？例如：看牙医";
    DropAppointment: "Termin löschen", "Delete the appointment", "删除日程";
    NoAppointments: "Kein Termin steht an.", "No appointment is coming up.", "近期没有日程。";
    DayEarlier: "Einen Tag früher", "One day earlier", "提前一天";
    DayLater: "Einen Tag später", "One day later", "推后一天";
    Shorter: "Kürzer", "Shorter", "缩短";
    Longer: "Länger", "Longer", "延长";
    When: "Wann", "When", "日期";
    AtOclock: "Um", "At", "时间";
    HowLong: "Wie lange", "How long", "时长";
    HowOften: "Alle", "Every", "每隔";
    IsMeeting: "Besprechung", "Meeting", "会议";
    IsMeetingHelp: "So lange ist es still und bleibt hinter den Fenstern. Erinnerungen zeigt es nur stumm an.", "Meanwhile it is silent and stays behind the windows. Reminders only show up without sound.", "会议期间它保持安静，并待在窗口后面。提醒只会无声显示。";
    AddAppointment: "Termin eintragen", "Add the appointment", "添加日程";
    AppointmentsHelp: "Zehn Minuten vorher erinnert es dich. Du kannst auch einfach sagen: „Ich habe morgen um 14 Uhr eine Stunde Meeting“.", "It reminds you ten minutes before. You can also just say: “I have a meeting tomorrow at 14:00 for an hour”.", "它会提前十分钟提醒你。你也可以直接说：“我明天14点有一个小时的会”。";
    MeetingUntil: "Besprechung bis", "Meeting until", "会议到";
    MeetingNow: "Es ist still und bleibt aus dem Weg.", "It is silent and out of the way.", "它保持安静，不打扰你。";
    EndMeeting: "Beenden", "End it", "结束";
    InPublic: "Vor Publikum", "Others are watching", "有观众时";
    InPublicHelp: "Für Streams und Vorträge.\nErinnerungen, Fenstertitel, Tagebuch und Termine behält es für sich. Das Menü selbst zeigt sie weiter.", "For streams and talks.\nIt keeps memories, window titles, diary and appointments to itself. The menu itself still shows them.", "适合直播和演讲。\n它不会说出记忆、窗口标题、日记和日程。菜单本身仍会显示这些内容。";
    InPublicNow: "Privates behält es für sich.", "It keeps private things to itself.", "它不会说出私密内容。";
    EndPublic: "Ausschalten", "Switch off", "关闭";
    StillInPublic: "Dabei am Platz bleiben", "Stay put meanwhile", "期间待在原地";
    StillInPublicHelp: "Vor Publikum läuft es nicht von selbst herum.", "It does not wander about then.", "有观众时，它不会自己到处走。";
    StayHere: "Auf diesem Monitor bleiben", "Stay on this monitor", "留在这个显示器上";
    StayHereHelp: "Wechselt nicht mehr von selbst.\nTrägst du es auf einen anderen, bleibt es dort.", "No longer changes by itself.\nIf you carry it to another one, it stays there.", "不再自己换显示器。\n如果你把它带到另一个显示器，它就留在那里。";
    MorningSummary: "Überblick am Morgen", "Morning summary", "早晨概览";
    MorningSummaryHelp: "Wetter, Termine und offene Aufgaben.\nEs sagt sie zur ersten Begrüßung des Tages.", "Weather, appointments and open tasks.\nIt tells them with the first greeting of the day.", "天气、日程和未完成的任务。\n它会在当天第一次问候时告诉你。";
    Closing: "Feierabend", "End of the working day", "下班";
    ClosingHelp: "Geht durch, was noch offen ist.\nEs fragt, was morgen zuerst dran ist, und erinnert dich am nächsten Morgen daran.", "Goes through your open tasks.\nIt asks what comes first tomorrow and reminds you the next morning.", "到点时回顾还没做完的事。\n它会问你明天先做什么，第二天早上提醒你。";
    ClosingTime: "Feierabend um", "Ends at", "下班时间";
    ClosingEarlier: "Feierabend früher", "End the day earlier", "早点下班";
    ClosingLater: "Feierabend später", "End the day later", "晚点下班";
    EveningChat: "Plausch am Abend", "Evening chat", "晚间闲聊";
    EveningChatHelp: "Fragt einmal, wie dein Tag war.\nDie Antwort kommt ins Tagebuch.", "Asks once how your day was.\nThe answer goes into the diary.", "问一次你今天过得怎么样。\n你的回答会写进日记。";
    DrinkReminder: "Ans Trinken erinnern", "Remind me to drink", "提醒我喝水";
    DrinkReminderHelp: "Nach so vielen Minuten am Computer.\nEs trinkt dann selbst ein Glas mit.", "After so many minutes at the computer.\nIt has a glass itself then.", "使用电脑这么多分钟后提醒。\n它自己也会喝一杯。";
    EyesReminder: "Augenpause", "Rest for the eyes", "让眼睛休息";
    EyesReminderHelp: "Zwanzig Sekunden in die Ferne schauen.\nAlle so viele Minuten schaut es mit dir und sagt Bescheid, wenn die Zeit um ist.", "Look into the distance for twenty seconds.\nEvery so many minutes it looks with you and tells you when it is over.", "看远处二十秒。\n每隔这么多分钟和你一起看，时间到了会告诉你。";
    MovesReminder: "Gemeinsam bewegen", "Move together", "一起活动";
    MovesReminderHelp: "Eine Minute Lockerungsübungen.\nAlle so viele Minuten, für Schultern, Nacken und Finger. Arbeitest du weiter, hört es auf und fragt seltener.", "A minute of loosening exercises.\nEvery so many minutes, for shoulders, neck and fingers. If you work on, it stops and asks less often.", "一分钟的放松练习。\n每隔这么多分钟，活动肩膀、脖子和手指。如果你继续工作，它会停下来，以后少提醒。";
    Coin: "Münze", "Coin", "抛硬币";
    Dice: "Würfel", "Die", "骰子";
    GuessNumber: "Zahl raten", "Guess a number", "猜数字";
    PlayBall: "Ball spielen", "Play ball", "玩球";
    Visitors: "Bekommt Besuch", "Has visitors", "接待客人";
    VisitorsHelp: "Ab und zu kommt eine andere Figur vorbei.\nSie bleibt ein paar Minuten. Solange braucht die Grafikkarte mehr Speicher. Rechtsklick schickt sie heim.", "Now and then another figure drops in.\nIt stays for a few minutes. Meanwhile the graphics card needs more memory. A right-click sends it home.", "偶尔会有另一个角色来串门。\n客人会待几分钟，期间显卡需要更多显存。右键点击可以送客人回家。";
    Mischief: "Darf Streiche spielen", "May play pranks", "允许恶作剧";
    MischiefHelp: "Ab und zu schubst sie den Mauszeiger weg, stellt sich vor das Fenster oder vertauscht zwei Symbole auf dem Desktop. Die Symbole kommen von selbst zurück an ihren Platz; Dateien und Programme rührt sie nie an.", "Now and then it shoves the mouse pointer away, steps in front of the window or swaps two icons on the desktop. The icons go back to their places by themselves; it never touches files or programs.", "它偶尔会推开鼠标指针、站到窗口前面，或者交换桌面上的两个图标。图标会自己回到原位；它绝不会碰文件和程序。";
    FourInARow: "Vier gewinnt", "Four in a row", "四子棋";
    Column: "Spalte", "Column", "列";
    Read: "Lesen", "Read", "看书";
    DrinkTea: "Tee trinken", "Drink tea", "喝茶";
    Fish: "Angeln", "Fish", "钓鱼";
    Sleep: "Schlafen", "Sleep", "睡觉";
    Television: "Fernsehen", "Watch television", "看电视";
    WorkAlong: "Mitarbeiten", "Work along", "一起工作";
    Notepad: "Notizblock", "Notepad", "记事本";
    NewSheet: "Neues Blatt", "New sheet", "新的一页";
    EmptySheet: "Leeres Blatt", "Empty sheet", "空白页";
    WriteHere: "Schreib los, oder sag unten, womit deine Figur anfangen soll …", "Start writing, or say below what your companion should begin with …", "直接开始写，或者在下面告诉角色该从哪里写起……";
    SheetWish: "Was soll deine Figur tun?", "What should your companion do?", "想让角色做什么？";
    TellWish: "Auftrag geben", "Give the task", "交给它";
    GoOnWriting: "Weiterschreiben", "Write on", "续写";
    ImproveText: "Verbessern", "Improve", "润色";
    ShortenText: "Kürzen", "Shorten", "缩短";
    OnlyMarked: "Es geht nur um den markierten Teil.", "This is only about the marked part.", "只处理选中的部分。";
    WritingNow: "Deine Figur schreibt … Du kannst weitertippen.", "Your companion is writing … You can go on typing.", "角色正在写……你可以继续打字。";
    StopWriting: "Stopp", "Stop", "停止";
    UndoWriting: "Zurücknehmen", "Take back", "撤销";
    ReadAloud: "Vorlesen", "Read aloud", "朗读";
    StopReading: "Aufhören", "Stop reading", "停止朗读";
    CopyAll: "Kopieren", "Copy", "复制";
    Copied: "Kopiert!", "Copied!", "已复制！";
    CodeFont: "Code-Schrift", "Code font", "代码字体";
    ThrowAway: "Wegwerfen", "Throw away", "扔掉";
    ReallyThrowAway: "Wirklich weg?", "Really?", "真的扔掉？";
    NotepadAlone: "Zum Mitschreiben braucht deine Figur ein Sprachmodell auf diesem Computer.", "To write along, your companion needs a language model on this computer.", "要一起写作，角色需要这台电脑上的语言模型。";
    DropQuestion: "Was soll ich damit machen?", "What should I do with it?", "要我拿它做什么？";
    DropRead: "Vorlesen", "Read it aloud", "朗读";
    DropNote: "Auf den Notizblock", "Onto the notepad", "放进记事本";
    DropTasks: "Als Aufgabe merken", "Make it a task", "记为任务";
    DropLook: "Nur ansehen", "Just look at it", "只看看";
    DropNothing: "Doch nichts", "Never mind", "算了";
    Tasks: "Aufgaben", "Tasks", "任务";
    NewTask: "Neue Aufgabe …", "New task …", "新任务……";
    AddTask: "Aufgabe hinzufügen", "Add the task", "添加任务";
    TaskDone: "Erledigt", "Done", "完成";
    DropTask: "Streichen", "Remove", "移除";
    NoTasks: "Nichts zu tun. Schön!", "Nothing to do. Nice!", "没什么要做的，真好！";
    TasksHelp: "Du kannst auch einfach sagen: „Setz Milch kaufen auf die Liste“.", "You can also just say: “add buy milk to my list”.", "你也可以直接说：“把买牛奶加到清单里”。";
    Album: "Album", "Album", "相册";
    Skills: "Was es gelernt hat", "What it learned", "它学会了什么";
    SkillsHelp: "Wächst mit der Übung.", "Grows with practice.", "越练越熟练。";
    Finds: "Fundstücke", "Finds", "捡到的小东西";
    FindsHelp: "Findet es, während du am Computer arbeitest, selten auch etwas Kostbares.", "Found while you work at the computer, seldom something precious.", "在你用电脑工作时找到的，偶尔会有珍贵的东西。";
    DailyNew: "Jeden Tag etwas Neues", "Something new every day", "每天一点新鲜事";
    DailyNewHelp: "Eine Frage des Tages oder ein frühes Fundstück.\nWas du antwortest, schreibt es in sein Tagebuch. Am Anfang eines Monats sagt es dir, dass dort ein Rückblick steht. Wer einen Tag auslässt, verpasst nichts.", "A question of the day or an early find.\nIt writes your answer into its diary. When a month begins, it tells you that there is a look back. Nobody misses anything by skipping a day.", "每日一问，或者早早捡到的小东西。\n你的回答会写进它的日记。新的一个月开始时，它会告诉你日记里有回顾。少来一天也不会错过什么。";
    Gallery: "Mehr Inhalte", "More content", "更多内容";
    GalleryHelp: "Andere machen Sprüche, Tänze und Sachen zum Anziehen für deine Figur. Zieh so einen Ordner einfach auf die Figur, dann steht er hier.", "Others make lines, dances and things to wear for your companion. Drag such a folder onto the figure and it shows up here.", "别人为你的角色制作的台词、舞蹈和穿戴物。把这样的文件夹拖到角色身上，它就会出现在这里。";
    GalleryEmpty: "Noch ist nichts da.", "There is nothing yet.", "这里还什么都没有。";
    GalleryBroken: "Die Datei pack.toml darin lässt sich nicht lesen. Unter „Dateien ansehen“ steht, warum.", "Its file pack.toml cannot be read. “Look into the files” tells you why.", "无法读取其中的 pack.toml。原因请看“查看文件内容”。";
    GalleryLine: "Spruch", "line", "句台词";
    GalleryLines: "Sprüche", "lines", "句台词";
    GalleryDance: "Tanz", "dance", "支舞";
    GalleryDances: "Tänze", "dances", "支舞";
    GalleryThing: "Sache zum Anziehen", "thing to wear", "件穿戴物";
    GalleryThings: "Sachen zum Anziehen", "things to wear", "件穿戴物";
    GalleryBy: "von", "by", "作者：";
    GalleryFolder: "Ordner öffnen", "Open folder", "打开文件夹";
    GalleryAgain: "Neu einlesen", "Read again", "重新读取";
    Nook: "Eigener Platz", "Own place", "自己的小窝";
    NookHelp: "Was hier steht, siehst du, sobald die Figur an ihrem Platz ist.", "You see what stands here as soon as the figure is at its place.", "角色走到自己的小窝时，你就能看到这些东西。";
    NookLeftmost: "Ganz links", "Far left", "最左边";
    NookLeft: "Links", "Left", "左边";
    NookRight: "Rechts", "Right", "右边";
    NookRightmost: "Ganz rechts", "Far right", "最右边";
    NookFloor: "Auf dem Boden", "On the floor", "地上";
    NookFree: "frei", "free", "空着";
    NookBefore: "Vorheriges Stück", "Previous piece", "上一件";
    NookNext: "Nächstes Stück", "Next piece", "下一件";
    NookWhere: "Wo der Platz ist", "Where the place is", "小窝的位置";
    NookWhereHelp: "Setz die Figur dorthin, wo ihr es euch einrichten wollt.", "Put the figure where you want to furnish the place.", "把角色放到你们想布置的地方。";
    NookNowhere: "Noch keiner: Setz die Figur dorthin, wo ihr es euch einrichten wollt.", "None yet: put the figure where you want to furnish the place.", "还没有：把角色放到你们想布置的地方。";
    NookHere: "Hier einrichten", "Settle here", "就在这里";
    NookVisit: "Dorthin gehen", "Go there", "走过去";
    NookItself: "Selbst aussuchen lassen", "Let it choose", "让它自己选";
    NookPieces: "Stücke", "Pieces", "物件";
    NookPiecesHelp: "Aus Fundstücken wird mit der Zeit Neues, höchstens eins am Tag. Die Fundstücke bleiben dir.", "Finds become something new over time, one a day at most. You keep the finds.", "捡到的东西会慢慢变成新物件，每天最多一件。捡到的东西不会消失。";
    NookGift: "kommt mit gemeinsamen Erlebnissen oder als Geschenk", "comes with what you do together, or as a present", "一起经历的事情或礼物会带来它";
    NookUnknown: "noch nicht gefunden", "not found yet", "还没找到";
    FindsThings: "Findet Kleinigkeiten", "Finds small things", "会找到小东西";
    FindsThingsHelp: "Zeigt dir ab und zu ein Fundstück.\nEs zählt nur, wie lange du am Computer arbeitest, nicht was du tust. Alle Fundstücke stehen im Album.", "Shows you a find now and then.\nOnly how long you work at the computer counts, not what you do. All finds are in the album.", "偶尔给你看捡到的东西。\n只计算你用电脑的时间，不看你做什么。所有东西都在相册里。";
    Catches: "Geangelt", "Fished", "钓到的东西";
    CatchesHelp: "Mit mehr Übung beißen seltenere Dinge an.", "With more practice rarer things bite.", "练得越多，越能钓到稀有的东西。";
    Firsts: "Erste Male", "First times", "第一次";
    Wears: "Zubehör", "To wear", "配饰";
    WearsHelp: "Mit der Freundschaft kommt mehr dazu.", "More comes with the friendship.", "友谊加深后会有更多。";
    WearsAllHelp: "Ihr habt alles gesammelt.", "You collected all of it.", "你们已经全部集齐了。";
    Nothing: "Nichts", "Nothing", "无";
    Glasses: "Brille", "Glasses", "眼镜";
    Headphones: "Kopfhörer", "Headphones", "耳机";
    PartyHat: "Partyhut", "Party hat", "派对帽";
    TopHat: "Zylinder", "Top hat", "礼帽";
    Crown: "Krone", "Crown", "王冠";
    DanceAlong: "Zu Musik tanzen", "Dance to music", "随音乐跳舞";
    DanceAlongHelp: "Achtet nur auf die Lautstärke am Computer.\nVom Ton wird nichts gespeichert.", "Only pays attention to how loud it is.\nNothing of the sound is stored.", "只留意电脑声音的大小。\n不会保存任何声音。";
    ComicEffects: "Kleine Zeichen", "Little signs", "小符号";
    ComicEffectsHelp: "Herzen, Noten, Schweiß, Wutader und Fragezeichen am Kopf.\nDazu Gesichter wie im Anime.", "Hearts, notes, sweat, an angry vein and a question mark at its head.\nFaces as in an anime, too.", "头部周围的爱心、音符、汗滴、怒气符号和问号。\n还有动漫般的表情。";
    Keepsakes: "Andenken aufstellen", "Set up keepsakes", "摆放纪念品";
    KeepsakesHelp: "Kissen, Pflanze und Tasse am Lieblingsplatz.\nSie stammen aus eurer gemeinsamen Zeit.", "Cushion, plant and cup at its favorite spot.\nThey come from your time together.", "在它喜欢的位置摆上靠垫、植物和杯子。\n它们来自你们共度的时光。";
    WatchGames: "Beim Spielen zuschauen", "Watch you play", "看你玩游戏";
    WatchGamesHelp: "Sitzt mit Popcorn oder Controller dabei.\nDas geht auf einem anderen Bildschirm, solange ein Spiel einen ganzen ausfüllt.", "Sits by with popcorn or a controller.\nThat is on another screen, while a game fills a whole one.", "拿着爆米花或手柄坐在一旁。\n当游戏占满一个屏幕时，它会待在另一个屏幕上。";
    CommentGames: "Dabei das Spiel kommentieren", "Comment on the game", "同时点评游戏";
    CommentGamesHelp: "Macht dafür alle paar Minuten ein Bild vom Spiel, ohne zu fragen. Es bleibt auf diesem Computer und wird nicht gespeichert. Braucht ein Sprachmodell, das sehen kann, und freien Grafikspeicher.", "Takes a picture of the game every few minutes without asking. It stays on this computer and is not stored. Needs a language model that can see, and free graphics memory.", "为此每隔几分钟截取一张游戏画面，不会询问。图片留在这台电脑上，也不会保存。需要能看图的语言模型和空闲显存。";
    WatchGame: "Zuschauen", "Watch", "旁观";
    Weather: "Wetter", "Weather", "天气";
    Off: "Aus", "Off", "关";
    Town: "Dein Ort", "Your town", "你所在的地方";
    FindTown: "Suchen", "Find", "查找";
    Locate: "Standort automatisch bestimmen", "Find my location automatically", "自动确定位置";
    Located: "Automatischer Standort", "Automatic location", "自动位置";
    NotLocated: "Windows verrät den Standort nicht. Erlaube ihn in den Windows-Einstellungen unter Datenschutz und Sicherheit → Standort, auch für Desktop-Apps, oder tippe deinen Ort ein.", "Windows does not tell the location. Allow it in the Windows settings under Privacy & security → Location, for desktop apps as well, or type your town.", "Windows 没有提供位置。请在 Windows 设置的“隐私和安全性 → 位置”中允许访问，桌面应用也要允许；或者直接输入你所在的地方。";
    DropTown: "Ort löschen", "Delete the place", "删除地点";
    NoSuchTown: "Diesen Ort finde ich nicht.", "I cannot find this place.", "找不到这个地方。";
    WeatherUnreachable: "Der Wetterdienst antwortet nicht. Bist du mit dem Internet verbunden?", "The weather service does not answer. Are you connected to the internet?", "天气服务没有响应。你连接互联网了吗？";
    WeatherHelp: "Frag einfach: „Wie wird das Wetter?“ Regen, Schnee, Gewitter, Hitze oder Frost erwähnt die Figur auch von selbst, höchstens einmal am Tag.", "Just ask: “What's the weather like?” Rain, snow, storms, heat or frost it also mentions by itself, once a day at most.", "直接问：“天气怎么样？”遇到雨、雪、雷雨、高温或霜冻，角色也会主动提起，每天最多一次。";
    WeatherSource: "Der Ort geht an Open-Meteo.com, danach nur noch seine ungefähren Koordinaten. Beim automatischen Standort gehen nur diese hinaus, auf etwa einen Kilometer gerundet. Ohne Ort wird nichts abgefragt. Wetterdaten: Open-Meteo.com, CC BY 4.0.", "The place goes to Open-Meteo.com, after that only its approximate coordinates. With the automatic location only those are sent, rounded to about a kilometre. Without a place nothing is requested. Weather data by Open-Meteo.com, CC BY 4.0.", "地名会发送给 Open-Meteo.com，之后只发送大致坐标。使用自动位置时，只发送坐标，并取整到约一公里。没有设置地点就不会查询。天气数据：Open-Meteo.com，CC BY 4.0。";
    NoticeComputer: "Akku und Auslastung bemerken", "Notice battery and load", "留意电量和负载";
    NoticeComputerHelp: "Sagt Bescheid, wenn der Akku leer wird.\nUnd wenn der Computer lange schwitzt.", "Tells you when the battery runs low.\nAnd when the computer works hard for long.", "电量快用完时会告诉你。\n电脑长时间高负荷运行时也会。";
    NoticeFlashing: "Auf blinkende Programme zeigen", "Point at flashing programs", "指出闪烁的程序";
    NoticeFlashingHelp: "Geht zu ihrem Knopf in der Taskleiste.\nSie weiß nur, welches Programm es ist, nicht warum es blinkt.", "Goes to their button in the taskbar.\nIt only knows which program it is, not why it flashes.", "它会走到任务栏上的按钮旁边。\n它只知道是哪个程序，不知道为什么闪烁。";
    StartWithSystem: "Mit Windows starten", "Start with Windows", "随 Windows 启动";
    StartWithSystemHelp: "Ist gleich da, wenn du dich anmeldest.", "Is there as soon as you sign in.", "你一登录它就在了。";
    Rest: "Energie", "Energy", "精力";
    Hunger: "Hunger", "Hunger", "饱腹";
    RestNeed: "Wie ausgeruht die Figur ist. Schlafen, eine Tasse Tee oder Fernsehen auf dem Sofa helfen.", "How rested the figure is. Sleep, a cup of tea or television on the sofa help.", "角色休息得怎么样。睡觉、喝杯茶或坐在沙发上看电视都有帮助。";
    HungerNeed: "Voll heißt satt. Gib ihr einen Apfel, Kuchen oder ein Onigiri. Ist sie satt, lehnt sie auch mal ab.", "Full means it is not hungry. Give it an apple, cake or a rice ball. If it is full, it may say no.", "满格表示吃饱了。给它一个苹果、一块蛋糕或一个饭团。吃饱时，它也可能会拒绝。";
    ClosenessNeed: "Streicheln und miteinander reden.", "Pet it and talk with it.", "摸摸它，和它聊天。";
    FunNeed: "Spielt zusammen: Schere, Stein, Papier, Verstecken, Ball oder Karten.", "Play together: rock paper scissors, hide and seek, ball or cards.", "一起玩：石头剪刀布、捉迷藏、球或纸牌。";
    CuriosityNeed: "Abwechslung. Zieh ihr etwas anderes an, seht zusammen einen Film, trag sie an einen anderen Platz, spiel mit ihr oder erzähl ihr etwas. Lesen hilft auch.", "Variety. Give it something else to wear, watch a film together, carry it to another place, play with it or tell it something. Reading helps, too.", "换换花样。给它换件衣服，一起看部电影，带它去别的地方，和它玩，或者给它讲点什么。看书也有帮助。";
    Closeness: "Nähe", "Closeness", "亲密";
    Fun: "Spaß", "Fun", "乐趣";
    Curiosity: "Neues", "Novelty", "新鲜感";
    WishesFor: "Wunsch", "Wish", "愿望";
    Character: "Charakter", "Character", "性格";
    CharacterHelp: "Wächst damit, wie du mit ihr umgehst.\nDas dauert seine Zeit. Jede Figur hat ihren eigenen Charakter. Gefällt er dir nicht, bestimmst du ihn selbst.", "Grows with how you treat the figure.\nThat takes its time. Every figure has its own character. If you do not like it, shape it yourself.", "会随着你对待它的方式而变化。\n这需要时间。每个角色都有自己的性格。不喜欢的话，可以自己调整。";
    ShapeCharacter: "Selbst bestimmen", "Shape it yourself", "自己调整";
    ShapeCharacterDone: "Fertig", "Done", "完成";
    TraitCheeky: "Frech", "Cheeky", "调皮";
    TraitCocky: "Übermütig", "Cocky", "得意";
    TraitProud: "Stolz", "Proud", "骄傲";
    TraitMoody: "Launisch", "Moody", "喜怒无常";
    TraitAffectionate: "Anhänglich", "Affectionate", "黏人";
    TraitShy: "Schüchtern", "Shy", "害羞";
    Story: "Persönlichkeit", "Personality", "个性";
    StoryHelp: "In deinen Worten: Wesen, Vorgeschichte, Redeweise.\nDas gilt in Gesprächen und braucht ein Sprachmodell; bei einem Anbieter im Internet geht der Text dorthin mit. Die Regler darüber wirken immer.", "In your words: nature, past, way of talking.\nThis counts in conversations and needs a language model; with a provider on the internet the text goes there too. The sliders above always work.", "用你自己的话写：性格、经历、说话方式。\n这在对话中生效，需要语言模型；如果使用互联网上的服务商，文字也会发送过去。上面的滑块始终有效。";
    StoryHint: "Zum Beispiel: Du warst früher Bibliothekarin, redest ruhig und ein bisschen altmodisch und liebst Regentage.", "For example: You used to be a librarian, talk calmly and a little old-fashioned, and love rainy days.", "例如：你以前是图书管理员，说话平静又有点老派，喜欢下雨天。";
    StorySave: "Speichern", "Save", "保存";
    CharacterReset: "Auf Ursprung zurücksetzen", "Back to its origin", "恢复原本的性格";
    CharacterResetSure: "Wirklich? Gelerntes und Geschriebenes geht verloren", "Really? What it learned and you wrote is lost", "真的吗？学到的和你写的都会丢失";
    ReadTitles: "Fenstertitel ansehen", "Look at window titles", "查看窗口标题";
    ReadTitlesHelp: "Erkennt daran grob, was du gerade machst.\nDafür wird kein Titel gespeichert.", "Tells roughly what you are doing.\nNo title is stored for that.", "借此大致了解你正在做什么。\n为此不会保存任何标题。";
    RememberTitles: "Fenstertitel merken", "Remember window titles", "记住窗口标题";
    RememberTitlesHelp: "Du stimmst zu, dass Nudgeling Titel und Dauer deiner Fenster 30 Tage lang auf diesem Computer speichert und dem Sprachmodell mitgibt, auch einem Anbieter im Internet, falls du einen eingerichtet hast. Private Browserfenster und Passwortmanager bleiben außen vor. Beim Ausschalten wird alles gelöscht.", "You agree that Nudgeling stores title and duration of your windows on this computer for 30 days and gives them to the language model, also to a provider on the internet if you set one up. Private browser windows and password managers are left out. Switching it off deletes everything.", "你同意 Nudgeling 在这台电脑上将窗口的标题和使用时长保存 30 天，并提供给语言模型；如果你设置了互联网上的服务商，也会提供给它。浏览器隐私窗口和密码管理器不包括在内。关闭此项会删除全部记录。";
    RememberSongs: "Lieder merken", "Remember songs", "记住歌曲";
    RememberSongsHelp: "Du stimmst zu, dass Nudgeling 30 Tage lang auf diesem Computer speichert, welche Lieder du wie oft hörst, und das dem Sprachmodell mitgibt, auch einem Anbieter im Internet, falls du einen eingerichtet hast. Deine Figur merkt dann, wenn ein Lied oft läuft, und spricht dich darauf an. Dafür muss „Fenstertitel ansehen“ an sein. Private Browserfenster bleiben außen vor. Beim Ausschalten wird alles gelöscht.", "You agree that Nudgeling stores on this computer for 30 days which songs you play how often, and gives that to the language model, also to a provider on the internet if you set one up. Your companion then notices when a song comes often and talks about it. “Look at window titles” has to be on for that. Private browser windows are left out. Switching it off deletes everything.", "你同意 Nudgeling 在这台电脑上将你播放的歌曲及次数保存 30 天，并提供给语言模型；如果你设置了互联网上的服务商，也会提供给它。这样角色会注意到你常听的歌，并和你聊起它。为此需要开启“查看窗口标题”。浏览器隐私窗口不包括在内。关闭此项会删除全部记录。";
    FigureVoice: "Stimme der Figur", "Voice of the figure", "角色的声音";
    Pace: "Sprechtempo", "Speaking pace", "语速";
    Foley: "Leise Geräusche", "Quiet sounds", "轻微声响";
    FoleyHelp: "Schritte, Tippen, die Tasse, Stift und Münzen.\nPassend zu dem, was deine Figur tut. Still in der Ruhezeit und bei Vollbild.", "Steps, typing, the cup, pen and discs in games.\nAs your companion does it. Silent in the quiet hours and in full screen.", "脚步、打字、杯子、笔和棋子的声音。\n与角色正在做的事相配。安静时段和全屏时静音。";
    FoleyVolume: "Lautstärke der Geräusche", "Volume of the sounds", "声响音量";
    Noises: "Laute ohne Worte", "Sounds without words", "无词的声音";
    NoisesHelp: "Kichern, Seufzen, Gähnen oder ein „Hmpf!“\nMit der eigenen Stimme. Still in der Ruhezeit, bei Vollbild, in Terminen und wenn andere zusehen.", "Giggles, sighs, yawns or a “Hmph!”\nWith its own voice. Silent in the quiet hours, in full screen, during appointments and when others watch.", "咯咯笑、叹气、打哈欠或一声“哼！”\n用它自己的嗓音。安静时段、全屏、日程期间和有别人在看时静音。";
    NoisesVolume: "Lautstärke der Laute", "Volume of those sounds", "这些声音的音量";
    VoiceVivian: "Hell und ein bisschen frech.", "Bright and a little cheeky.", "明亮，带点俏皮。";
    VoiceSerena: "Warm und sanft.", "Warm and gentle.", "温暖柔和。";
    VoiceOnoAnna: "Leicht und verspielt.", "Light and playful.", "轻快活泼。";
    VoiceSohee: "Warm und gefühlvoll.", "Warm and full of feeling.", "温暖而富有感情。";
    VoiceRyan: "Männlich, voller Schwung.", "Male, full of energy.", "男声，充满活力。";
    VoiceAiden: "Männlich, sonnig und klar.", "Male, sunny and clear.", "男声，阳光清晰。";
    VoiceDylan: "Männlich, jung und natürlich.", "Male, young and natural.", "男声，年轻自然。";
    VoiceEric: "Männlich, lebhaft und etwas rau.", "Male, lively and a little husky.", "男声，活泼，略带沙哑。";
    VoiceUncleFu: "Männlich, tief und ruhig.", "Male, deep and calm.", "男声，低沉平静。";
    LooksForUpdates: "Nach neuen Versionen sehen", "Look for new versions", "检查新版本";
    LooksForUpdatesHelp: "Sieht täglich nach und fragt dich.\nGeladen wird nur nach deinem Ja. Es geht um Nudgeling selbst und einmal in der Woche um llama.cpp und CrispASR, in denen die Modelle laufen. Dafür wird GitHub gefragt.", "Checks daily and asks you.\nNothing is loaded without your yes. It is about Nudgeling itself and, once a week, about llama.cpp and CrispASR, which run the models. GitHub is asked for that.", "每天检查并询问你。\n只有你同意后才会下载。检查的是 Nudgeling 本身，以及每周一次检查运行模型的 llama.cpp 和 CrispASR。为此会访问 GitHub。";
    LookNow: "Neue Versionen", "New versions", "新版本";
    LookNowHelp: "Sieht sofort nach.", "Checks right now.", "立即检查。";
    LookNowDo: "Nachsehen", "Check", "检查";
    Report: "Antwort melden", "Report an answer", "举报回答";
    ReportHelp: "Hat die KI etwas gesagt, das sie nicht sagen sollte?\nÖffnet eine Seite, auf der steht, wie du es meldest. Von selbst wird nichts gesendet.", "Did the AI say something it should not?\nOpens a page that tells how to report it. Nothing is sent by itself.", "AI 说了不该说的话吗？\n会打开一个网页，说明如何举报。不会自动发送任何内容。";
    ReportDo: "Melden", "Report", "举报";
    Wardrobe: "Garderobe", "Wardrobe", "衣柜";
    WardrobeHelp: "Das bringt die Datei der Figur mit. Die Namen stehen so darin.", "This comes with the file of the figure. The names are those in it.", "这些来自角色文件，名称也是文件里的原名。";
    WardrobeNeeded: "Bleibt an, darunter ist nichts.", "Stays on, there is nothing below it.", "不能脱，下面什么都没有。";
    WardrobeShoes: "Schuhe", "Shoes", "鞋子";
    WardrobeShoesOut: "Ausgezogene Schuhe zeigen", "Show the shoes it took off", "显示脱下的鞋子";
    WardrobeShoesOutHelp: "Sie stehen auf dem Boden und lassen sich mit der Maus verschieben.", "They stand on the floor and can be moved with the mouse.", "鞋子放在地上，可以用鼠标移动。";
    LookDress: "Kleid", "Dress", "连衣裙";
    LookBikini: "Bikini", "Bikini", "比基尼";
    LookSport: "Sportsachen", "Sportswear", "运动装";
    LookCasual: "Freizeitsachen", "Casual clothes", "休闲装";
    WardrobeLooks: "Aussehen", "Look", "造型";
    WardrobeOriginal: "Original", "Original", "原样";
    Diary: "Tagebuch", "Diary", "日记";
    DiaryHelp: "Abends schreibt Nudgeling auf, wie der Tag war.", "In the evening it writes down how the day was.", "晚上，Nudgeling 会写下今天过得怎么样。";
    DiaryOpen: "Tagebuch aufschlagen", "Open the diary", "打开日记本";
    PageBefore: "Zurückblättern", "Previous page", "上一页";
    PageAfter: "Weiterblättern", "Next page", "下一页";
    ReallyRemove: "Entfernen?", "Remove?", "移除？";
    RemovePhoto: "Bild entfernen", "Remove the picture", "移除图片";
    TearOut: "Seite entfernen", "Remove the page", "移除这一页";
    LooksUp: "Im Internet nachsehen", "Look things up", "上网查询";
    LooksUpHelp: "Fragst du etwas, das Nudgeling nicht weiß, sucht es über Exa oder bei Wikipedia, bei Fragen zum laufenden Lied auch bei MusicBrainz. Ins Internet gehen nur die Suchwörter oder deine Frage.", "If you ask something Nudgeling does not know, it searches with Exa or the Wikipedia, about the song that is playing also MusicBrainz. Only the words to search for or your question go to the internet.", "如果你问了 Nudgeling 不知道的事，它会通过 Exa 或维基百科搜索；关于正在播放的歌曲，还会查 MusicBrainz。只有搜索词或你的问题会发送到互联网。";
    SearchKey: "Eigener Schlüssel für die Suche", "Your own key for the search", "自己的搜索密钥";
    SearchKeyHelp: "Ohne Schlüssel gibt es bei Exa nur wenige Suchen umsonst.\nMit einem Konto bei Exa bekommst du deutlich mehr. Exa kann deine Suchen dann aber deinem Konto zuordnen. Der Schlüssel liegt im Passwortspeicher deines Systems und geht nur an Exa.", "Without a key Exa gives only a few searches for free.\nWith an account at Exa you get many more. Exa can then tell that your searches come from your account. The key is kept in the password store of your system and goes only to Exa.", "没有密钥时，Exa 只提供少量免费搜索。\n注册 Exa 账户后可以搜索更多次，但 Exa 也能知道这些搜索来自你的账户。密钥保存在系统的密码库中，只会发送给 Exa。";
    SearchKeyHint: "Schlüssel einfügen", "Paste the key", "粘贴密钥";
    SearchKeySave: "Speichern", "Save", "保存";
    SearchKeyGet: "Schlüssel bei Exa holen", "Get a key at Exa", "到 Exa 获取密钥";
    SearchKeyThere: "Schlüssel gespeichert", "Key stored", "密钥已保存";
    SearchKeyRemove: "Löschen", "Delete", "删除";
    SearchKeyDrop: "Schlüssel löschen", "Delete the key", "删除密钥";
    SearchesUsedUp: "Die kostenlosen Suchen bei Exa sind gerade aufgebraucht.", "The free searches at Exa are used up for now.", "Exa 的免费搜索次数暂时用完了。";
    SearchKeyRejected: "Exa kennt deinen Schlüssel nicht.", "Exa does not know your key.", "Exa 不认识你的密钥。";
    SearchNoCredit: "Das Guthaben deines Schlüssels bei Exa ist aufgebraucht.", "The credit of your key at Exa is used up.", "你的 Exa 密钥额度已用完。";
    SearchKeyNotStored: "Der Passwortspeicher hat den Schlüssel nicht angenommen. Er gilt nur, bis Nudgeling endet.", "The password store did not take the key. It only works until Nudgeling ends.", "密码库没有接受密钥，它只在 Nudgeling 关闭前有效。";
    NoticeTyping: "Tippen bemerken", "Notice typing", "留意打字";
    NoticeTypingHelp: "Zählt nur Tastendrücke.\nSo stört es dich nicht. Welche Tasten es sind, erfährt Nudgeling nie.", "Only counts key presses.\nThat way it does not disturb you. Nudgeling never learns which keys.", "只统计按键次数。\n这样它就不会打扰你。Nudgeling 永远不会知道你按了哪些键。";
    StrictNeeds: "Strenge Bedürfnisse", "Strict needs", "严格的需求";
    StrictNeedsHelp: "Die Figur kann hungern.\nSie kann sich auch vernachlässigt fühlen, und die Freundschaft lässt nach. Nur wenn du das möchtest.", "The figure can starve.\nIt can also feel neglected, and the friendship fades. Only if you want that.", "角色会挨饿。\n它也会感到被冷落，友谊会减退。只有你愿意时才开启。";
    FixedPhrases: "Ohne Sprachmodell", "No language model", "没有语言模型";
    FixedPhrasesHelp: "Es antwortet kein Sprachmodell. Feste Befehle gehen trotzdem, zum Beispiel „Timer 10 Minuten“, „Setz dich“ oder „Wirf eine Münze“.", "No language model answers. Fixed commands still work, such as “timer 10 minutes”, “sit down” or “flip a coin”.", "没有语言模型来回答。固定指令仍然可用，例如“坐下”、“抛硬币”或“石头剪刀布”。提醒和日程可以在菜单里设置。";
    NoConnection: "Keine Verbindung", "No connection", "没有连接";
    Resting: "Macht Platz für dein Spiel", "Makes room for your game", "正在为游戏让出显存";
    RestingHelp: "Stimme und Sprachmodell geben den Grafikspeicher frei, solange du spielst. Danach kommen sie von selbst zurück. Abschalten kannst du das unter System.", "Voice and language model leave the graphics memory to your game and come back by themselves. You can switch this off under System.", "你玩游戏时，语音和语言模型会释放显存，之后会自动恢复。可以在“系统”中关闭此功能。";
    WakingUp: "Wird gerade wach …", "Waking up …", "正在醒来……";
    VoiceMissing: "Stimme fehlt", "Voice missing", "缺少语音";
    Ready: "Bereit", "Ready", "准备就绪";
    ListensForName: "Hört auf seinen Namen", "Listens for its name", "等你叫它的名字";
    Listening: "Hört zu", "Listening", "正在听";
    VoiceOff: "Stimme aus", "Voice off", "语音已关闭";
    Cheerful: "gut gelaunt", "cheerful", "心情很好";
    Playful: "verspielt", "playful", "爱玩";
    Excited: "aufgeregt", "excited", "兴奋";
    Calm: "entspannt", "relaxed", "放松";
    Sleepy: "müde", "tired", "困了";
    Bored: "gelangweilt", "bored", "无聊";
    Grumpy: "mürrisch", "grumpy", "闹脾气";
    SaySomething: "Sag etwas …", "Say something …", "说点什么……";
    Send: "Senden", "Send", "发送";
    Apple: "Apfel", "Apple", "苹果";
    Cake: "Kuchen", "Cake", "蛋糕";
    Onigiri: "Onigiri", "Onigiri", "饭团";
    Tea: "Tee", "Tea", "茶";
    HideAndSeek: "Verstecken", "Hide and seek", "捉迷藏";
    Dance: "Tanzen", "Dance", "跳舞";
    Quit: "Beenden", "Quit", "退出";
    Back: "Zurück", "Back", "返回";
    Close: "Schließen", "Close", "关闭";
    UserWon: "Du hast gewonnen!", "You won!", "你赢了！";
    AvatarWon: "Ich hab gewonnen!", "I won!", "我赢了！";
    Draw: "Unentschieden.", "It's a draw.", "平局。";
    NewRound: "Neue Runde", "New round", "新的一局";
    Thinking: "Hm, lass mich überlegen …", "Hm, let me think …", "嗯，让我想想……";
    YourDisc: "Du bist dran (Gold)", "Your turn (gold)", "轮到你了（金色）";
    YourTurn: "Du bist dran (×)", "Your turn (×)", "轮到你了（×）";
    Field: "Feld", "Field", "格子";
    AddFigures: "Eigene Figuren hinzufügen …", "Add your own figures …", "添加自己的角色……";
    AddFiguresHelp: "Lege .glb- oder .vrm-Dateien in den Ordner, dann stehen sie hier.", "Put .glb or .vrm files into the folder, then they show up here.", "把 .glb 或 .vrm 文件放进文件夹，它们就会出现在这里。";
    MoreFigures: "Weitere Figuren", "More figures", "更多角色";
    MoreFiguresNow: "aus dem Internet", "from the internet", "来自互联网";
    MoreFiguresHelp: "Aus der Sammlung otakusoul-data auf GitHub. Vor dem Laden siehst du Größe, Urheber und Lizenz.", "From the collection otakusoul-data on GitHub. Before loading you see size, author and license.", "来自 GitHub 上的 otakusoul-data 收藏。下载前会显示大小、作者和许可。";
    LooksForFigures: "Ich sehe nach, welche es gibt …", "Looking which there are …", "正在查看有哪些角色……";
    NoFigureList: "Die Liste lässt sich gerade nicht laden. Bist du mit dem Internet verbunden?", "The list cannot be loaded right now. Are you connected to the internet?", "现在无法加载列表。你连接互联网了吗？";
    NoFigureFound: "So heißt keine.", "None has that name.", "没有叫这个名字的角色。";
    SearchFigure: "Name suchen", "Search a name", "搜索名字";
    FanFigure: "Fan-Figur", "Fan figure", "同人角色";
    Take: "Nehmen", "Take", "选用";
    Language: "Sprache", "Language", "语言";
    FigureLanguageHelp: "So spricht und schreibt die Figur, und so versteht sie dich.", "The figure speaks and writes it, and understands you in it.", "角色用这种语言说话和书写，也用它来理解你。";
    Size: "Größe", "Size", "大小";
    RagDoll: "Stoffpuppe", "Rag doll", "布娃娃";
    RagDollHelp: "Hängt und fällt schlaff.\nSonst fängt sie sich ab.", "Hangs and falls limply.\nOtherwise it catches itself.", "软软地垂着和落下。\n否则它会自己站稳。";
    Blossom: "Blüte im Haar", "Blossom in the hair", "发间的花";
    BlossomHelp: "Dein Freundschaftsgeschenk.", "Your gift of friendship.", "你们友谊的礼物。";
    BlossomColor: "Farbe der Blüte", "Color of the blossom", "花的颜色";
    Pink: "Rosa", "Pink", "粉色";
    White: "Weiß", "White", "白色";
    Yellow: "Gelb", "Yellow", "黄色";
    Blue: "Blau", "Blue", "蓝色";
    Load: "Laden …", "Load …", "下载……";
    FollowWindows: "Bei gezogenen Fenstern mitmachen", "Join in when you drag windows", "拖动窗口时一起玩";
    FollowWindowsHelp: "Läuft ab und zu einem Fenster hinterher, das du ziehst, und springt auf.\nSchiebst du zwei Fenster zusammen, klemmt sie dazwischen fest.", "Now and then runs after a window you drag and hops on.\nPush two windows together and it gets caught in between.", "偶尔会追着你拖动的窗口跑，并跳上去。\n如果你把两个窗口推到一起，它会被夹在中间。";
    ShovedInFront: "Lässt sich von Fenstern schieben", "Windows push it aside", "会被窗口推开";
    ShovedInFrontHelp: "Ein Fenster, das du gegen sie ziehst, schiebt sie zur Seite, auch wenn sie vor den Fenstern steht.\nHinter den Fenstern ist das immer so.", "A window you drag against it pushes it aside, even when it stands in front of the windows.\nBehind the windows that is always so.", "你把窗口拖向它时，它会被推到一边，即使它站在窗口前面。\n在窗口后面时始终如此。";
    NudgeWindows: "Fenster anstupsen", "Nudge windows", "轻推窗口";
    NudgeWindowsHelp: "Schiebt ab und zu ein Fenster.\nManchmal macht es eins kurz schmaler oder lugt dahinter hervor. Höchstens zweimal pro Stunde.", "Pushes a window now and then.\nSometimes it makes one narrower for a while or peeks over it. At most twice an hour.", "偶尔会推一下窗口。\n有时它会把窗口暂时变窄，或者从后面探出头来。每小时最多两次。";
    Lively: "Lebhaft", "Lively", "活跃";
    LivelyHelp: "Kommt von selbst näher und schaut dir zu.\nEs bemerkt auch neue Fenster.", "Comes closer by itself and watches you.\nIt notices new windows as well.", "会自己靠近并看着你。\n它也会注意到新窗口。";
    Until: "bis", "to", "至";
    FromEarlier: "Beginn früher", "Start earlier", "提前开始";
    FromLater: "Beginn später", "Start later", "推后开始";
    ToEarlier: "Ende früher", "End earlier", "提前结束";
    ToLater: "Ende später", "End later", "推后结束";
    QuietHours: "Ruhezeit", "Quiet hours", "安静时段";
    QuietHoursHelp: "Dann meldet es sich nicht von selbst.\nNur beim Start grüßt es ohne Ton. Gleiche Zeiten heißen: keine Ruhezeit.", "It does not speak up by itself then.\nIt only greets without sound when it starts. Equal times mean no quiet hours.", "这段时间它不会主动说话。\n只在启动时无声地问候。两个时间相同表示没有安静时段。";
    RememberTalks: "Gespräche merken", "Remember conversations", "记住对话";
    RememberTalksHelp: "Schreibt auf, worüber ihr redet.\nDanach fragt sie auch einmal nach, wie etwas war, das du vorhattest. Das steht auf diesem Computer. Du kannst alles ansehen und löschen.", "Writes down what you talk about.\nIt also asks once how something went that you had ahead of you. That is on this computer. You can look at all of it and delete it.", "记下你们聊了什么。\n之后它也会问一次你原本打算做的事结果如何。内容保存在这台电脑上，你可以查看和删除全部内容。";
    ShowMemories: "Erinnerungen ansehen", "Look at memories", "查看记忆";
    KeepTalks: "Gespräche aufbewahren (Tage)", "Keep conversations (days)", "保留对话（天）";
    KeepTalksHelp: "Wort für Wort, damit es darauf zurückkommen kann.\nDanach werden sie von selbst gelöscht. Sie stehen nur auf diesem Computer und in keiner Sicherung. Fragst du nach früher, liest das Sprachmodell die passenden Stellen.", "Word for word, so that it can come back to them.\nAfter that they are deleted by themselves. They are only on this computer and in no backup. If you ask about earlier, the language model reads the parts that fit.", "逐字保留，方便它以后提起。\n到期后会自动删除。它们只在这台电脑上，不在任何备份中。如果你问起以前的事，语言模型会读取相关部分。";
    KeepTalksSure: "Das löscht ältere Gespräche sofort. Klick noch einmal, wenn du das willst.", "This deletes older conversations at once. Click again if you want that.", "这会立即删除较早的对话。确定的话，请再点一次。";
    ShowTalks: "Gespräche ansehen", "Look at conversations", "查看对话";
    Talks: "Gespräche", "Conversations", "对话";
    TalksHelp: "Was es sich daraus gemerkt hat, steht bei den Erinnerungen.", "What it remembered from them is with its memories.", "它从中记住的内容在“记忆”里。";
    NoTalks: "Es ist kein Gespräch aufbewahrt.", "No conversation is kept.", "没有保留任何对话。";
    ForgetAll: "Alle Gespräche löschen", "Delete all conversations", "删除所有对话";
    ForgetAllSure: "Wirklich alle löschen?", "Really delete all?", "真的全部删除？";
    NothingYet: "Noch nichts. Erzähl mir etwas!", "Nothing yet. Tell me something!", "还什么都没有。跟我说点什么吧！";
    Forget: "Vergessen", "Forget", "忘掉";
    ReallyForget: "Vergessen?", "Forget?", "忘掉？";
    ModelsLoading: "Die Modelle werden geladen. Das dauert ein paar Augenblicke.", "The models are loading. This takes a few moments.", "正在加载模型，需要一点时间。";
    VoiceFailed: "Die Stimme konnte nicht starten. Pfade und Modelle stehen in voice.toml, der Grund im Ordner logs (System → Datenordner öffnen).", "The voice could not start. Paths and models are in voice.toml, the reason is in the folder logs (System → open the data folder).", "语音无法启动。路径和模型在 voice.toml 中，原因在 logs 文件夹里（系统 → 打开数据文件夹）。";
    NoMicrophone: "Kein Mikrofon gefunden oder in voice.toml ausgeschaltet. Schreiben geht immer.", "No microphone found or switched off in voice.toml. Typing always works.", "没有找到麦克风，或者它在 voice.toml 中被关闭。打字始终可用。";
    NoSpeakers: "Es gibt gerade kein Wiedergabegerät. Deine Figur schreibt so lange und spricht, sobald eines da ist.", "There is no playback device right now. Your figure writes until there is one, then it speaks.", "现在没有播放设备。在那之前角色用文字回答，有设备后就会说话。";
    LittleMemory: "Der Grafikspeicher war beim Laden zu voll. Ein Teil der Modelle rechnet deshalb auf dem Prozessor, Antworten dauern länger. Schließe Programme, die viel davon brauchen, und starte Nudgeling neu.", "The graphics memory was too full when the models loaded. Some of them run on the processor, so answers take longer. Close programs that need a lot of it and start Nudgeling again.", "加载模型时显存太满，因此部分模型在处理器上运行，回答会更慢。请关闭占用大量显存的程序，然后重新启动 Nudgeling。";
    VoiceDisabled: "Die Stimme ist in voice.toml ausgeschaltet.", "The voice is switched off in voice.toml.", "语音在 voice.toml 中被关闭。";
    Volume: "Lautstärke", "Volume", "音量";
    Microphone: "Mikrofon", "Microphone", "麦克风";
    MicrophoneHelp: "Aus heißt: Das Gerät ist geschlossen.", "Off means: the device is closed.", "关闭表示：设备没有打开。";
    Speakers: "Wiedergabegerät", "Playback device", "播放设备";
    RawMicrophone: "Mikrofon ungefiltert", "Unfiltered microphone", "未经处理的麦克风";
    RawMicrophoneHelp: "Hilft, wenn der Treiber Wortanfänge verschluckt. Er entfernt dann aber auch kein Echo mehr: Am besten mit Kopfhörern.", "Helps if the driver swallows the beginnings of words. But then it does not remove echo either: best with headphones.", "如果驱动程序吞掉了词的开头，可以试试这个。但它也不再消除回声，最好使用耳机。";
    MicrophoneDevice: "Aufnahmegerät", "Recording device", "录音设备";
    DeviceOfSystem: "Wie im System", "As in the system", "跟随系统";
    DeviceGone: "Dieses Gerät ist gerade nicht da. So lange gilt das des Systems.", "This device is not there right now. Until it is back, that of the system is used.", "这个设备现在不在。在它回来之前，使用系统的设备。";
    SpeakersHelp: "Darüber spricht deine Figur. „Wie im System“ folgt dem Standardgerät und wechselt mit ihm.", "Your figure speaks through it. “As in the system” follows the default device and changes with it.", "角色通过它说话。“跟随系统”会使用默认设备，并随之切换。";
    MicrophoneDeviceHelp: "Damit hört dich deine Figur. Wechselst du das Wiedergabegerät, lässt Windows das Mikrofon oft, wie es war. Wähle es dann hier.", "Your figure hears you with it. When you change the playback device, Windows often leaves the microphone as it was. Choose it here then.", "角色通过它听你说话。更换播放设备时，Windows 往往不会更换麦克风，这时请在这里选择。";
    NeedsName: "Nur auf Namen hören", "Only when called by name", "只在叫名字时回应";
    NeedsNameHelp: "Antwortet erst, wenn du es beim Namen rufst.", "Answers only after you call it by its name.", "只有你叫了它的名字，它才会回答。";
    BargeIn: "Unterbrechen erlauben", "Allow interrupting", "允许打断";
    BargeInHelp: "Du kannst dazwischenreden.\nEin kurzes „Ja“ unterbricht nicht, „Stopp“ wirkt sofort. Ohne Headset besser aus, sonst hört es sich selbst.", "You can cut in.\nA short “yes” does not stop it, “stop” does at once. Better off without a headset, or it hears itself.", "你可以插话。\n简短的“嗯”不会打断它，说“停”会立刻停下。没有耳机时最好关闭，否则它会听到自己的声音。";
    TalkKey: "Sprechtaste", "Key to talk", "说话键";
    TalkKeyHelp: "Halte sie gedrückt und sprich.\nSo lange ist das Mikrofon offen, auch wenn es sonst aus ist.", "Hold it and speak.\nThe microphone is open for as long, even if it is off otherwise.", "按住它说话。\n按住期间麦克风会打开，即使平时是关闭的。";
    LayerKey: "Hinter die Fenster und zurück", "Behind the windows and back", "到窗口后面和回来";
    LayerKeyHelp: "Diese Taste wechselt zwischen beidem.", "This key switches between the two.", "这个键在两者之间切换。";
    HideKey: "Verstecken und zurückholen", "Hide and bring back", "隐藏和唤回";
    HideKeyHelp: "Versteckt die Figur oder holt sie zurück.", "Hides the figure or brings it back.", "隐藏角色或把它唤回。";
    ChooseKey: "Taste wählen", "Choose a key", "选择按键";
    PressKey: "Drück jetzt deine Taste … (Esc: abbrechen)", "Press your key now … (Esc: cancel)", "现在按下你的按键……（Esc：取消）";
    DropKey: "Taste entfernen", "Remove the key", "移除按键";
    KeyNeedsModifier: "Diese Taste brauchst du zum Schreiben. Nimm Strg, Alt oder Windows dazu.", "You need this key to type. Add Ctrl, Alt or Windows.", "打字时需要这个键。请加上 Ctrl、Alt 或 Windows 键。";
    MenuLanguage: "Sprache des Menüs", "Language of the menu", "菜单语言";
    MenuLanguageHelp: "Die Figur hat ihre eigene, unter Figur.", "The figure has its own, under Figure.", "角色有自己的语言，在“角色”中设置。";
    LeanGraphics: "Sparsame Grafik", "Lean graphics", "节省显存的画面";
    LeanGraphicsHelp: "Braucht weniger Speicher.\nEs sieht etwas anders aus. Startet die Figur neu.", "Needs less memory.\nIt looks slightly different. Restarts the figure.", "需要更少的显存。\n看起来会略有不同。会重新启动角色。";
    Ears: "Spracherkennung", "Speech recognition", "语音识别";
    EarsWhisper: "Genau", "Exact", "精确";
    EarsAuto: "Automatisch", "Automatic", "自动";
    EarsLight: "Leicht", "Light", "轻量";
    EarsWhisperHelp: "Versteht am besten, was du sagst.\nWhisper braucht dafür etwa 1 GB Grafikspeicher. Während ein Spiel ihn hat, hört dich deine Figur nicht.", "Understands best what you say.\nWhisper needs about 1 GB of graphics memory for it. While a game has it, your figure does not hear you.", "最能听懂你说的话。\nWhisper 需要约 1 GB 显存。游戏占用显存时，角色听不到你。";
    EarsAutoHelp: "Genau, solange Platz ist.\nReicht der Grafikspeicher nicht oder braucht ihn ein Spiel, hört die leichte Erkennung zu. Im Spiel nur auf ihren Namen. Lädt einmal rund 40 MB für deine Sprache von Hugging Face.", "Exact as long as there is room.\nIf graphics memory runs short or a game needs it, the light recognition listens. In a game only to its name. Loads about 40 MB for your language once from Hugging Face.", "空间足够时使用精确识别。\n显存不足或游戏需要显存时，由轻量识别来听；游戏中只回应它的名字。会从 Hugging Face 为你的语言下载一次约 40 MB。";
    EarsLightHelp: "Braucht keinen Grafikspeicher.\nTinyASR läuft auf dem Prozessor und fällt nicht auf Geräusche herein, versteht lange Sätze aber etwas schlechter und nur die Sprache der Figur. Lädt einmal rund 40 MB von Hugging Face.", "Needs no graphics memory.\nTinyASR runs on the processor and is not fooled by noises, but understands long sentences a little worse and only the language of the figure. Loads about 40 MB once from Hugging Face.", "不需要显存。\nTinyASR 在处理器上运行，不会被噪音误导，但长句识别稍差，而且只懂角色的语言。会从 Hugging Face 下载一次约 40 MB。";
    MakesRoom: "Grafikspeicher für Spiele freigeben", "Free graphics memory for games", "为游戏释放显存";
    MakesRoomAlways: "Immer", "Always", "总是";
    MakesRoomAuto: "Automatisch", "Automatic", "自动";
    MakesRoomNever: "Nie", "Never", "从不";
    MakesRoomAlwaysHelp: "Macht Platz, sobald ein Spiel startet.\nFüllt es den Bildschirm, gehen Stimme und Sprachmodell. Bis es endet, gibt es nur feste Sätze ohne Stimme.", "Makes room as soon as a game starts.\nWhen it fills the screen, voice and language model go. Until it ends there are only fixed phrases without a voice.", "游戏一启动就让出显存。\n游戏占满屏幕时，语音和语言模型会退出。直到游戏结束，只有无声的固定语句。";
    MakesRoomAutoHelp: "Macht nur Platz, wenn es knapp wird.\nSonst bleiben Stimme und Sprachmodell beim Spielen da. Machen sie Platz, dann bis zum Ende des Spiels.", "Makes room only when it runs short.\nOtherwise voice and language model stay while you play. If they go, then until the game ends.", "只在显存不足时让出。\n否则玩游戏时语音和语言模型会保留。一旦让出，就持续到游戏结束。";
    MakesRoomNeverHelp: "Alles bleibt geladen.\nAuch wenn ein Spiel dadurch ruckelt.", "Everything stays loaded.\nEven if a game stutters because of it.", "一切保持加载。\n即使游戏因此卡顿。";
    Open: "Öffnen", "Open", "打开";
    About: "Über Nudgeling", "About Nudgeling", "关于 Nudgeling";
    AboutText: "Kleine Gesellschaft für deinen Desktop.", "Little company for your desktop.", "桌面上的小伙伴。";
    AboutLicence: "Freie Software unter der MIT-Lizenz. Die Lizenzen aller Teile stehen in THIRD-PARTY.txt im Programmordner.", "Free software under the MIT licence. The licences of all parts are in THIRD-PARTY.txt in the program folder.", "采用 MIT 许可的自由软件。所有组件的许可见程序文件夹中的 THIRD-PARTY.txt。";
    WhatIsNew: "Was ist neu?", "What is new?", "有什么新内容？";
    NotReleased: "Noch unveröffentlicht", "Not released yet", "尚未发布";
    ThisVersion: "deine Version", "your version", "你的版本";
    ChangesAdded: "Neu", "New", "新增";
    ChangesChanged: "Geändert", "Changed", "更改";
    ChangesRemoved: "Entfernt", "Removed", "移除";
    ChangesFixed: "Behoben", "Fixed", "修复";
    ChangesSecurity: "Sicherheit", "Security", "安全";
    DataFolder: "Datenordner", "Data folder", "数据文件夹";
    DataFolderHelp: "Eigene Figuren, voice.toml, apps.toml und Protokolle.", "Your own figures, voice.toml, apps.toml and logs.", "你自己的角色、voice.toml、apps.toml 和日志。";
    Yes: "Ja", "Yes", "是";
    No: "Nein", "No", "否";
    SearchedFor: "Gesucht:", "Searched for:", "搜索了：";
    SearchedInVain: "Nichts gefunden", "Nothing found", "没有找到";
    YesForSession: "Ja, für diese Sitzung", "Yes, for this session", "是，本次会话都允许";
}

/// Languages of the menu, each by its own name.
pub const UI_LANGUAGES: [(UiLanguage, &str); 3] = [
    (UiLanguage::De, UiLanguage::De.own_name()),
    (UiLanguage::En, UiLanguage::En.own_name()),
    (UiLanguage::Zh, UiLanguage::Zh.own_name()),
];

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
        UiLanguage::En | UiLanguage::Zh => format!("{number} {unit}"),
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
pub const fn ears(choice: Ears) -> (T, T) {
    match choice {
        Ears::Whisper => (T::EarsWhisper, T::EarsWhisperHelp),
        Ears::Auto => (T::EarsAuto, T::EarsAutoHelp),
        Ears::Light => (T::EarsLight, T::EarsLightHelp),
    }
}

/// Name and explanation of when the models make room.
#[must_use]
pub const fn makes_room(choice: MakesRoom) -> (T, T) {
    match choice {
        MakesRoom::Always => (T::MakesRoomAlways, T::MakesRoomAlwaysHelp),
        MakesRoom::Auto => (T::MakesRoomAuto, T::MakesRoomAutoHelp),
        MakesRoom::Never => (T::MakesRoomNever, T::MakesRoomNeverHelp),
    }
}

/// What a look of the figure is called. Those of the one that comes along have
/// names of ours; without a name it is what it starts with.
pub(crate) fn look(title: &str, language: UiLanguage) -> &str {
    match title {
        "" => T::WardrobeOriginal,
        "Dress" => T::LookDress,
        "Bikini" => T::LookBikini,
        "Sport" => T::LookSport,
        "Casual" => T::LookCasual,
        title => return title,
    }
    .get(language)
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
        (UiLanguage::Zh, _) => return format!("{title} · 在一起 {days} 天"),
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
        UiLanguage::Zh => format!("{hour}点"),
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
        (UiLanguage::Zh, 0) => "今天".to_owned(),
        (UiLanguage::Zh, 1) => "明天".to_owned(),
        (UiLanguage::Zh, 2) => "后天".to_owned(),
        (UiLanguage::Zh, days) => format!("{days}天后"),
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
        UiLanguage::Zh => [
            ("一", "星期一"),
            ("二", "星期二"),
            ("三", "星期三"),
            ("四", "星期四"),
            ("五", "星期五"),
            ("六", "星期六"),
            ("日", "星期日"),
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
        assert_eq!(together(UiLanguage::Zh, "朋友", 3), "朋友 · 在一起 3 天");
        assert_eq!(clock(UiLanguage::Zh, 1320), "22点");
        assert_eq!(day(UiLanguage::Zh, 3), "3天后");
        assert_eq!(clock(UiLanguage::De, 1320), "22 Uhr");
        assert_eq!(clock(UiLanguage::En, 480), "8:00");
        assert_eq!(time(485), "08:05");
        assert_eq!((length(45), length(60)), ("45 min".into(), "1 h".into()));
        assert_eq!(length(90), "1 h 30 min");
        assert_eq!(day(UiLanguage::De, 1), "morgen");
        assert_eq!(day(UiLanguage::En, 3), "in 3 days");
    }
}

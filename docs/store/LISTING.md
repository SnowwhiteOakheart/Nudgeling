# The page in the Microsoft Store

Texts to copy into Partner Center, one section per language. Every language of the package needs one (policy 10.7), so
there are three. The Chinese one has not been read by a native speaker; have it checked, or take `zh-Hans` out of
`packaging/windows/AppxManifest.xml`, `Strings/` and Partner Center.

Limits: description 10,000 characters, short description 1,000 (better below 270), 20 features of 200, 7 search terms, caption 200.
"What's new" stays empty at the first submission.

| Field | Value |
| --- | --- |
| Name | Nudgeling |
| Category | Entertainment (second: Personalization) |
| Price | Free |
| Website | https://snowwhiteoakheart.github.io/Nudgeling/ |
| Privacy policy | https://snowwhiteoakheart.github.io/Nudgeling/privacy.html |
| Copyright | © 2026 Snowwhite Oakheart |
| Additional licence terms | Code: MIT licence, https://github.com/SnowwhiteOakheart/Nudgeling/blob/main/LICENSE. The five figures: CC BY-NC-ND 4.0. |
| Store logo, 1:1 app tile icon 300 × 300 | `dist/msix/store-tile-300.png` (made by `package-msix.ps1`) |
| System requirements | Minimum: 8 GB memory, DirectX 12. Recommended: 16 GB memory, graphics card with 10 GB |
| Search terms | English: desktop companion, desktop pet, AI companion, virtual friend, 3D avatar, voice chat, mascot |
| | German: Desktop-Begleiter, Desktop-Haustier, KI-Begleiter, virtueller Freund, 3D-Avatar, Sprachchat, Maskottchen |
| | Chinese: 桌面伙伴, 桌面宠物, AI 伙伴, 虚拟朋友, 3D 角色, 语音聊天, 吉祥物 |

## Screenshots

The Store wants PNG files of at least 1366 × 768. Those in `docs/images` are smaller (the largest are 1720 × 560 and 1700 × 530), so
`packaging/windows/screenshots.ps1` takes eight pictures of 1920 × 1080 out of the demo video into `dist/msix/screenshots`.
The film shows the running program in front of drawn windows; its menus are in English.

| File | English | German | Chinese |
| --- | --- | --- | --- |
| `1-pushes-a-window.png` | It walks up and really pushes your window, if you allow it. | Sie läuft hin und schiebt dein Fenster wirklich, wenn du es erlaubst. | 只要你允许，它就会走过去，真的推动你的窗口。 |
| `2-rides-along.png` | Drag a window and whoever sits on it rides along. | Zieh ein Fenster, und wer darauf sitzt, fährt mit. | 拖动窗口，坐在上面的角色会跟着一起移动。 |
| `3-asks-first.png` | It asks before it looks at anything. | Sie fragt, bevor sie sich etwas ansieht. | 查看任何内容之前，它都会先询问。 |
| `4-movie-night.png` | Movie night with a visitor, a sofa and popcorn. | Filmabend mit Besuch, Sofa und Popcorn. | 和访客一起的电影之夜，有沙发和爆米花。 |
| `5-reminders.png` | Timers and reminders, held up on a sign. | Timer und Erinnerungen, auf einem Schild hochgehalten. | 用牌子举起来的计时器和提醒。 |
| `6-memories.png` | You can read and delete what it remembers. | Was sie sich merkt, kannst du lesen und löschen. | 它记住的内容，你都可以查看和删除。 |
| `7-works-along.png` | It works along while you work. | Sie arbeitet mit, während du arbeitest. | 你工作时，它也在一旁工作。 |
| `8-goes-fishing.png` | Sometimes it goes fishing on your browser. | Manchmal angelt sie auf deinem Browser. | 有时它会坐在你的浏览器上钓鱼。 |

A trailer is optional: `docs/videos/nudgeling-demo.mp4` has the right size (1920 × 1080, H.264), and as a thumbnail one of the pictures above.
Its last picture names GitHub; cut that off for the Store.

## English

**Short description**

> A little 3D companion that lives on your windows. It sits on them, pushes them if you let it, plays with you and, with an AI model on your own computer, talks and remembers your days together.

**Description**

```text
Please note: talking needs additional software. To talk with you, Nudgeling loads AI models and the programs that run them (llama.cpp and CrispASR) from Hugging Face and GitHub, 4 to 12 GB, only after you agreed in the setup assistant. This needs a graphics card with at least 8 GB of memory, 10 GB to also listen to you through the microphone, and does not work on Windows in S mode. Without them your companion lives on your desktop all the same, and speaks in fixed phrases.

Somebody lives here now. Nudgeling is a 3D companion with a will of its own. It sits on your windows, dangles its legs, climbs down on a rope, goes fishing on your browser and has the occasional visitor.

LIVES WITH YOUR WINDOWS
It walks along the taskbar, hops onto title bars and rides along when you drag a window. If you allow it, it even pushes windows aside. That is off until you switch it on.

TALKS WITH YOU
With the optional models it answers by voice or in writing, and you can hear how it feels. It speaks ten languages. It remembers what matters to you, and you can read and delete every memory.

KEEPS YOU COMPANY
Rock, paper, scissors, four in a row, card games, charades and movie night on the sofa. It works along while you work, holds up a sign when a timer is up, and knows when to be quiet.

FIVE COMPANIONS, OR YOUR OWN
Choose one of five figures or drop in your own VRM or GLB file.

PRIVATE BY DESIGN
No account, no advertising, no server of ours. Conversations stay on your computer unless you set up an online model yourself. It asks before it looks at your screen, a file or through the webcam. The microphone is only on if you set it up.

LIVE GENERATIVE AI
Answers are created live by an AI model. They can be wrong or inappropriate. You can report such an answer in the menu under System, "Report an answer".

AFTER UNINSTALLING
Windows removes the app with its models and data. Copies of the memories stay in the folder "Nudgeling" in your user folder, so that you do not lose them by accident. Delete the folder if you do not want them.

Nudgeling is free and open source.
```

**Features**

```text
Sits, walks and climbs on your windows
Pushes windows, only if you allow it
Talks by voice or in writing, with live generative AI on your own computer
A voice with feelings, in ten languages
Remembers what matters; you can read and delete all of it
Games: rock, paper, scissors, four in a row, cards, charades
Timers, reminders and a notepad
Five companions, or your own VRM or GLB figure
Quiet hours, and silence during fullscreen apps
No account, no advertising
```

## German

**Kurzbeschreibung**

> Eine kleine 3D-Begleitung, die auf deinen Fenstern lebt. Sie sitzt darauf, schiebt sie, wenn du es erlaubst, spielt mit dir und redet mit einem KI-Modell auf deinem eigenen Computer, das sich an eure Tage erinnert.

**Beschreibung**

```text
Bitte beachten: Zum Reden braucht es zusätzliche Software. Dafür lädt Nudgeling KI-Modelle und die Programme, die sie ausführen (llama.cpp und CrispASR), von Hugging Face und GitHub, 4 bis 12 GB, erst nachdem du im Einrichtungsassistenten zugestimmt hast. Das braucht eine Grafikkarte mit mindestens 8 GB Speicher, 10 GB, damit sie dir auch über das Mikrofon zuhört, und geht nicht mit Windows im S Modus. Ohne sie lebt deine Figur genauso auf deinem Desktop und spricht in festen Sätzen.

Hier wohnt jetzt jemand. Nudgeling ist eine 3D-Figur mit eigenem Kopf. Sie sitzt auf deinen Fenstern, lässt die Beine baumeln, seilt sich ab, angelt auf deinem Browser und bekommt ab und zu Besuch.

LEBT MIT DEINEN FENSTERN
Sie läuft über die Taskleiste, hüpft auf Titelleisten und fährt mit, wenn du ein Fenster ziehst. Wenn du es erlaubst, schiebt sie Fenster sogar beiseite. Das ist aus, bis du es einschaltest.

REDET MIT DIR
Mit den optionalen Modellen antwortet sie mit Stimme oder schriftlich, und du hörst ihr an, wie sie sich fühlt. Sie spricht zehn Sprachen. Sie merkt sich, was dir wichtig ist, und du kannst jede Erinnerung lesen und löschen.

LEISTET DIR GESELLSCHAFT
Schere, Stein, Papier, Vier gewinnt, Kartenspiele, Scharade und Filmabend auf dem Sofa. Sie arbeitet mit, während du arbeitest, hält ein Schild hoch, wenn ein Timer abgelaufen ist, und weiß, wann sie still sein soll.

FÜNF FIGUREN ODER DEINE EIGENE
Such dir eine von fünf aus oder nimm deine eigene VRM- oder GLB-Datei.

PRIVAT VON ANFANG AN
Kein Konto, keine Werbung, kein Server von uns. Gespräche bleiben auf deinem Computer, außer du richtest selbst ein Online-Modell ein. Sie fragt, bevor sie sich deinen Bildschirm, eine Datei oder etwas durch die Webcam ansieht. Das Mikrofon ist nur an, wenn du es einrichtest.

GENERATIVE KI IN ECHTZEIT
Antworten erzeugt ein KI-Modell im Moment des Gesprächs. Sie können falsch oder unpassend sein. Eine solche Antwort kannst du im Menü unter System mit "Antwort melden" melden.

NACH DEM DEINSTALLIEREN
Windows entfernt die App mit ihren Modellen und Daten. Kopien der Erinnerungen bleiben im Ordner "Nudgeling" in deinem Benutzerordner, damit du sie nicht aus Versehen verlierst. Lösche den Ordner, wenn du sie nicht willst.

Nudgeling ist kostenlos und quelloffen.
```

**Features**

```text
Sitzt, läuft und klettert auf deinen Fenstern
Schiebt Fenster, nur wenn du es erlaubst
Redet mit Stimme oder schriftlich, mit generativer KI auf deinem eigenen Computer
Eine Stimme mit Gefühl, in zehn Sprachen
Merkt sich, was wichtig ist; du kannst alles lesen und löschen
Spiele: Schere, Stein, Papier, Vier gewinnt, Karten, Scharade
Timer, Erinnerungen und ein Notizblock
Fünf Figuren oder deine eigene als VRM oder GLB
Ruhezeiten, und still bei Vollbild-Apps
Kein Konto, keine Werbung
```

## Chinese (Simplified)

**Short description**

> 住在你窗口上的 3D 小伙伴。它会坐在窗口上，经你允许还会推动窗口，陪你玩耍；借助在你自己电脑上运行的 AI 模型，它还能与你交谈，并记住你们一起度过的日子。

**Description**

```text
请注意：对话功能需要额外的软件。为了与你交谈，Nudgeling 会从 Hugging Face 和 GitHub 下载 AI 模型以及运行它们的程序（llama.cpp 和 CrispASR），共 4 至 12 GB，并且只有在你于设置助手中同意之后才会下载。这需要显存至少 8 GB 的显卡（若要通过麦克风听你说话则需 10 GB），并且无法在 S 模式的 Windows 上使用。没有这些软件，你的伙伴同样会住在桌面上，只是使用固定的语句。

这里现在住着一位伙伴。Nudgeling 是一个有自己想法的 3D 角色。它坐在你的窗口上晃着双腿，顺着绳子爬下来，在你的浏览器上钓鱼，偶尔还会有访客。

与你的窗口一起生活
它沿着任务栏行走，跳上标题栏，在你拖动窗口时跟着一起移动。如果你允许，它甚至会把窗口推开。此功能默认关闭。

与你交谈
使用可选模型时，它会用语音或文字回答，你能听出它的心情。它会说十种语言。它会记住对你重要的事，每一条记忆你都可以查看和删除。

陪伴你
石头剪刀布、四子棋、纸牌、猜动作，还有沙发上的电影之夜。你工作时它也在一旁工作，计时结束时举起牌子，也知道什么时候该安静。

五位伙伴，或使用你自己的角色
从五个角色中选择，或放入你自己的 VRM 或 GLB 文件。

注重隐私
没有账号，没有广告，也没有我们的服务器。除非你自己设置在线模型，否则对话只保存在你的电脑上。查看屏幕、文件或使用摄像头之前，它都会询问。只有在你设置之后，麦克风才会开启。

实时生成式 AI
回答由 AI 模型实时生成，可能有误或不恰当。你可以在菜单的“系统”中报告这样的回答。

卸载之后
Windows 会移除应用及其模型和数据。记忆的副本会保留在用户文件夹中的“Nudgeling”文件夹里，以免意外丢失。如果不需要，请删除该文件夹。

Nudgeling 免费且开源。
```

**Features**

```text
在你的窗口上坐、走、爬
推动窗口，仅在你允许时
用语音或文字交谈，生成式 AI 在你自己的电脑上运行
富有感情的声音，支持十种语言
记住重要的事；所有内容都可查看和删除
游戏：石头剪刀布、四子棋、纸牌、猜动作
计时器、提醒和记事本
五位伙伴，或使用你自己的 VRM 或 GLB 角色
安静时段，全屏应用时保持安静
没有账号，没有广告
```

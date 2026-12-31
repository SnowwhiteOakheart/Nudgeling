# Submitting Nudgeling to the Microsoft Store

Checked against the Microsoft Store Policies 7.20 (published 15 September 2026, in force since 22 October 2026). Texts for the page in the Store:
[LISTING.md](LISTING.md). Nothing here is done by a script: building the package submits nothing.

## 1. What only you can do

1. **Open an account** at <https://storedeveloper.microsoft.com>, as an individual. It is free; Microsoft checks an identity document and a selfie.
   The kind of account cannot simply be changed later. The publisher display name is public and must be free: for example `Snowwhite Oakheart`.
2. **Reserve the name.** Partner Center → *Apps and games* → *New product* → *MSIX or PWA app* → `Nudgeling` → *Reserve product name*. The name is kept for a
   limited time only, so do it when the package is ready. If it is taken, the display name in `packaging/windows/AppxManifest.xml` has to be the one you reserved.
3. **Copy three values** from *Product management → Product identity* into [packaging/windows/store-identity.psd1](../../packaging/windows/store-identity.psd1):
   `Package/Identity/Name`, `Package/Identity/Publisher`, `Package/Properties/PublisherDisplayName`. They are no secrets and may be committed.
4. **Build and check:**
   ```powershell
   .\package-msix.ps1
   ```
   ```powershell
   .\test-msix.ps1
   ```
   The package is then `dist\msix\Nudgeling-<version>.msix`, without `-test` in its name. It is not signed; the Store signs it.
5. **Let the certification kit run**, once, when it does not disturb you: it asks for an administrator and starts the program visibly.
   ```powershell
   .\test-msix.ps1 -FileOnly -Wack
   ```
   Unsigned programs are only a remark there. *Blocked executables* may name `cmd` or `powershell` as texts in a program; that matters for S mode only.
6. **Take the pictures** for the page:
   ```powershell
   .\packaging\windows\screenshots.ps1
   ```
7. **Fill in the submission** (section 2) and press *Submit for certification*. It takes up to a few days. Choose *Publish manually*, so that you
   can look at the page and install the app before everybody else does.

Try it yourself before that: a real talk with voice and microphone, a look through the webcam, weather by location, and the setup assistant inside the
package. The checks here show nothing on the desktop and so cannot cover these. Two ways:
* Developer mode, no certificate: unpack a package with a test identity and register it with `Add-AppxPackage -Register <folder>\AppxManifest.xml`; remove it with `Remove-AppxPackage`.
* From the Store: in *Pricing and availability → Visibility* choose a private audience first. Only named Microsoft accounts see it.

## 2. Page by page in Partner Center

### Pricing and availability
All markets, free, no trial. Leave out markets in which you do not want to be; China has rules of its own for generative AI, so think about leaving it out.

### Properties
* Category *Entertainment*, second *Personalization*. Not *Games*: that asks for more, and the games are a small part.
* *Does this product access, collect or transmit personal information?* **Yes**. Privacy policy: `https://snowwhiteoakheart.github.io/Nudgeling/privacy.html`
* Support contact: a mail address of its own is best. It is public, and it is the way for people without a GitHub account to report an answer.
* **Tick that the product uses live generative AI** (policy 11.16 wants it noted during submission; if there is no such box, the notes for certification say it).
* *This product depends on non-Microsoft drivers or NT services*: no. *Accessibility tested*: leave empty, nobody has.
* *Customers can install to alternate drives*: yes. *Backs up app data to OneDrive*: **no**, the data is private and large.
* System requirements: see the table in LISTING.md.

### Age ratings
The questionnaire of the IARC. Its words change now and then; answer what is true, a wrong answer can cost the listing. The answers, by topic:

| Topic | Answer | Why |
| --- | --- | --- |
| Kind of app | Entertainment, not a game, not a social network | |
| Violence, blood, fear | No | Stumbling and pushing in a cartoon manner |
| Sexual content, nudity | No sexual content. If asked about scanty clothing: **yes** | One figure has a swimsuit in its wardrobe |
| Bad language | No, but see generated content | |
| Drugs, alcohol, tobacco | No | |
| Gambling | No real money. If asked about **simulated** gambling: **yes** | Blackjack for cookies, five rounds, nothing to buy or win. May raise the rating, see section 5 |
| Users talk to each other | No | |
| Shares the location with other users | No | Rounded coordinates go to the weather service, never to users |
| Shares personal information with third parties | Yes, if the user sets it up | Online model with an own key |
| Digital purchases | No | |
| Unrestricted access to the internet | No | It searches words, but opens no pages |
| Generative AI, content that is not foreseeable | **Yes** | Free talks with a language model |

Expect 12 or higher. The page in the Store itself has to be fit for 12 (policy 11.1); no pictures of the swimsuit there.

### Packages
Upload the `.msix`. Device family *Windows 10/11 Desktop* only.

### Store listings
English (United States), German (Germany), Chinese (Simplified): LISTING.md. All three, because the package names all three languages.

### Submission options
**Restricted capabilities → runFullTrust:**

```text
Nudgeling is a classic Win32 desktop application (Rust, Direct3D 12 and Vulkan) in an MSIX package. runFullTrust is what lets a packaged desktop application run at all. It needs it for its core function, a 3D figure that lives among the windows of the desktop:
- a transparent, always-on-top overlay window through which clicks pass, drawn with wgpu
- EnumWindows, GetWindowRect and WinEvent hooks, so that the figure can stand on title bars and notice when a window moves
- SetWindowPos, to push a window aside. This is off until the user switches it on in the menu
- an icon in the notification area, global hotkeys, reading the battery and the volume
- starting the user's own local AI servers (llama.cpp and CrispASR) as child processes on 127.0.0.1
It never asks for elevation, installs no service or driver and writes nothing into the folders of other applications.
```

**The other capabilities** (no approval needed; for questions):

| Capability | For |
| --- | --- |
| `microphone` | Talking with the figure. Only if the user sets it up; turned into text on the computer, not stored |
| `webcam` | One picture when the user asks "What is this?", after a yes. Looked at by the local model, not stored |
| `location` | Weather for where the user is. Off until switched on; rounded to about a kilometre, not stored |

**Notes for certification:**

```text
WHAT IT IS
A 3D companion on the desktop. No account and no sign-in is needed. After the start the setup assistant opens. Everything can be tested without any download: choose "Without a language model" and no voice there, or just close the assistant. The figure then walks on the taskbar, sits on windows and speaks in fixed phrases.

FIRST STEPS
- Open a window that is not maximised: the figure can sit on it. Drag the window and it rides along.
- Right-click the figure: a wheel with everything there is to do. "Settings" has the pages, "Quit" ends the program.
- Left button: pick it up and drop it somewhere. The icon in the notification area hides it, too.
- Pushing windows is off. To test it: Settings > Behavior > "Nudge windows".
- Start with Windows is off. Settings > System switches it on through a startup task.

LIVE GENERATIVE AI (11.16)
This product uses live generative AI. Answers come from a language model on the user's computer (Google Gemma or Qwen, as published by their makers, no "uncensored" variants) or, only if the user enters a key of their own, from an online provider. Instructions in the program keep the companion friendly and harmless. Reports: Settings > System > "Report an answer" opens https://snowwhiteoakheart.github.io/Nudgeling/report.html.

ADDITIONAL SOFTWARE (10.2.2 to 10.2.4)
For talking, the setup assistant offers to load AI models and two open source programs that run them: llama.cpp (github.com/ggml-org/llama.cpp) and CrispASR (github.com/CrispStrobe/CrispASR). This is disclosed at the beginning of the description, needs a click after sizes and sources are shown, and is optional. Addresses are fixed in the app, only HTTPS, and every file is checked against a SHA-256 fixed in the app. This edition never loads newer ones by itself; they change only with a new version from the Store. They run as local servers on 127.0.0.1 without elevation and are deleted with the app. Needs a graphics card with at least 8 GB; not for Windows in S mode.

WINDOWS OF OTHER APPS (10.2.8)
The figure reads position and title of windows and moves them only through documented Win32 functions and only after the user switched it on. UI Automation is used read-only, when the user asks where a button is.

UNINSTALLING (10.2.7)
Windows removes app, models and data. Copies of the user's memories stay in %USERPROFILE%\Nudgeling on purpose, which the description and the privacy policy say.

The five figures were made by the publisher.
```

## 3. The version

The Store wants a first number above 0 and keeps the fourth for itself. `package-msix.ps1` adds one to the first: 0.14.0 becomes 1.14.0.0, and 1.0.0 will be
2.0.0.0. So every version is higher than the one before. The menu shows the real one.

An update: raise the version as for any release, build, upload the new package in *Update*, fill in "What's new" from the changelogs.

## 4. What is different in this edition

The program notices at run time that it is in a package (`nudgeling_desktop::store_package`); all other editions behave as before.

* Data in the folder of the package (`%LOCALAPPDATA%\Packages\<name>\LocalState`), copies of the memory in `%USERPROFILE%\Nudgeling\backups`. It does not take over the data of an
  edition from GitHub; its memory can be restored from a copy.
* Starts with Windows through a startup task. Who switches it off in the settings of Windows can only switch it on there.
* No search for new versions, neither of Nudgeling nor of llama.cpp and CrispASR.
* No uncensored models, no fan-made figures, and an entry to report answers.
* Brings the runtime of Visual C++ as files, which the assistant puts beside the programs it loads, because Microsoft's installer asks for an administrator.

## 5. What may go wrong

Said openly, the greatest risk first:

1. **Loading programs (10.2.2, 10.2.3, 10.2.4).** The policies allow additional software that belongs to the product and is disclosed. A tester can still
   see programs from GitHub as code that did not go through the Store. *Then:* put the Vulkan editions of both (about 180 MB unpacked) into the package and only load models, which are data.
   That also makes them work in S mode, because the Store signs them.
2. **An individual account and API keys (10.8.3).** The policy counts "API secret keys" to financial information, which products of individuals must not
   require for their primary functionality. Nudgeling does not: the field is optional, and the key stays in the password store of Windows. *Then:* take the online provider out of this edition.
3. **Live AI (11.16).** The makers' models rarely say something against the policies, but nobody can promise it. The character can be rewritten by the user. Reports have to be answered.
   *Then:* stricter instructions, or a filter for answers.
4. **Window titles, reading windows, pushing windows (10.2.8, 10.5.2).** All with switches, but unusual. Looking things up on the internet is on by default; if a tester calls the words
   personal information, it has to be off by default in this edition.
5. **Age rating.** Blackjack may count as simulated gambling and raise the rating, in some countries a lot. *Then:* leave Blackjack out of this edition.
6. **runFullTrust** has to be approved. For classic desktop programs that is usual.
7. **Figures.** The five are licensed CC BY-NC-ND by their maker, who is the publisher. If the account belongs to somebody else, a written permission has to be ready (11.2).
8. **Plugins** run programs that the user installs, and content folders add texts. Both are for people who know what they do; a tester may ask about them.
9. **The privacy policy names a pseudonym.** For the law of the EU a name and a way to write to you may be needed. That is a question for a lawyer, not for a script.

## 6. Checked and not checked

`test-msix.ps1` checks the file and, invisibly, the program inside a real package: data and copies in the right places, nothing in the program folder, the startup task, the
end from the menu, and that Windows removes everything. With `-LlamaServer <file>` also that a loaded llama-server finds the runtime of Visual C++ in the package.

Not checked by it: the visible window, sound, microphone, webcam, location and the setup assistant inside a package, Windows 10, and the certification kit.

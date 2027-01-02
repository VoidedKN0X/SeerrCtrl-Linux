# Changelog

What changed in each release of SeerrCtrl for Linux, newest first. Every release on the [Releases page](https://github.com/VoidedKN0X/SeerrCtrl-Linux/releases) has the same notes, with the download and its SHA-256.

This file follows the release list in the app's AppStream metadata (`data/com.vknxworks.SeerrCtrl.metainfo.xml`), which is what GNOME Software shows.

## v1.0.40 (2027-01-02)

**Fixed**

- The box for a comment on an issue, and the filters on a person's page, fit in the low strip that is left with the phone on its side and the keyboard open
- With the phone on its side and the keyboard open there is only a low strip left for the app. The field you type in now stays in sight there in more cases, also with very large text
- Discover, filters: a finger that goes up or down over a slider now scrolls the page. Before, it also changed the value
- When a server sends the app on to another server, that one is no longer told the address the app came from
- A newer library for the connection with the phone's keyring, where the app keeps its keys

Tested on a PC with the phone's system and a made-up server: a season requested, a request changed, a Radarr server tested and removed, the account settings; 400 starts with and without a PIN. On a Fairphone 6: the update from 1.0.39 with a PIN, the sign-in kept, a wrong and the right PIN, five starts while locked. Not tried: a real server.

## v1.0.39 (2027-01-01)

**Services and notifications**
- Radarr and Sonarr servers that were added with an older Seerr now show the switches "Enable scan", "Don't search on add" and "Tag requests with the user" too. Before, they were missing there
- Four settings of the notification agents had a name made from their English key. They now have a proper name in every language: "Notification role ID", "Notification language", "Use the recipient's language" and "Use the public Seerr logo"

Seen on a PC with the phone's system, with a made-up server, and what it was sent: an old entry saved with and without touching the switches; the Discord and e-mail pages in German and French, and Discord in Dutch in twice the text size; 37 pages in German and French on a screen of 360 points. On a Fairphone 6: the update from the version before with a PIN, a wrong and the right PIN, and two more locked starts. Not seen on the phone itself: these pages

## v1.0.38 (2027-01-01)

**Fixed:** **Settings that Seerr leaves out of its answer while they are empty can now be filled in.** They were missing from the app's pages: the user and password of the mail server and its PGP key, the name and picture of the Discord bot, the sign-in for ntfy, the authorization header of the webhook, the anime profile, folder and tags of a Sonarr server, the address base and external address of Radarr, Sonarr and Tautulli, and your own Pushbullet and Pushover tokens. They are only sent once something is typed there.

- A Sonarr server without a language profile can be added. Seerr refused it, because the app sent that field with nothing in it.
- A number that the server holds as empty (a port, the blocklisted tags limit, a priority) is shown as a number field again. It had become a text field, and what was typed there was sent as text.
- A number that Seerr can't do without can't be saved empty any more: the field is marked in red.
- A setting the app doesn't know, with nothing in it, is shown as "Not set" and can't be changed.

Tested on a PC with the phone's system and a made-up server that answers as Seerr's source code says: most of the settings above filled in and saved, some emptied again, a new Sonarr server added, and everything the server got compared; all pages in German with large text. On a Fairphone 6: the update from 1.0.37 with a PIN, a wrong and the right PIN, and locking again. Not tried: a real server, Plex, Overseerr, the PGP key and the address base of Radarr.

## v1.0.37 (2027-01-01)

**Fixed:** **A port in the server's settings has to be a number from 1 to 65535.** For the proxy, the mail server, the media server and the Radarr and Sonarr servers another number was sent to the server. Now it's marked in red, and nothing is saved until it's right.

- In the metadata settings the two fields are called "Series" and "Anime", and libraries say "Movies" or "Series", in the phone's language.
- Ratings and file sizes have a decimal comma in Dutch, French and German.
- Long German words break where a syllable ends.
- A file read at the very moment it is saved for the first time no longer counts as damaged.

Tested on a PC with the phone's system and a made-up server: port 0, 65535, 65536 and an emptied one, a server that already had a wrong port changed in another field, and what the server got read back; all pages in German with large text; a missing and a damaged lock file. On a Fairphone 6: the update from 1.0.36 with a PIN, a wrong and the right PIN, and locking again. Not tried: a real server.

## v1.0.36 (2026-12-31)

**Fixed:** **Numbers in the server's settings.** A number that you emptied or mistyped could be saved as one of the keys you typed on the way, for example 12 for "12x", and a list of tag IDs with a letter in it was saved without that part. This was so in every version from 1.0.0 to 1.0.35: in the server's settings, the Radarr and Sonarr servers, the override rules, the notification services, the default request limits and a user's own limits. Now a text that is no number is marked in red, and nothing is saved until it's right. If you changed numbers there in SeerrCtrl, look at them once on your server's own web page.

A user's request limits can now also be set when the server says nothing about them yet. When you turn push off or change its address, the connection to your ntfy server closes at once; it stayed open until the app ended.

Tested on a PC with the phone's system and a made-up server: numbers and lists typed key by key, emptied and mistyped on all these pages, with what the server got read back; 400 starts with and without a PIN. The ntfy connection only in an automatic test. On a Fairphone 6: the update from 1.0.35 with a PIN, a wrong and the right PIN. Not tried: a real server.

## v1.0.35 (2026-12-31)

**Fixed:** **The settings page shows what was read from a file.** After "Restore settings from a file" it went on showing the choices from before until you left it; now it shows the new ones at once and stays where you were. After a window to save a file, the app could now and then close by itself; that is fixed. Tested on a PC with the phone's system and made-up data: settings saved to a file, every choice changed and the file read back, with the page compared before and after and after a restart; 400 starts with and without a PIN. On a Fairphone 6: the update from 1.0.34 with a PIN, a wrong and the right PIN. Not tried: a real server.

## v1.0.34 (2026-12-31)

**Fixed:** **The panel that adds a slider to Discover can be used with the phone on its side.** It was higher than the screen there, and its "Add" button stood below the edge with no way to it. Now its content scrolls; with the phone upright it looks as before. When a server's certificate isn't trusted, signing in now says so in one plain sentence and names the option that helps, which is above the message and not below it. The fingerprint of a certificate stands in groups of four pairs, so that a line never ends inside one and it is easier to compare. In very large text a message at the bottom no longer breaks a word where the whole word has room. After turning the phone back upright the window no longer stays wider than the screen because of a large number. Tested on a PC with the phone's system and a made-up server, also with an untrusted certificate: the pages at 360 pixels wide in German and French, in normal and larger text, and the panel and the fingerprint also on its side and in very large text. On a Fairphone 6: the panel in English and German, and the update from 1.0.33 with a PIN, a wrong and the right one, and the lock when the app is covered. Not tried: a real server.

## v1.0.33 (2026-12-31)

**Corrected: the privacy text in the settings.** It now also names Gravatar and Plex, which are used for profile pictures if you turn those on, and the ntfy server you chose, with push through ntfy on. What the app connects to hasn't changed.

Checked on a PC with the phone's system and made-up data: the settings page in English, Dutch, German and French on a screen of 360 points, also at 1.3 and 2 times the text size. On a Fairphone 6: updated from the last version with an app PIN, a wrong and the right PIN, five starts, the settings page. Not tried: a real finger on the screen.

## v1.0.32 (2026-12-30)

With large text, the grey hint in an empty field stays whole: its letters get smaller or its text is shorter; before, its end was cut off. The menu that adds users no longer goes over the edge of the screen with large text, and a setting's long value stands whole below its name instead of cut off beside it. The long title of a sheet, such as the one for a new local user, is whole. Checked on a Fairphone 6 with made-up data and a test build of the same code: updated from 1.0.31 with a PIN, PIN changed, after a restart the old one is refused and the new one opens. On a PC with the phone's system: every page in German and French at twice the text size, the menu and the sheet for a new user opened, and 100 starts with and without a PIN. Not tried: turning the phone itself, a real finger.

## v1.0.31 (2026-12-30)

With the phone on its side, the page for your PIN goes back to its top after a wrong PIN, so you see "Wrong PIN" or how long to wait. Before, that text stayed out of sight when you had scrolled down to the lower digits. When the phone asks for the keyring's password while the app is locked, you can type your PIN meanwhile: the page says that it waits and opens by itself once you've answered. When your sign-in is no longer in the phone's keyring, the sign-in page says so; before, it was simply there. A picture with so many points that opening it could fill the phone's memory is left out. With large text, titles stay whole over more lines, and "About" shows each name above its value. Checked on a Fairphone 6 with made-up data and a test build of the same code: updated from 1.0.30 with a PIN, a wrong PIN refused, PIN changed, after a restart the old one is refused and the new one opens. On a PC with the phone's system: the lock page on its side at two text sizes with wrong PINs, the wait and the right PIN, a far too large picture and damaged ones beside ordinary posters, which still show, large text in German and French, the PIN typed while the keyring's question is up, and 100 starts with and without a PIN. Not tried: turning the phone itself, a real finger.

## v1.0.30 (2026-12-30)

"Reset" on the page with the Discover sliders now asks first, because it changes the Discover page for everyone on the server and deletes sliders you added. A damaged picture from the server could make the app stop responding; now its place stays empty and the app keeps working (seen on a PC with the phone's system, not on a phone). With large text, the chosen value of a setting now stands under its name instead of "…", page titles and a person's name take more lines, and a person's page no longer gets wider than the screen. The page for your PIN starts at the top when the phone is on its side. When the phone doesn't confirm that it's you after "Forgot PIN?", the app now says that nothing was deleted.

## v1.0.29 (2026-12-29)

"Regenerate API key" in the server settings now asks first, because everything that uses the old key stops working. The key there can now be shown with the eye and copied; before, it always stayed hidden. Text you typed on that page and hadn't saved yet stays when you make a new key.

## v1.0.28 (2026-12-29)

A film or series page also scrolls when your finger starts on the description; before, that marked the text. Pulling down to refresh works from there too. The rows with facts no longer darken when you tap them, as they open nothing. With a mouse you can still mark the description. Scrolling by finger was tested on a PC with a simulated touch screen, not yet with a real finger on the phone.

## v1.0.27 (2026-12-29)

in "Upcoming", SeerrCtrl could close by itself: when you tapped two lists quickly after each other and went back before a slow server had answered both. That no longer happens. The page also shows only the list you tapped last; before, the list of an earlier tap could appear under it.

## v1.0.26 (2026-12-29)

A long comment on an issue pushed "Save" out of reach, and on a phone on its side a job's new schedule could not be saved; both windows scroll now. A comment scrolls along while you type, and in a low window (the phone on its side, with the keyboard open) the title and filters scroll along with the list, the search field stands at the top, and the field you type in comes back into sight when you turn the phone. A request that is swiped slides whole; the cards waiting for approval have a small gap between them for that. Tested on a PC with the phone's system and a stand-in for the server, at normal and double text size; a long comment, and the update from 1.0.25 with PIN unlock, a new PIN and a restart were also checked on a Fairphone 6, the swipe only on the PC.

## v1.0.25 (2026-12-28)

In large text, "Regenerate API key" and "Save" in the general settings stand below each other when they don't fit side by side, and long button texts such as "Save changes" take two lines. The key that protects the app PIN is now read back from the keyring with the same care everywhere, and with several entries the first one made counts. A rare case in which the app wouldn't have opened is gone; it was found by reading the code and never seen in SeerrCtrl. Tested on a PC with the phone's system and on a Fairphone 6, both with a stand-in server: the settings in large text, saving them, and the update from 1.0.24 with an app PIN, a change of the PIN and a restart.

## v1.0.24 (2026-12-27)

**Fixed: opening the page of your Plex or Jellyfin server could switch all its libraries off.** This happened with Seerr 3.4 and older, Jellyseerr and Overseerr: there, only asking for the list switches everything off that isn't named. If you opened that page in SeerrCtrl on such a server, look in Seerr under Settings whether your libraries are still on. Now the page only reads them, and the switches and "Sync libraries" work with these versions too. "Save" in the general settings, the user settings, the media server and the Radarr and Sonarr servers no longer sends fields that Seerr refuses as read-only. These two were found by reading Seerr's source and then seen on a PC with the published 1.0.22 and a made-up server. "Permissions for several users" no longer takes away their other permissions. Before, ticking one permission replaced everything these users could do with only that one. Now it starts from what they have in common; when their permissions differ, SeerrCtrl says so and only saves after you confirm that you replace them. Yourself and the owner can't be selected, because Seerr skips them. In the settings of a Radarr or Sonarr server, a field without a choice, such as the anime profile, says "Not set"; before, the first entry of the list stood there as if it was chosen. A swipe over a request that is cut off half-way, for example because another page opens, no longer approves or declines it; 1.0.22 still did, also seen on a PC. After you approve or decline a request the page stays where it was. Messages about a refused action show on the open sheet; before, they were hidden behind it. An edited comment, a new slider, the schedule of a job and an override rule stay open with what you typed when Seerr refuses them. An empty or unreadable answer from the server is shown as such and is no longer saved back as empty settings. Tried on a PC with the phone's system and a made-up server, and the update on a Fairphone 6; not with a real Seerr server.

## v1.0.23 (2026-12-27)

**Fixed:** SeerrCtrl now notices when your session on the server has ended, and asks you to sign in again; the checks in the background then stop and tell you once. Before, only the word of a proxy or of a Wi-Fi that wants a sign-in counted, and that signed you out although your session was still good (both found by reading the code). When a proxy or a Wi-Fi sign-in page answers instead of Seerr, the app says that. When a saved sign-in is damaged, the app says so. When the app lock comes on while your PIN is being checked or while "Turn off app lock" is still at work, the lock now stays on and the PIN is asked again; before, the lock could go off anyway (found by reading the code). Unlocking with your fingerprint: the app asks for your finger on every lock while it is in front, stops asking when you leave it, and tries once more when another program has the reader. When you leave Settings while it asks for your finger to turn this on, it stays off. After this update the app asks for your PIN once before your fingerprint opens it again. Short messages at the bottom are no longer broken inside a word, and long ones stay inside their frame. Dates are in your phone's language. With very large text, pages are no longer wider than the screen: long words go on a second line. Checked with a stand-in server on a Fairphone 6 and on a PC with the phone's system; the fingerprint only with a stand-in reader, not with a real finger. A real Seerr server hasn't been tried.

## v1.0.22 (2026-12-26)

**Fixed:** With fingerprint unlock on, you can type your PIN while SeerrCtrl waits for your finger. Before, the number keys did nothing for up to 30 seconds. SeerrCtrl now says so when a setting can't be saved, for example because the phone's storage is full. Turning on fingerprint unlock asks for your PIN first. Turning the app lock on can't replace the PIN of a lock that is already on; that last part was checked by automatic tests only. Tried on the phone with a stand-in server and made-up data: a setting that couldn't be saved, the PIN while waiting for a finger, the app locking before the finger came, and the update from 1.0.21 with a PIN. The fingerprint parts were tried with a stand-in reader, not with a real finger.

## v1.0.21 (2026-12-25)

**Fixed:** a damaged server, settings or lock file is no longer written over: it is kept under another name and you are told once, and the app lock stays on. Logging out is noted on the phone first, so a saved sign-in can't come back at the next start; if that can't be noted, the app says you are still signed in. A new sign-in is never kept for the old server address. A change your server answers by sending it on to another page or address is no longer counted as done; the app says so. The keys of the PIN page no longer move when a message appears.

**New:** haptic feedback in the same places as the Android version. It follows the phone's own feedback setting.

Tested on a Fairphone 6 with a stand-in server: damaged files, logging out, the PIN page, and updating from 1.0.20 with a PIN set. Changes that are sent on, a log-out that can't be noted and saving a sign-in for a new address were only tried in automatic tests. Not tested: a real Seerr server. The haptics were checked without anyone feeling them on the phone.

## v1.0.20 (2026-12-25)

The app lock covers open sheets, menus and questions too, and after unlocking they are still there. In Settings, server addresses stand side by side and long menu entries are shown whole.

## v1.0.19 (2026-12-24)

the studio and network tiles show the name while the logo isn't there (they were blank).
Fixed: the text fields of the sign-in page have a name for screen readers.

## v1.0.18 (2026-12-24)

When the phone's keyring doesn't answer at the start, SeerrCtrl says your sign-in can't be read right now and that you're not signed out, and goes on by itself as soon as the keyring answers. A PIN that couldn't be checked isn't called wrong and doesn't count as a wrong try, and the app says so when the key behind the PIN is gone. A wait after wrong PINs goes on while the app is closed and doesn't begin again once it is over. Settings stays open after App lock is switched on or off, instead of dropping you on the home page.

## v1.0.17 (2026-12-24)

Status words such as Available, Pending and Declined are now easy to read in light mode. Pull down to refresh also works on a list that is shorter than the screen, such as a few open issues.

## v1.0.16 (2026-12-23)

The app lock's settings now say correctly that your phone checks the fingerprint.

## v1.0.15 (2026-12-23)

With large text, your account settings fit the screen again, long notification names included. In lists of films and series, the availability dot is on the poster instead of beside it.

## v1.0.14 (2026-12-23)

"Forgot PIN?" now asks twice, logs out and deletes the sign-in, the saved pages and pictures first, and takes the lock off last. If the app is stopped halfway, the reset is finished at the next start, before anything is shown.

## v1.0.13 (2026-12-22)

**Fixed:** "just now" on requests and a title's original language are now in Dutch, French and German too.

## v1.0.12 (2026-12-22)

Messages about a failed connection or a file that cannot be read or written no longer show the system's own text such as "Connection refused (os error 111)": they say what happened in plain words, in English, Dutch, French and German.

## v1.0.11 (2026-12-22)

Discover opens faster and uses less data: posters now load as they come near the screen instead of all at once. A title's buttons keep one tidy layout in every language, account settings show the fields your server really has, and connection problems are explained in plain words.

## v1.0.10 (2026-12-22)

The tab bar now blurs what is behind it, so its icons stay readable over posters and buttons. The app lock is harder to get around: it stays on if its file is deleted and SeerrCtrl locks when the phone locks or sleeps. With JellyCtrl installed, Play opens an available film straight in JellyCtrl. Tapping the tab you are already on scrolls its list back to the top, and messages show above the tab bar.

## v1.0.9 (2026-12-16)

A new server over plain HTTP is only accepted on your own network or VPN (the server you already use keeps working), and instant notifications no longer come with ntfy.sh filled in: you enter your own ntfy server first.

## v1.0.8 (2026-12-16)

Final review on a real phone: layout and text fixes (labels no longer cut off, in all four languages), lower idle CPU use where found, and screenshots for GNOME Software. Details in the commits.

## v1.0.7 (2026-12-15)

The floating tab bar sits lower: 12 px above the bottom edge instead of higher up, with lists, mini player, buttons and toasts moved along.

## v1.0.6 (2026-12-15)

Full review: memory leaks fixed, lower idle battery use, smoother scrolling with the Android blur, text grows with the system text size, no keyboard popping up on page open, a "Run in the background" switch where the app can run in the background, translations and dates in your language, and many smaller look and stability fixes.

## v1.0.5 (2026-12-14)

Can hand its notifications to NtfyCtrl, the shared ntfy service: one small background process for all Ctrl apps instead of each app staying resident. Notifications look exactly the same. Without NtfyCtrl the app works on its own as before.

## v1.0.4 (2026-12-14)

Screens line up with the Android app: content and top bars 20 px from both edges, no doubled top bar padding.

## v1.0.3 (2026-12-14)

The Ctrl Tonal look of the Android app: colours from one tone (colour from the system accent by default), floating tab bar, new hero, cards, switches and top bars, new app icon, system fonts.

## v1.0.2 (2026-12-14)

Tautulli can now be set up when Seerr has no Tautulli settings yet; app icon now shows right after install.

## v1.0.1 (2026-12-13)

A keyring that failed to answer could make the app replace its encryption key (losing saved data) or stop the app PIN from working; now it waits and asks you to unlock the keyring.

## v1.0.0 (2026-12-13)

First release.

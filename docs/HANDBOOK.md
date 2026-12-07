# Parley handbook

The user guide. It grows with the app: each module adds the pages for what a learner can now do,
and every example in it has been run.

## Version 0.1.0

Building from source (see `README.md`) gives:

- the desktop app, which teaches offline: onboarding with a placement test, the learning path,
  lessons and reviews, the streak and stats, settings, and backups (below), and lets you set up AI
  when you choose to: publik API, your own key or a local model, with a connection check; with
  AI set up, fresh lessons, graded stories, course packs to share lessons, AI checks of free
  translations, and explanations of answers that were almost right or wrong; and it reads every
  sentence of the course language aloud, at normal speed or slowly, through your computer's own
  voice or a natural voice, with listen-and-type exercises in the lessons; and it checks a
  sentence you say into the microphone, word by word, through your AI provider or a local
  Whisper model, with say-this exercises in the lessons;
- the `parley` command-line tool, which answers `parley --version --json` with
  `{"name":"parley","version":"0.1.0"}` and refuses an unknown argument with
  `error: unknown argument <arg>. Run parley --help.`;
- the course content tools below;
- the scheduler and the placement test, which the command line can already show;
- the offline lesson engine: grading, template lessons, XP and streaks, which the command line
  can already show too.

### The desktop app

Build the front end, then run the app (the front end is embedded at compile time):

```
npm --prefix app run build
cargo run -p parley-app
```

Everything below works with no network and no AI. Parley asks about AI only when you choose
**Set up AI** (see *AI* below), never at launch or during onboarding. The first launch offers
**Sign in with publik** once (see *First launch*), with **Use Parley without signing in** beside
it; that screen is not the AI setup and sends nothing until you press a button.

Only one copy of Parley runs at a time: starting it again, from a shortcut or another
`cargo run`, brings the open window to the front (restored if it was minimised) instead of
opening a second one.

**First launch.** The first screen is *Sign in with publik*: "Sign in with your publik account to
use publik API for Parley's AI features whenever you want them. Parley works without an account,
also offline.", publik's own disclosure word for word, and "While you are signed in, Parley tells
publik when you open it and every 30 minutes while you use it, with no computer name. You can turn
this off in Settings > AI." Nothing is sent until you press a button. **Use Parley without signing
in** goes straight on, also with no network. **Sign in with publik** sets this computer up with
publik if it is not yet, opens publik's sign-in page in your browser and says "Waiting for you to
sign in in your browser." while Parley checks every 3 seconds; once you have signed in, Parley
goes on by itself. Pressing **Sign in with publik** again opens the page again. After 10 minutes
without a sign-in it says "No sign-in after 10 minutes. Press Sign in with publik to try again.";
with no connection, "publik is not reachable. Check your connection." with **Retry**; a build
without publik's app token says "This build has no publik API app token." and offers only **Use
Parley without signing in**. Either answer is remembered, so the screen does not come back (after
**Delete everything** it does, unless this computer is still signed in), and *Settings > AI* keeps
**Sign in with publik** for later. Signing in
chooses no AI provider: the AI setup still comes the first time you use an AI feature. Esc does
nothing on this screen.

Then onboarding, one step at a time: *Welcome to Parley* ("Learn by speaking. No hearts, no ads,
nothing to buy.", **Start**); *Choose a language* (Spanish, French or German, taught from
English); *Course pack*, which offers the language's sentence pack with its size first
("Download the Spanish course pack (246.8 MB)?"; **Download** shows a bar that fills as the pack
arrives, with how far it is under it, such as "42% · 103.7 of 246.8 MB", then "Checking the
download…" for the few seconds it takes to check and install it; the pack is installed only once
all of it has arrived and matches its pinned size and checksum, so a download that stops
partway installs nothing; for a language with no pack in `content/packs.lock.toml`, or after
**Download** when the pack's address answers that there is no such file, it says "No course pack is published for Spanish yet. Parley works without it, with
fewer example sentences." instead, and **Continue** goes on without it); *Daily goal* (10, 20, 30 or
50 XP a day, 20 by default); and *Where to start*: **Take the placement test (about 5 minutes)**
or **Start from the beginning**. The placement test asks 15 questions ("Question 4 of 15", with a
progress bar), or fewer when the first few show you are starting from scratch. Each is about one
skill's words, verbs or phrases, in turn: a word into English, a gap in one of the skill's
sentences (with the sentence's English under it), a word into the language you are learning, and
four words to match with their meanings (**I don't know** is always fine). No word is asked twice.
Each new question puts the cursor in the answer box, whether you answered the last one with
Enter, **Next** or **I don't know**, so you can type straight away. It ends with your score and
where you start, such as "You got 7 of 15. You're around A1. You'll start at Unit 3: Food and
drink.", and two buttons: **Start at Unit 3** and **Start at Unit 1** (just **Go to my path** when
you start at Unit 1). Nothing is recorded until you choose. The units before your start count as
tested out: the path marks their skills "Tested out", and their words come back in your reviews,
so a wrong guess is caught.

**The path.** While it opens, the path says "Opening your path…" with grey rows and no buttons
yet. Then your streak ("🔥 3 days", with this week's days under it as dots, Monday to Sunday:
filled for a day you practised, ringed for one a freeze kept, faint for days to come) and today's
goal, a ring that fills with today's XP
("12 of 20 XP today") and stops full once the goal is met ("20 of 20 · goal reached", however far
past it the day goes; the extra XP still counts in Stats and the weekly record), your level
("Level: A1 · 34% of the way to A2": the level of the first unit with a skill not yet practised,
and the share of that level's skills practised, mastered or tested out), then a Next card
that says what comes next ("Next: Clothes · lesson 2 of about 4", or "Next: the story of Unit 4 ·
Around town") above **Continue** (the next lesson of the first skill you can learn; before a skill's first lesson it
opens the skill's page, so you see its words before you are asked them; and when you have just
finished a unit through its lessons, its written story first, until you have opened it),
**Review (n)** with the number of
cards due, **Stats** and **Settings**. Before any AI is set up, a card says "Parley works without
AI. Set it up for fresh lessons, answer checks and conversations." with **Set up AI**; once a
provider is chosen, a chip says which ("AI: publik API" with the balance line under it, "AI: your
own key" or "AI: local model"). Below them every unit with its level ("Unit 1: Hello · A1") and its
skills with their state: locked, available, learning, practised, or the Mastered badge. The skill
Continue leads to says "You are here", and the path scrolls to it when it opens (at once, with no
motion, when the system asks for reduced motion). A unit whose every skill is still locked is
folded to "4 locked skills" with **Show the skills**. A skill opens its detail: what you will
be able to do, its grammar note, its words, and **Start lesson (about 2 min)** (the minutes follow
the lesson length in Settings); a locked skill says which skill to finish first.

**Lessons.** "Exercise 3 of 12" at the top, then one of: *What does el día mean?* (four choices),
*Translate into Spanish* or *Translate into English* (typed, or built from tiles), *Fill the gap* with an English hint (which names the word when the gap wants
another form of it: "can (pouvoir)" for *peux*), and *Match the pairs*: the words numbered
from 1 on the left, their meanings lettered from A on the right in a shuffled order where no
meaning sits beside its own word; choose a word and a meaning, either way round, to make a pair. Both
halves of a pair then show the word's number in the pair's own colour, and nothing on the screen
moves; **Start over**, under the columns, undoes every pair. When the pairs are checked and one
is wrong, the wrong pairs are outlined and crossed, and the result lists the right ones ("Here are
the pairs:"). Every exercise you type an answer
to (translations, gaps and listening) has **Type** and **Tiles** above the answer: with tiles,
you build the answer from its words and a few others of the lesson, with the mouse or with 1 to 9
(Backspace takes the last one back), and it is checked exactly as if you had typed it. Your
choice is remembered for later lessons (Settings > Learning, *Answer with*). Under an answer in the
language you are learning, a row of its accented letters (é è ê à ç … in French; á é í ó ú ñ ü ¿ ¡
in Spanish; ä ö ü ß in German) types the letter where the cursor is. A sentence you have just translated
one way is not asked the other way within the next three exercises, in lessons and in reviews,
unless the session is too short to keep them apart. Exercise types take turns (a new word's gap,
then the next word's translation), and no more than three of one type come in a row, unless the
only exercises that could go in between would ask a word before you first meet it or bring a
sentence's two directions closer than that: a first lesson of five new words starts with four
"What does … mean?" questions before Match the pairs. A word the lesson does not introduce comes
up at most twice in it (a new word keeps its three: its first meeting, Match the pairs and its
gap or translation), and once every word of a skill has been met, its lessons also bring back the
words you know least from earlier skills, taking turns with the skill's own. **Check**, in the bar at the foot of
the window, shows the result above it: Correct, Almost, Typo, Not quite or Not checked, the
reason, the correct answer and, for a sentence from the course pack, its Tatoeba author ("Sentence
by … on Tatoeba"). A right answer gets a line that names what you did when Parley knows it ("You
got it this time." after a miss earlier in the lesson, "Nice, that one was tricky.", "Right, and
the article too.", "Right, accents and all.") or one of five plain ones ("Well done."); a wrong one
says what the answer is ("La viande is meat.", "Meat is la viande.", "The missing word is
viande.", "A correct answer: Je mange de la viande.") and "You'll see it again soon." when the word
is coming back. "Almost: mind the accent: …", the article lines and "Typo: …" read as before. **Continue** then takes the place of **Check** in that bar, so with the mouse the
button to press is in the same place on every exercise, however long the result. Not checked
means a free translation Parley cannot decide offline: the sheet shows one correct answer from the
course under yours, so you can compare (for *Nous n'avons pas de sucre.*, "A correct answer: We
have no sugar."); **I was right** counts yours as right and asks "Accept this answer from now
on?": **Yes, from now on** accepts it in later lessons too, **Just this time** only now; **Check
with AI** asks the AI judge
(see *Answer checks* below), and **Continue** (or Enter) leaves it unchecked. The keyboard does it
all: Enter checks and continues, 1 to 4 choose an option, a number and a letter (3 then A, or A
then 3) make a pair, Backspace or Esc lets go of a half-made pair, and Esc asks "Quit this
lesson?"; **Keep going** (or Esc again) puts you back in your answer, ready to type. With
nothing typed, Check (or Enter) gives the answer's first letter instead of a refusal: "Starts with
G. Answer what you remember, or choose I don't know.", and a right answer after it counts as
helped by a hint. **I don't know**, beside Check on every exercise but a speaking one, shows the
answer as a wrong one, and the word comes back soon. Before a verb is first asked, a card above
its first exercise shows its present forms: "Pouvoir – to be able to: je peux, tu peux, nous
pouvons."; a near miss on a form then says "Almost: right verb, wrong form – peux".
The line in the bar, beside the button, names the keys of the exercise shown. The summary shows
the XP earned, how many of the checked answers were correct ("10 of 10 correct"; an answer that
was almost right or a typo counts as correct, as it does for XP), how many were
left unchecked ("2 not checked"; an unchecked answer is never counted as wrong, and a skipped
listening or speaking exercise counts in neither) and the streak. A lesson that takes more than a
second to start says "Getting your lesson…" on the path while it is put together. The lesson, review or story
that first takes the day to the goal says so: "Goal reached: 20 of 20 XP.", with "3 days in a
row." from the second day of a streak, and the lesson that earns a streak freeze says "Freeze
earned – a missed day won't break your streak." A lesson that masters its skill shows the Mastered badge
with "Skill mastered: Asking the way." and what you can now do ("You can now ask for directions
and understand them."); the lesson that finishes a unit's last skill says "Unit 4 complete:
Around town" and, when the unit has a written story, offers **Read the story** as its main button.
A lesson with every answer right says "12 of 12 correct – perfect!", and one with no wrong
answer shows the 5 XP it earned for that under its XP: "+5 perfect bonus". Under the moments,
**Words you learned** lists the words the lesson taught ("la veste: jacket") and **Words to watch**
the ones you got wrong, each once, with **Practise these now (about 1 min)**, a short session of
both directions of each, offline, that counts as a review and ends with "Practice complete".
When the skill's next lesson would master it if you got everything right, the lesson end says so:
"1 more lesson to master Greetings."; when that is not certain, it says nothing. The
lesson end's bar has **Next lesson** (focused, so Enter starts it: the path's next step, the skill's
page first for a new skill, a finished unit's story first) and **Back to my path** (Esc). Reviews
end the same way ("Review complete"). There is no limit on lessons.

**Reviews.** **Review** takes up to 20 due cards. With nothing due it says when the next review
is ("Nothing to review. Next review: tomorrow at 09:00."), or, before your first lesson, "Nothing
to review yet. Finish a lesson to start your reviews."

**Stats.** The streak and freezes, the last 30 days, this week's XP and your best earlier week,
words known (vocabulary you have practised and would recall now with at least 90% likelihood; a
word skipped by the placement test counts once a lesson or review has asked it), the share of reviews
recalled in the last 30 days, your level from the placement test, under "What you can do" the
can-do line of every skill you have practised, mastered or tested out ("I can say hello and
goodbye and ask how someone is."), and every skill's state. Before
your first lesson: "Finish a lesson to see your stats."

**Settings.** *Learning*: the daily goal, how accents are graded (an accent slip is almost right,
wrong, or ignored), typing or word bank, exercises per lesson, new words per lesson and the target
recall (80% to 95%). **Remind me each day at** (off by default, 19:00) sends one desktop notification
at that time when today's goal is not met yet ("A few minutes of French today? You're at 12 of 20
XP."), at most once a day and never about your streak; Parley reminds you only while it is open or
minimised. *AI*: your publik account and the three providers (see *AI* below). *Data*: **Export a backup** writes one JSON file (`parley.backup/1`, laid out
in `docs/modules/04-app-shell-and-offline-course.md`), offered as `parley-backup-` and today's date
in your Documents folder, with your settings and progress, never a
key, a cache or a pack; **Restore a backup** replaces all your progress on this computer with a
backup's, after a warning; **Clear caches**; and **Delete everything**, once you type `delete`,
which starts Parley afresh: your progress, settings, packs, AI answers and the publik API status
are deleted. Delete everything and Restore are all or nothing: if another program has your
progress file open, nothing is deleted or replaced, and Parley says so under the button you
pressed: "Parley could not delete your progress because another program is using it. Close it and
try again." (or "Parley could not replace your progress …" for a restore). Two things stay,
because they are not in the data folder: publik API's credential for
this computer (it holds this computer's publik balance; **Disconnect** in Settings > AI forgets its
key) and your own key in the operating system's keychain (**Remove my key** deletes it). *About*: the version, the folder your data is in, and the credits:
example sentences from Tatoeba (CC BY 2.0 FR), word forms from Wiktionary (CC BY-SA 4.0).

**Moving around.** Reviews, Stats and Settings have **Back to my path** at the top and at the
foot, and Esc on them returns to the path. The mouse's back and forward buttons, and Alt+Left and
Alt+Right, move through the screens you have visited, in order, as a browser does: opening a
screen from the path drops whatever was ahead, and Parley is never left or reloaded. Switching
between Settings' parts is not a step of its own. In a lesson or a story, and during the first
steps and the placement test, back and forward do nothing; a lesson is left through Esc and "Quit
this lesson?" ("Quit this review?" in a review), a story through its own buttons. Quitting keeps
the answers already checked and their XP, 1 for each correct, almost or typo answer, and the path
says so: "Lesson paused: +3 XP for 3 correct answers." The day gets the XP, but a lesson quit part
way is not finished, so it counts for neither the streak nor the skill's lessons. Esc in a dialog closes it (Cancel, Keep going, Not
now), and nothing leaves a screen while a dialog is open. In a text box, Alt+Left and Alt+Right
stay with the text.

**AI.** **Set up AI** opens *Set up AI features*: what Parley sends through publik's servers
(only what the AI feature you use needs; your progress, reviews and other recordings stay on this
computer), publik's own disclosure word for word, "Everything else in Parley works without AI.",
and three equal choices. **Continue with publik API** sets this computer up with publik API (a key
made for this install, no key to paste) and shows the first-run card: the balance line ("$0.00 ·
link this computer for $0.05 of free use"), what a use costs, and **Sign in with publik**, which
opens publik's page in your browser to link this computer, with the line on counting your use
under it (once linked, **Add a plan or pack**). If you signed in with publik on the first screen,
**Continue with publik API** uses that same setup and asks publik for nothing new.
**Use my own key** and **Use a local model** open Settings > AI. **Not now** closes the dialog and
sends nothing. If publik API cannot set this computer up, the dialog says why ("publik API is
unreachable right now. Use your own key for now.") and the other two choices stay.

*Settings > AI* starts with your publik account. Not signed in: "Not signed in." and **Sign in
with publik**, which opens the same sign-in as the first screen in a dialog (with **Not now**,
which closes it and stops the checks, in place of **Use Parley without signing in**). Signed in:
"Signed in with publik." and the switch **Count my use for publik**, on by default ("Tells publik
when you open Parley and every 30 minutes while you use it. No computer name is sent."); turned
off, nothing more is counted from the next time on. Counting also stays off when the environment
variable `DO_NOT_TRACK` is set (to anything but empty, `0` or `false`), when `PUBLIK_TELEMETRY` is
`0`, `false` or `off`, or when publik's shared `consent.json` says `"usage": false`. Signing in
does not choose publik API for AI; **Disconnect** (below) signs this computer out.

Then it always shows **publik API**, **Your own key** and **Local model**, in that order,
with "In use" on the chosen one. publik API: the balance line, **Add a plan or pack** once this
computer is linked (until then **Sign in with publik** is in the account part above), **Use
publik API** when another provider is chosen, and **Disconnect** (forgets this computer's key) or
**Reconnect**. Your own key: **Base URL** (any OpenAI-compatible API,
starting with `https://` or `http://`), **Key** (kept in the operating system's keychain and never
shown again), **Chat model**, and optional transcription and speech models and voice; **Save my
key** chooses it, **Remove my key** deletes it from the keychain. Local model: **Server address**
(`http://localhost:11434/v1`, Ollama's, by default; it must be on this computer), **Find models**
lists the chat models it offers, largest first with their sizes ("llama3.1:8b 4.7 GB"), and **Use
this model** chooses one (without a choice, the largest is used). **Check connection** makes one
tiny call to the chosen provider and says "Connected. This check cost $0.000017." (on publik API,
with what it cost) or "Connected."; a problem shows one message and one way out: with no publik
balance left, the message and one link (**Sign in with publik** until this computer is linked,
then **Add a plan or pack**) "or use your own key or a local model in Settings"; a disconnected
publik API, **Reconnect**; a busy provider or an answer that could not be used, **Try again**.
AI requests go only to the provider you chose, and publik API calls are never repeated by
themselves, so nothing is paid for twice. Apart from AI requests, Parley contacts publik only after
you press **Sign in with publik**, and, while you are signed in and counting is on, to count your
use (`app_opened` when Parley opens, `active_session` every 30 minutes).

**Fresh lessons.** With a provider chosen and **Fresh lessons** on (Settings > AI), **Continue**
shows "Writing a fresh lesson…" while the lesson is written for your skill and the words you
know; after 5 seconds **Use the course pack instead** starts the offline lesson at once (a fresh
lesson that arrives later is not shown). Each exercise is checked before you
see it: it practises the planned word, uses only words the course has taught (or their forms),
is in the right language, has answers that fit, repeats no other exercise and keeps to the level's
length (8 words at A1, 12 at A2). An exercise that fails is replaced by the course pack's; if more
than half fail, the lesson comes from the course pack with "A fresh lesson was not available, so
this one comes from the course pack." Offline, the lesson says "You're offline, so this lesson
comes from the course pack."; with no publik balance left it comes from the course pack with the
balance message and its one link. The same lesson is never paid for twice: a fresh lesson is kept
in `cache/ai.sqlite3`. With **Prepare the next lesson** on, finishing a lesson writes the skill's
next one in the background, so it is ready at once (never while the balance is empty). Settings >
AI > Local model shows how a local model is doing: "Local model: 75% of AI exercises passed
Parley's checks (last 3 lessons)."

**Stories.** Each unit of a course that ships written stories has a line under its heading about
the course's recurring people and place ("Camille runs a small café in Lyon. Today a new customer
comes in."), and ends with **Read a story**, open once the unit's last skill is practised, mastered
or tested out ("Practise the last skill of this unit first."). A written story needs no AI and no
connection: three short paragraphs at A1 (four at A2) in the words the course has taught so far,
plus a few new ones. Every word is a button: click it, or move to it with the arrow keys and press
Enter, to see its English ("petit: small, little"; "a (avoir): to have" when the word is a form of
another; "Camille: a name"); Esc closes it. **Show in English** under each paragraph shows the
paragraph's English. A story no native speaker has checked yet says "Beta: This story has not been
checked by a native speaker yet." Then come three questions in English (four at A2); each answer
shows "Correct" or the right option, and **Finish** gives 10 XP plus 2 per right answer. Stories
never change your reviews. With **Stories** on in Settings > AI, the unit also offers **Fresh story
(AI)**, a new story written for your words; an unusable one shows "The AI answer could not be
used." with **Try again**, and with no provider set up it opens the short "Uses AI" panel first
(below). A course without written stories offers only the AI story, as **Read a story**, marked
"AI" while AI is not set up.

**Answer checks.** With a provider set up, a free translation that matches no accepted answer,
accent slip or typo is sent to the AI judge, and the result sheet says "Checking…" for a few
seconds: then Correct, Almost or Wrong with a short reason, "Correct answer: …" with your answer
corrected, and after Wrong "Also correct: …" with the course's own answer. A correct answer is
remembered: the same answer to the same sentence is accepted offline from then on, whichever
provider judged it. Without a provider the sheet says "Not checked", shows the course's first
accepted answer ("A correct answer: …") whatever the reason, and offers **Check with AI** and **I
was right**, with **Continue** in the bar below. While AI is not set up, **Check with AI** carries a
small "AI" mark and opens a short panel, **Uses AI**: "Checking an answer uses AI: about $0.0002
with publik API, free with a local model.", with **Set it up** and **Details** (both open the full
AI setup dialog, whose **Continue** then checks the answer) and **Not now** (the answer stays as it
is, nothing is sent and nothing is remembered, so no panel opens by itself later). The AI story
("A fresh story uses AI: about $0.01 …"), **Natural voice** ("Natural voices use AI: about $0.0005
a sentence with publik API.") and a speaking check ("Checking your speaking uses AI: about $0.0005
a try …") open the same panel first. When the check cannot be made, "Not checked" says
why, as the AI banner does: offline, "You're offline, so Parley can't check free answers."; with no publik balance
left, the message, its one link and "or use your own key or a local model in Settings", and no
more answers are sent to the judge by themselves in that lesson (**Check with AI** still asks once);
a disconnected publik API, **Reconnect**; a slow
or busy provider ("publik API did not answer in time.") or an answer that could not be used ("The
AI answer could not be used."), **Try again**. **I was right** always works.

**Explain.** After an answer that was almost right or wrong (not after a typo, and never on match
the pairs), **Explain** shows "Explaining…", then up to 80 words of plain English about the mistake
and often "Tip: …". It sends the exercise, the expected answer, your answer, the verdict with its
error tags, the level and the skill's grammar note, nothing else. Asking again shows the same
explanation at no cost. Offline it says "Explanations need a connection or a local model." and
shows the course's own explanation under it. Without AI set up, **Explain** needs no AI at all: it
shows "A correct answer: …", the word and its meaning ("la carne: meat"), the skill's grammar note
under "From Food and drink", and the line "More detailed explanations: set up AI (optional)",
which opens the AI setup only if you press it.

**Course packs.** *Settings > Data > Course packs* says what a course pack is: "A course pack shares
the lessons and stories AI wrote for this course. The course itself is built into Parley and works
offline without one." **Export a course pack** saves the AI lessons
and stories of your active course as `parley-course-<lang>.json` ("Exported 3 lessons and 1
stories."; with none yet it says so: "Exported 0 lessons and 0 stories: this course has no AI
lessons or stories yet, so the file is empty. The course itself is built into Parley and needs no
pack."); **Import a course pack** reads one, for instance from a friend, and checks every
exercise and story as if an AI had just written it: "Imported 3 lessons and 1 stories; 2 exercises
were dropped because they did not pass Parley's checks." Imported lessons are the next ones each
skill plays, and imported stories need no provider. A pack for another language ("This course pack
is for French; your active course is Spanish."), a file that is not a pack ("This is not a Parley
course pack.") or one over 5 MB ("This course pack is larger than 5 MB.") is refused and nothing
changes. Course content is CC BY-SA 4.0, and a pack says so.

**Listening.** A sentence in the course language has **Play** ("Play the sentence") and **Slow**
("Play it slowly") beside it: the prompt of a pick-the-meaning or translate-into-English exercise,
and on the result sheet the correct answer of a translation into the course language, a gap
filled, or a listening exercise. While it plays, **Stop** takes their place. With **Play prompts
aloud** on (the default), a prompt plays once when its exercise appears and the correct answer
once when the result sheet does. A lesson has up to two **Type what you hear** exercises while a
voice is available for the course language: the sentence is heard, not shown, and you type it
(accents and typos are graded as in any typed answer: "buenos dias" for "Buenos días." is almost).
**Can't listen now** skips this and every later listening exercise of the lesson with no grade, and
lessons have none for the next hour.

The voice is your computer's own by default, free and offline. Without a voice for the language
(no system voice for it, and no natural voice set up), lessons stay quiet: there is no **Play**,
**Slow** or **Play the voice**, nothing plays by itself, and the path shows one note, "No French
voice yet, so listening exercises are off.", with **How to add a voice** (Settings > Audio) and
**Don't show again** (for that language); it goes by itself once a voice is there. With a voice, a
prompt that fails to play by itself shows nothing; a press of **Play** that fails says how to add
a voice: "No Spanish voice is installed. On Windows, open Settings > Time & language > Speech and
add a voice." (on macOS, System Settings > Accessibility > Spoken Content > System voice > Manage
Voices; on Linux, install Speech Dispatcher and a voice, or turn on natural voices). *Settings > Audio*: **System voice** or **Natural voice** (choosing natural voices before
AI is set up opens the short "Uses AI" panel, then the AI setup dialog; **Not now** keeps the
system voice), the voice of each
language ("No voice installed" and the help above when there is none), **Slow speed** (0.5 to 1.0
in steps of 0.05; 0.75 by default), **Play prompts aloud**, **Answer sounds** (on by default: a
quiet tick for a right answer, a soft low tone for a wrong one, nothing for one left unchecked, a
short chime at the end of a lesson, review, practice or story and a brighter one when it reached
the daily goal or mastered a skill; made by Parley itself, so they need no voice), and **Clear audio cache** ("Removed 12
files."). A natural voice comes from the chosen provider: publik API (`tts-1`, voice `alloy`, from
`content/voices.toml`), or your own key when a speech model is set (Settings > AI). Each sentence
is fetched once, checked (audio of a plausible length for its words) and kept as a file, so it is
never paid for twice and plays offline later; the next exercise's sentence is fetched while you
answer, and reaching that exercise (or pressing **Play** again) before the sentence has arrived
waits for it rather than paying for it a second time. Settings > Audio shows "Natural voices cost
about $0.00054 a sentence (measured).", the average of what your sentences were charged ($0.00054,
the measured charge of one sentence, until your own are recorded), and each sentence's charge is
added to the lesson's cost. When a natural voice cannot be used (offline, a slow provider, audio
that fails the check), the system voice reads the sentence with "Natural voice unavailable, using
the system voice."; with no publik balance left, the balance message shows once and the system
voice reads every sentence, without asking publik API again, until there is a balance. With no
speaker or headphones connected, **Play** says "Parley could not play the sound. Check that a
speaker or headphones are connected."

**Speaking.** A lesson has up to two **Say this** exercises (short phrases of up to 8 words)
while speaking is possible: a microphone, **Speaking exercises** on, and a way to check them, your
AI provider (publik API, or your own key with a transcription model) or a downloaded local model.
The exercise shows the sentence, its English, and **Play** and **Slow**. Hold **Hold to talk**
("Hold to talk, or hold Space"), or hold Space, and say the sentence: the button reads
**Recording…** and the microphone level shows under it; letting go stops the take, and so does
its limit of 15 seconds. Then "Your take: 2.4 s" and **Replay my take**; holding again records a
new take. With no AI set up you can check a take by ear, with nothing sent anywhere: "Or check it
yourself: play the voice and your take, then say how it went." with **Play the voice**, **I said
it right** (the exercise counts as right, "You checked it by ear.") and **Try again**. **Check** sends the take to be transcribed (16 kHz mono, the silence around it trimmed;
the expected sentence is never sent, so what you said is heard as you said it) and scores it on
your computer: "Parley heard: yo es estudiante", then each word of the sentence, "yo: right" (✓),
"soy: heard es" (≠) or "un: missed" (✗), each in its own colour, "Also heard: señor" for extra
words, and "Score 67% (pass mark 80%)". A digit counts as its number ("tengo 3 gatos" for "tengo
tres gatos" is right), and accents, hyphens and case are forgiven ("est ce que" for "Est-ce que").
The result sheet shows the verdict: passed is correct, half the words or more is almost, fewer is
wrong, and the first checked take of an exercise rates its card as a typed answer would. **Try
again** records and checks a new take as practice; it rates nothing. **Play the voice** plays the
sentence. **Can't speak now** skips this and every later speaking exercise of the lesson with no
grade, and lessons have none for the next hour; a lesson opened with speaking off or without a
microphone skips them too.

When a take cannot be checked: "We didn't hear anything. Try again a little closer to the
microphone." (silence, or no words heard); "No microphone was found. Connect one, or choose Can't
speak now."; "Parley can't use the microphone. Open Settings > Privacy & security > Microphone and
allow desktop apps to use it." on Windows (System Settings > Privacy & Security > Microphone on
macOS); with no publik balance left, "Can't check speaking right now." with the balance message,
its one link, **Use the local model** when it is downloaded, and **Can't speak now**; offline, the
local model checks the take when it is downloaded ("You're offline, so the local model checked
this."), and otherwise "Speaking checks need a connection or the local model.". Before AI is set up,
**Check** opens the short "Uses AI" panel, then the AI setup dialog, and checks again after its
**Continue**.

*Settings > Speaking*: **Speaking exercises**; **Check my speaking with** **AI provider** or
**Local model**; the local models with their sizes (tiny 77.7 MB, base 148.0 MB, small 487.6 MB),
**Download (148.0 MB)** or "Downloaded", "Downloading base: 40%" while one downloads, and **Use
base** to choose one (base by default); **Pass mark** (50% to 100% in steps of 5; 80% by
default); **Keep my recordings** ("Recordings stay on this computer."); and "Speaking checks cost
about $0.00054 a take (measured).", the average of what your takes were charged ($0.00054, the
measured charge of one take, until your own are recorded); each take's charge is added to the
lesson's cost. A model is downloaded only when you ask, and kept only once its size and SHA-256
match `models/registry.toml` ("The download was damaged. Try again." otherwise). A build without
local Whisper (the default build; see `README.md` for the `local-whisper` feature) says "Local
speech checks are not available in this build." and offers no model list, and choosing the local
model there is never quietly replaced by a provider that costs money.

**Your data.** Everything is in the app data folder (`org.parley.app` under `AppData\Roaming` on
Windows, under `~/.local/share` on Linux): `parley.sqlite3` (your progress), `settings.json`,
once downloaded, `packs/`, and, once AI is used, `cache/ai.sqlite3` (AI answers, so the same
question is never paid for twice; **Clear caches** removes it), `cache/audio/` (natural-voice
sentences; **Clear audio cache** and **Clear caches** remove them), `cache/recordings/` (your
takes, removed when the lesson ends, when Parley quits and at the next launch unless **Keep my
recordings** is on), `models/whisper/` (the local speech models you downloaded; **Delete
everything** removes them with the rest) and `publik-status.json` (the
publik API balance and status, never a key). publik API's own key for this computer is in publik's
credential file (`%LOCALAPPDATA%\publik\apps\parley.json` on Windows,
`~/.config/publik/apps/parley.json` on Linux), and your own key in the operating system's
keychain. A settings file that cannot be read gives the default settings and
says so once. A data file that cannot be opened shows "Parley could not open its data file." with
**Restore a backup** and **Show details**.

### The command line

Every command prints one JSON object on standard output and exits 0 on success, 1 on a content
error (the JSON report is still printed) or 2 on a usage error, which prints one line on standard
error, such as `error: --out is required. Run parley --help.` or
`error: content/es/syllabus.yaml not found`. In the examples `parley` stands for
`cargo run -q -p parley-cli --`.

One command is for the maintainer only and prints plain lines instead of JSON: `parley publik
proof` (also `scripts/publik-proof`) makes one real publik API connection check, which costs a
fraction of a cent, and prints the reply, the charge, every `x-publik-*` header and the model ids
publik API lists, never the key. Without `PUBLIK_PROOF=1` in the environment it sends nothing:

```
parley publik proof
This makes one real publik API call. Run it with PUBLIK_PROOF=1.
```

and exits 1. A built desktop app started with `PUBLIK_SELF_TEST=1` sets itself up with publik API
(that is a real request), prints one line, `publik self-test: ok parley 0.1.0 (install 5f0c8a52)`
or `publik self-test: failed: <why>`, and exits without opening a window.

### The course files

The course is open data under `content/`, licensed CC BY-SA 4.0 (`content/LICENSE`). Each
language (`es`, `fr`, `de`) has a folder with:

- `syllabus.yaml`: units, skills, the lemmas each skill teaches and its example sentences with
  English translations. `docs/modules/01-content-model-and-syllabus.md` shows a complete one.
- `ids.lock`: every item id ever published, `active` or `retired`, with the syllabus version it
  was first seen in. An id is never renumbered or reused, so a learner's progress survives
  every edit of the syllabus.
- `forms.tsv`: inflected form to lemma (`buenas` to `bueno`, `noches` to `noche`), derived from
  Wiktionary.
- `numbers.yaml`: the words for 0 to 100.
- `exclude.txt`: lemmas never taught or shown, one per line.
- `form-cards-skip.txt`: verbs that get no form card before they are first asked (verbs met the
  other way round, "me gusta", "freut mich", and weather verbs), one lemma per line.
- `sentences-exclude.txt`: course-pack sentences a lesson never uses (odd, misleading or
  unsuitable), one per line as written; case and punctuation do not matter, accents do. The
  published pack cannot change, so they are left out when a lesson takes its sentences. French
  lessons also leave out every pack sentence with a word that is only ever the passé simple or the
  imperfect subjunctive in `forms.tsv` (*fut*, *alla*, *prit*), tenses of written narrative.
- `checklist.yaml`: the grammar points (`a1.g.present_regular`) and communicative functions
  (`a1.f.greet`) of A1 and A2, in the project's own words, each with the skills that teach it.
- `review.yaml`: every unit, `unreviewed` or `reviewed` by a native speaker, with the day the
  status was last set; no names.

`content/scenarios/` holds the role-play scenarios (`cafe.yaml`, `shop.yaml`, …): the roles, the
goals, a turn cap and, per language, the setting, the partner's opening line and the skills it
builds on. `content/packs.lock.toml` pins the published sentence packs (URL, SHA-256, size) per
language.

Units still marked `unreviewed` ship as a labelled beta: they are on the path like any other,
and the release notes say the course awaits native-speaker review.

### Checking a syllabus: `parley content validate`

```
parley content validate content
```

checks every `content/<lang>/syllabus.yaml` (es, fr, de, in that order) with the files beside
it, and prints every error and warning on its own line, then `ok` when there is no error:

```
ok
```

A single file works too, and `--json` gives the report as one object:

```
parley content validate content/es/syllabus.yaml --json
{"ok":true,"errors":[],"warnings":[]}
```

The forms table is `--forms <forms.tsv>` if given, else `forms.tsv` beside the syllabus, else
empty. The rules, in the order they are reported: the file is YAML and matches the schema
(`content/es/syllabus.yaml: /version: expected an integer`); `lang` matches the folder; ids look
like `es.a1.u01.s01` and are unique; units never go from A2 back to A1; `requires` names earlier
skills; `can_do` reads "I can ... ."; a grammar note has at most 120 words; a skill has 3 to 20
lemmas and 4 to 15 examples; nouns have a gender; every word of every example is a function word,
a name, a number or a form of a lemma this or an earlier skill teaches; every example uses one of
its skill's lemmas; no sentence repeats another; every example has an English translation; no
lemma is on the exclude list; text is Unicode NFC; example ids are unique; the id lock agrees
with the syllabus; and, in a course folder (one with `review.yaml` beside the syllabus), every
single-word lemma has its frequency rank (`es.a1.u01.s01: gato needs a rank`). A lemma taught
twice is a warning, not an error, and so is an A1 lemma ranked above 3,000
(`warning: mesa has rank 3500; check that it belongs at A1`). For example, the example
syllabus in `tests/fixtures/syllabus/valid-es.yaml` checked against a forms table that holds only
its header line:

```
parley content validate tests/fixtures/syllabus/valid-es.yaml --forms empty.tsv
es.a1.u01.s01: example 2 uses "Buenos", which no earlier skill teaches
es.a1.u01.s01: example 2 uses "días", which no earlier skill teaches
es.a1.u01.s01: example 3 uses "Buenas", which no earlier skill teaches
es.a1.u01.s01: example 3 uses "noches", which no earlier skill teaches
es.a1.u01.s01: example 2 uses none of this skill's lemmas
es.a1.u01.s01: example 3 uses none of this skill's lemmas
```

and the exit code is 1.

A directory is checked one language at a time: the syllabus, then its `checklist.yaml` (every
entry once, every skill it names existing at the entry's level) and its `review.yaml` (every
unit of the syllabus exactly once), then every scenario in `<dir>/scenarios/`, in the order of
their file names. For example, a fixture course whose checklist repeats an entry, names a skill
that does not exist and maps an A1 entry to an A2 skill:

```
parley content validate tests/fixtures/course05/bad-CL
tests/fixtures/course05/bad-CL/es/checklist.yaml: duplicate entry a1.f.greet
tests/fixtures/course05/bad-CL/es/checklist.yaml: a1.g.ser_present: skill es.a1.u03.s01 does not exist
tests/fixtures/course05/bad-CL/es/checklist.yaml: a1.f.directions: skill es.a2.u01.s01 is A2, but the entry is A1
```

A review file says `unit es.a1.u01 is listed twice`, `unit es.a1.u05 is not in the syllabus` or
`unit es.a2.u01 is missing` in the same way.

### Recording item ids: `parley content lock`

Every lemma gives a vocabulary item (`es.a1.u01.s01#l:día`, shown as `el día`) and every
example a phrase or pattern item (`es.a1.u01.s01#e:2`). After adding or removing any of them:

```
parley content lock --lang es
{"added":["es.a1.u01.s01#e:1","es.a1.u01.s01#e:2","es.a1.u01.s01#e:3","es.a1.u01.s01#e:4","es.a1.u01.s01#l:adiós","es.a1.u01.s01#l:bueno","es.a1.u01.s01#l:día","es.a1.u01.s01#l:gracias","es.a1.u01.s01#l:hola","es.a1.u01.s01#l:noche","es.a1.u01.s01#l:tal"],"retired":[]}
```

rewrites `content/es/ids.lock` (`--content <dir>` names another content directory). Ids that
left the syllabus are retired, never deleted; an example id that was retired cannot come back
(`es.a1.u01.s01#e:2 was retired; give the example a new id`), and until the lock is run the
validator says what to do (`es.a1.u01.s01#e:5 is not in ids.lock; run parley content lock
--lang es`). The command refuses a syllabus with any other error and prints the validate report
instead.

### Building a forms table: `parley forms extract`

A forms table comes from a wiktextract extract of Wiktionary (one JSON object per line,
downloaded into `data-cache/`, never committed):

```
parley forms extract --lang es --wiktextract tests/fixtures/forms-mini.jsonl --syllabus tests/fixtures/syllabus/valid-es.yaml --date 2026-10-01 --out forms.tsv
{"lemmas":4,"rows":9,"missing":["adiós","tal","gracias"]}
```

(This run used the small extract under `tests/fixtures/`; for the course the command is
`parley forms extract --lang es --wiktextract data-cache/es.jsonl --syllabus content/es/syllabus.yaml --out content/es/forms.tsv`
with a real extract.) `lemmas` counts the syllabus lemmas the extract has an entry for, `missing` lists the others.
`--lemma <lemma>` (repeatable) extracts the given lemmas instead; `--date <YYYY-MM-DD>` sets the
date in the table's header line, which also carries the extract's SHA-256. The inflection
table's own labels that real extracts list among the forms (`irregular`, `es-conj`, `7 strong`,
or the `haben` of a German verb table) are left out:

```
# source: forms-mini.jsonl; sha256: bdd2092585e56451edb8e59e844bfca7a0659c3cc5cf51c3716430dea3b33919; date: 2026-10-01
buena	bueno	adj		feminine singular
buenas	bueno	adj		feminine plural
bueno	bueno	adj		canonical
```

### Building a sentence pack: `parley pack build` and `parley pack info`

A sentence pack is one SQLite file of real sentences with English translations and authors,
built from Tatoeba's per-language exports (`spa_sentences_detailed.tsv`,
`eng_sentences_detailed.tsv` and `spa-eng_links.tsv`, decompressed into one directory) and the
same wiktextract extract:

```
parley pack build --lang es --tatoeba-dir data-cache/tatoeba --wiktextract data-cache/es.jsonl --syllabus content/es/syllabus.yaml --built-at 2026-10-01 --out es-2026-10-01.sqlite3
{"lang":"es","kept":22,"dropped":{"no_translation":5,"too_short":1,"too_long":3,"excluded_lemma":2,"unknown_word":5,"duplicate":2}}
```

A sentence is kept when it has an English translation, has 3 to 12 words and at most 120
characters, uses no excluded lemma, uses only words the syllabus or the forms table knows, and
is not a repeat; the report counts each reason. `--built-at` defaults to today. The pack also
carries a frequency rank per lemma and a content hash that does not depend on the build date:

```
parley pack info es-2026-10-01.sqlite3
{"schema":"parley.pack/1","lang":"es","built_at":"2026-10-01","tool_version":"0.1.0","licence":"CC BY 2.0 FR","sentences":22,"translations":22,"forms":84,"ranked_lemmas":24,"bytes":40960,"sha256":"9a70fcbacdf93d720b30426889fed2fcc6e08a856b7e1efed12388474d642f18","content_sha256":"3432d02523e78633e0734da96581de249dd44dc6f63e6997071226d15838ce4e","source_sha256":{"eng_sentences_detailed.tsv":"a40da67ec84151c7159414cbc30282bfd1a3d4e5aa1a221da63484c69c6c3476","exclude.txt":"6f1eae4edd46053462f81e0e46c2fb74674efb6af63c7b4836ea4ad1b58d27b1","forms-mini.jsonl":"bdd2092585e56451edb8e59e844bfca7a0659c3cc5cf51c3716430dea3b33919","spa-eng_links.tsv":"9616d127644056171c47ac37a3ad1df19a065a73f35076d9400a2712b49e7152","spa_sentences_detailed.tsv":"3be194b5d65d2818cd4c54f9a9050a424c155dcd589bd908314f8a82bfd1393e","valid-es.yaml":"b7cee1a6f0b0fce23d4b18c580078e5cc8a8f9629fb5c93a19ee56f09d8d2f03"}}
```

(This run used the small test inputs under `tests/fixtures/`; a real export gives thousands of
sentences.) The app downloads a published pack from the URL in `content/packs.lock.toml` and
refuses one whose SHA-256 differs with "The download was damaged. Try again."

### Checking scenarios: `parley content scenarios`

```
parley content scenarios tests/fixtures/scenarios/bad-SC06.yaml --content tests/fixtures/scenarios/content
{"ok":false,"errors":["bad-SC06: es: opening uses \"pongo\", which the listed skills do not teach","bad-SC06: es: opening uses \"Café\", which the listed skills do not teach"],"warnings":[]}
```

checks one scenario, or every `*.yaml` of a folder, against the syllabi of the `--content`
folder (default `content`) and exits 1 on any error. The rules, in order: the file is YAML and
matches `schemas/scenario.schema.json`; its `id` is its file name; it has 3 to 6 goals and a
turn cap of 6 to 20; every skill it lists for a language exists in that language's syllabus;
and every word of the opening is a function word, a name, a number or a form of a lemma of a
skill up to the latest listed one, so a learner who has done those skills can read it. Here
`pongo` and `café` are taught only by later skills. A valid scenario gives
`{"ok":true,"errors":[],"warnings":[]}`.

### Checking written stories

`parley content validate content` also checks each language's `stories.yaml`, when there is one
beside the syllabus (format in `schemas/stories.schema.json` and
`docs/modules/19-offline-stories-and-characters.md`): one story per unit, the course's cast among
the syllabus's `names`, three paragraphs of 40 to 90 words for A1 units 1 and 2, 80 to 120 for the
other A1 units and 120 to 180 in four paragraphs at A2, and three questions (four at A2) whose
options differ. Every word must be a function word with an English gloss in the file's `glosses`,
a name, a number, a form of a lemma of the unit's skills or earlier ones, or one of the story's
new words (at most 4 at A1, 6 at A2), each glossed and not on `exclude.txt`. A story with a word
no skill has taught yet gives, for instance:

```
es.a1.u01: "perro" is not taught by this unit and is not a new word
```

The English fields must read as English, the paragraphs as the course language, and a banner has
at most 30 words.

### A course report: `parley content report`

```
parley content report --lang es --content tests/fixtures/course05/course --pack es-2026-11-05.sqlite3 --json
{"lang":"es","units":{"A1":2,"A2":1},"skills":4,"skills_per_unit":{"min":1,"max":2},"lemmas":{"A1":18,"A2":5},"examples":16,"attested_share":0.5625,"a1_rank_le_2000_share":0.8235,"checklist_uncovered":["a1.g.plural_nouns","a2.f.directions"],"unreviewed_units":["es.a1.u02","es.a2.u01"],"stories":0,"unreviewed_stories":[]}
```

(The pack is the small one of the previous section, built with `--built-at 2026-11-05`.) It
counts the units per level, the skills, the smallest and largest unit, the distinct lemmas of A1
and those A2 adds, and the examples; `attested_share` is the share of examples that are, word
for word, sentences of the pack, and `a1_rank_le_2000_share` the share of single-word A1 lemmas
among the pack's 2,000 most frequent. Both are null without `--pack`. `checklist_uncovered`
lists the checklist entries no skill teaches yet, and `unreviewed_units` the units awaiting
native-speaker review; `stories` counts the written stories of `stories.yaml` (0 without one) and
`unreviewed_stories` lists the units whose story still shows as Beta. A course with errors gives the validate report instead, with exit code 1.

### Frequency ranks: `parley freq check`

A lemma's `rank` is its rank in the pack's frequency table. `freq check` compares them:

```
parley freq check --lang es --pack es-2026-11-05.sqlite3 --content tests/fixtures/course05/course
{"lang":"es","lemmas":23,"differs":[{"skill":"es.a1.u01.s02","lemma":"casa","rank":9,"pack_rank":7},{"skill":"es.a2.u01.s01","lemma":"amigo","rank":30,"pack_rank":9}],"missing":[{"skill":"es.a1.u01.s01","lemma":"adiós"},{"skill":"es.a1.u01.s02","lemma":"perro"},{"skill":"es.a1.u02.s01","lemma":"leche"}]}
```

`lemmas` counts the single-word lemmas checked (a lemma with a space has no rank), `differs`
those whose rank is not the pack's, and `missing` those the pack never ranks: such a word cannot
be taught, so the author picks another or a multi-word lemma. The exit code is 1 until both
lists are empty; the command reports, and the author edits the ranks.

### Installing a pack for development: `parley pack install`

The app downloads a pack from the release URL in `content/packs.lock.toml` and checks its
SHA-256. When that URL answers 404 or 410 (the release asset is missing), **Download** says
"No course pack is published for Spanish yet. Parley works without it, with fewer example
sentences."; any other failed answer says "The course pack could not be downloaded. Try again
later." (offline: "You're offline. Parley works without the pack, with fewer example
sentences."). A pack built with `parley pack build` and pinned in `content/packs.lock.toml` can be
installed by hand instead:

1. Start the course in the app (choose the language in onboarding), then close the app.
2. Install the pack into the app data folder:

```
parley pack install data-cache/packs/es-2026-11-05.sqlite3 --data-dir <app data folder>
{"lang":"es","version":"2026-11-05","path":"packs/es-2026-11-05.sqlite3"}
```

The app data folder is `%APPDATA%\org.parley.app` on Windows (`AppData\Roaming\org.parley.app`
in your user folder), `~/Library/Application Support/org.parley.app` on macOS and
`~/.local/share/org.parley.app` on Linux; Settings > About shows it too.

The file must be exactly the one the lock pins for its language (`--lock <file>` names another
lock), else `error: This pack does not match packs.lock.toml.` and nothing is written; without a
started course, `error: Start the Spanish course in Parley first.` The pack is installed the way
a download is: written beside its place, then moved into it, with the course's previous pack
removed. The next launch shows the pack as installed, and lessons take example sentences from
it.

### Reviews and the scheduler: `parley srs replay`

Every item becomes two cards: a receptive one (you see Spanish and recognise it) and a
productive one (you produce it). A card is scheduled by FSRS (the `fsrs` crate's default FSRS-6
parameters, no fuzz): its stability is the number of days after which you would recall it 90%
of the time, its difficulty runs from 1 to 10, and the next review is due after the rounded
interval at your desired retention (0.80 to 0.95, default 0.90; at 0.90 the interval is the
stability), at least 1 day and at most 365. A graded answer becomes a rating: "I was right" is
Good (3); wrong is Again (1); almost (an accent, a typo, an article) is Hard (2); correct with a
hint is Hard; correct without a hint in a pick-the-meaning or match-the-pairs exercise within
2.5 seconds is Easy (4); any other correct answer is Good. Again on a card you knew is a lapse.

Every review is appended to the review log in your data file and never changed, and every card
is exactly what replaying its log gives. `parley srs replay` shows it for a log file. This one,
`review-log.json`, holds four reviews of `hola` on two days:

```
{"schema": "parley.review-log/1", "entries": [
  {"item_id": "es.a1.u01.s01#l:hola", "facet": "receptive", "reviewed_at": 1793610000000, "rating": 3,
   "exercise_type": "pick_meaning", "verdict": "correct", "response_ms": 3100, "session_id": "lesson-1"},
  {"item_id": "es.a1.u01.s01#l:hola", "facet": "productive", "reviewed_at": 1793610060000, "rating": 2,
   "exercise_type": "translate", "verdict": "almost", "response_ms": 5200, "session_id": "lesson-1"},
  {"item_id": "es.a1.u01.s01#l:hola", "facet": "receptive", "reviewed_at": 1793782800000, "rating": 4,
   "exercise_type": "pick_meaning", "verdict": "correct", "response_ms": 1400, "session_id": "review-1"},
  {"item_id": "es.a1.u01.s01#l:hola", "facet": "productive", "reviewed_at": 1793782860000, "rating": 1,
   "exercise_type": "translate", "verdict": "wrong", "response_ms": null, "session_id": "review-1"}
]}
```

```
parley srs replay review-log.json
{"cards":[{"item_id":"es.a1.u01.s01#l:hola","facet":"receptive","state":"review","stability":18.521770477294922,"difficulty":1.0,"due":1795424400000,"last_review":1793782800000,"reps":2,"lapses":0},{"item_id":"es.a1.u01.s01#l:hola","facet":"productive","state":"relearning","stability":0.40717509388923645,"difficulty":8.378631591796875,"due":1793869260000,"last_review":1793782860000,"reps":2,"lapses":1}]}
```

Times are milliseconds since 1970 (UTC): the receptive card, Good and then Easy two days later,
is due in 19 days; the productive card, Hard and then Again, has lapsed and is due the next day.
In an entry, `response_ms` may be `null` or left out, and `elapsed_days`, `stability_after` and
`difficulty_after` (which your data file records) may be left out: they are recomputed. A lower
desired retention leaves stability and difficulty as they are and spaces reviews further apart:

```
parley srs replay review-log.json --retention 0.8
{"cards":[{"item_id":"es.a1.u01.s01#l:hola","facet":"receptive","state":"review","stability":18.521770477294922,"difficulty":1.0,"due":1799053200000,"last_review":1793782800000,"reps":2,"lapses":0},{"item_id":"es.a1.u01.s01#l:hola","facet":"productive","state":"relearning","stability":0.40717509388923645,"difficulty":8.378631591796875,"due":1793869260000,"last_review":1793782860000,"reps":2,"lapses":1}]}
```

A retention outside the range is a usage error,
`error: --retention must be a number from 0.80 to 0.95. Run parley --help.`; a file that is not
a review log exits 1 with what is wrong, for example
`error: settings.json: schema must be parley.review-log/1`.

The app uses the same cards for the review queue (the due cards you are most likely to have
forgotten first), for each skill's mastery (the average chance of recall over both cards of all
its items) and for the learning path: a skill is available once the skills it builds on are
practised or tested out, learning once you have started it, practised once every item has been
reviewed, and mastered when it is practised and its mastery is at least 85%.

### The placement test: `parley placement simulate`

The placement test walks up and down the course's skills: a right answer moves it up, a wrong
one down, and every change of direction halves the step. It asks 15 questions, or stops early
after 4 wrong answers in a row at the first skill. The estimate is the average of the turning
points after the first two (or of the last four questions when there are fewer than three), and
the label is "Pre-A1" below the fourth skill, otherwise "around" and the estimate's CEFR level.
The start is the first skill of the estimate's unit, and the skills below the start are tested
out; `right` counts the right answers.

`parley placement simulate` runs it against a simulated learner who answers correctly exactly
below skill index `--boundary`. On the 80-skill test syllabus (ten skills a unit), a learner who
knows its first 23 skills (`tested_out`, shortened here, lists skills 0 to 19):

```
parley placement simulate --syllabus tests/fixtures/generated/syllabus-mini/xx/syllabus.yaml --boundary 23
{"skills":80,"questions":[20,40,30,20,25,23,21,22,23,22,23,22,23,22,23],"answers":[true,false,false,true,false,false,true,true,false,true,false,true,false,true,false],"reversals":[40,20,25,21,23,22,23,22,23,22,23],"estimate":23,"label":"around A1","right":7,"start":20,"tested_out":["es.a1.u01.s01",…,"es.a1.u02.s10"]}
```

A beginner stops early:

```
parley placement simulate --syllabus tests/fixtures/generated/syllabus-mini/xx/syllabus.yaml --boundary 0
{"skills":80,"questions":[20,0,0,0,0],"answers":[false,false,false,false,false],"reversals":[],"estimate":0,"label":"Pre-A1","right":0,"start":0,"tested_out":[]}
```

`--slip <p>` flips each answer with probability `p` (default 0), drawn from a SplitMix64
generator seeded with `--seed <s>` (default 0), so a run is the same on every machine:

```
parley placement simulate --syllabus tests/fixtures/generated/syllabus-mini/xx/syllabus.yaml --boundary 23 --slip 0.2 --seed 7
{"skills":80,"questions":[20,40,60,50,40,30,20,25,23,24,23,24,23,22,23],"answers":[true,true,false,false,false,false,true,false,true,false,true,false,false,true,false],"reversals":[60,20,25,23,24,23,24,22,23],"estimate":23,"label":"around A1","right":6,"start":20,"tested_out":["es.a1.u01.s01",…,"es.a1.u02.s10"]}
```

`--boundary` and `--seed` must be whole numbers and `--slip` a number from 0 to 1
(`error: --boundary must be a whole number. Run parley --help.`); a syllabus that does not load
exits 1 with the report `parley content validate --json` prints.

### Grading an answer: `parley grade`

An answer is compared after normalising both sides: case, punctuation, typographic apostrophes
and extra spaces never count (`¿Qué  TAL?` is `qué tal`). Then, in order:

- **exact**: it matches an accepted answer: correct. An answer in English also matches with its
  contractions written out on both sides: "it's not far" is right for "It is not far.", "I
  cannot find it" for "I can't find it", "What's your name?" for "What is your name?".
- **article** (vocabulary nouns): the noun without its article is almost ("Almost: remember the
  article: el día"), and so is the noun alone with an accent slip as well ("dia": "Almost: remember
  the article and the accent: el día"); the noun with another article is wrong ("Día is masculine:
  el día.").
- **accent**: it differs only in accents, or in German writes `ae`, `oe`, `ue`, `ss` or drops the
  umlaut: almost with the default setting ("Almost: mind the accent: días"), wrong with
  `strict`, correct with a note with `ignore`. A German word whose only difference is `ss` for
  its ß says so, since ß is a letter, not an accent ("Almost: mind the ß: Straße").
- **typo**: one wrong, missing, extra or swapped letter in a word of 4 letters or more, in at
  most one word in four (at least one), and not a different real word (`pero` for `perro` is
  wrong): a typo, rated like almost ("Typo: leche").
- **another form** (fill the gap): the gap filled with another form of its word, or the word
  itself, is almost ("Almost: right verb, wrong form – peux." for "pouvoir"; "Almost: right
  word, wrong form – vêtements." for "vêtement").
- **a stored judgement** of this very answer.
- otherwise a free translation is **unchecked**: an AI judge decides it later, or you press "I was
  right", and the same answer is then correct next time, offline. Every other type is wrong.

Almost and typo rate the card Hard, wrong Again. `parley grade` shows it for one answer, with
nothing stored. `--type` is `translate_to_target`, `translate_to_en`, `listen_type`, `speak` or
`fill_gap`; `--expected` can be repeated; `--accent` is `lenient` (default), `strict` or
`ignore`; `--noun` turns on the article rule; the forms table is `content/<lang>/forms.tsv`
unless `--forms` names another.

```
parley grade --lang es --type listen_type --expected "Buenos días." --answer "Buenos dias"
{"verdict":"almost","tags":["accent"],"message":"Almost: mind the accent: días","corrected":"Buenos días.","words":["días"],"rating":2}
parley grade --lang es --type listen_type --expected "Buenos días." --answer "Buenos dias" --accent ignore
{"verdict":"correct","tags":["accent"],"message":"Note the accent: días","corrected":"Buenos días.","words":["días"],"rating":3}
parley grade --lang es --type translate_to_target --expected "el día" --answer "la día" --noun
{"verdict":"wrong","tags":["article"],"message":"Día is masculine: el día.","corrected":"el día","words":["el día"],"rating":1}
parley grade --lang es --type fill_gap --expected "Quiero un café con leche." --answer "quiero un cafe con lecje"
{"verdict":"typo","tags":["typo","accent"],"message":"Typo: café, leche","corrected":"Quiero un café con leche.","words":["café","leche"],"rating":2}
parley grade --lang de --type speak --expected "Das Mädchen" --answer "das Maedchen"
{"verdict":"almost","tags":["accent"],"message":"Almost: mind the accent: Mädchen","corrected":"Das Mädchen","words":["Mädchen"],"rating":2}
parley grade --lang es --type translate_to_en --expected "Good morning." --answer "Morning!"
{"verdict":"unchecked","tags":[],"message":null,"corrected":null,"words":[],"rating":null}
```

An answer with no words exits 1 with `error: Type an answer first.`; a type that is not typed is
a usage error (`error: --type must be translate_to_target, translate_to_en, listen_type, speak or
fill_gap. Run parley --help.`).

### A template lesson: `parley lesson template`

A lesson plans up to 12 exercises: the skill's next 5 new items, each introduced with a
recognition exercise; a match-the-pairs round when there are 4 or more words; your due cards
alternating with a production exercise for each new item; then the skill's other cards, the ones
you are most likely to have forgotten first. Every exercise uses only words the course has taught
by then, has at most 8 words at A1 (12 at A2), and practises its item; an exercise that cannot be
built that way falls back to a simpler type. There is no limit on lessons.

`parley lesson template` builds the template lesson of a skill offline, as the app does without
AI, for a learner who has done its earlier lessons (`--seq`, default 1); `--seed` seeds the
generator (default 0), so a seed always gives the same lesson:

```
parley lesson template --lang es --skill es.a1.u01.s01 --seed 1
{"schema":"parley.lesson/1","lang":"es","skill_id":"es.a1.u01.s01","seq":1,"origin":"template","exercises":[{"id":"e1","item_id":"es.a1.u01.s01#l:hola","facet":"receptive","origin":"template","type":"pick_meaning","prompt_target":"hola","options":["afternoon","night","day","hello"],"answer_index":3},{"id":"e2","item_id":"es.a1.u01.s01#l:adiós","facet":"receptive","origin":"template","type":"pick_meaning","prompt_target":"adiós","options":["very","day","good","goodbye"],"answer_index":3},{"id":"e3","item_id":"es.a1.u01.s01#l:bueno","facet":"receptive","origin":"template","type":"pick_meaning","prompt_target":"bueno","options":["very","day","such","good"],"answer_index":3},{"id":"e4","item_id":"es.a1.u01.s01#l:día","facet":"receptive","origin":"template","type":"pick_meaning","prompt_target":"el día","options":["afternoon","day","good","thank you"],"answer_index":1},{"id":"e5","item_id":"es.a1.u01.s01#l:tarde","facet":"receptive","origin":"template","type":"pick_meaning","prompt_target":"la tarde","options":["goodbye","day","very","afternoon"],"answer_index":3},{"id":"e6","item_id":"es.a1.u01.s01#l:hola","facet":"receptive","origin":"template","type":"match_pairs","pairs":[["adiós","goodbye"],["bueno","good"],["hola","hello"],["el día","day"]],"english_order":[1,0,3,2]},{"id":"e7","item_id":"es.a1.u01.s01#l:hola","facet":"productive","origin":"template","type":"fill_gap","sentence":"___, buenos días.","answer":"Hola","full_sentence":"Hola, buenos días.","hint_en":"hello"},{"id":"e8","item_id":"es.a1.u01.s01#l:adiós","facet":"productive","origin":"template","type":"fill_gap","sentence":"___, gracias.","answer":"Adiós","full_sentence":"Adiós, gracias.","hint_en":"goodbye"},{"id":"e9","item_id":"es.a1.u01.s01#l:bueno","facet":"productive","origin":"template","type":"translate_to_target","prompt_en":"good","target":"bueno","accepted":["bueno"],"tiles":["bueno","mu","ti","noches"]},{"id":"e10","item_id":"es.a1.u01.s01#l:día","facet":"productive","origin":"template","type":"translate_to_target","prompt_en":"day","target":"el día","accepted":["el día"],"tiles":["día","el","unos","pero","sin"]},{"id":"e11","item_id":"es.a1.u01.s01#l:tarde","facet":"productive","origin":"template","type":"fill_gap","sentence":"Buenas ___, Luis.","answer":"tardes","full_sentence":"Buenas tardes, Luis.","hint_en":"afternoon"}]}
```

A match-the-pairs exercise's `english_order` is the order its meanings are shown in, by pair: in
`e6` above, `[1,0,3,2]` shows good, goodbye, day, hello beside adiós, bueno, hola, el día.

`--content <dir>` reads another course folder (default `content`). A skill the syllabus does not
have exits 1 (`error: unknown skill es.a1.u99.s01`); `--seq` must be a whole number from 1.

### The fresh-lesson request: `parley lesson render`

`parley lesson render <prompt.json>` prints the request a fresh lesson sends to publik API for a
lesson prompt (the skill, its level, the allowed words and names, and the plan), without sending
anything: the model, the limits, and the two messages of `prompts/lesson.v1.md` filled in. With the
example of `tests/cases/07-lesson-generation/render-es-a1/input.json` (messages shortened here):

```
parley lesson render tests/cases/07-lesson-generation/render-es-a1/input.json
{"max_tokens":2000,"messages":[{"content":"You write exercises for a language course for adults whose own language is English.\nThe target language is Spanish. The learner's level is A1.\n…","role":"system"},{"content":"SKILL: Food and drink. Can-do: I can order simple food and drinks.\n…\nPLAN:\n1. item_id=es.a1.u03.s01#l:café type=pick_meaning focus=\"el café\" (coffee) new=true\n…","role":"user"}],"model":"publik-balanced","temperature":0.7}
```

A file that is not a lesson prompt exits 1 with `error: <file>: <what is wrong>`.

### The answer-check request: `parley judge render`

`parley judge render <request.json>` prints the request the answer judge sends to publik API for
one answer, without sending anything: the model (`publik-fast`), the limits, and the two messages
of `prompts/judge.v1.md` filled in. The file names the course language, the direction
(`to_target`: the answer is in the course language; `to_en`: the answer is English), the level, the
sentence to translate, the course's accepted answers and the answer. With the example of
`docs/PUBLIK-INTEGRATION.md` §6.5, kept as
`tests/cases/08-judging-and-explanations/render-es-almost/input.json`:

```
{"lang": "es", "direction": "to_target", "cefr": "A1",
 "source": "I would like a coffee with milk.",
 "accepted": ["Quiero un café con leche.", "Quisiera un café con leche."],
 "answer": "Me gustaría una café con leche"}
```

it prints (the system message shortened here):

```
parley judge render tests/cases/08-judging-and-explanations/render-es-almost/input.json
{"max_tokens":200,"messages":[{"content":"You check one answer in a language exercise for an adult learner whose own language is English.\nThe learner was asked to translate SOURCE into Spanish. …","role":"system"},{"content":"LEVEL: A1\nSOURCE (English): \"I would like a coffee with milk.\"\nACCEPTED: [\"Quiero un café con leche.\", \"Quisiera un café con leche.\"]\nANSWER: \"Me gustaría una café con leche\"","role":"user"}],"model":"publik-fast","temperature":0}
```

A file that is not a judge request exits 1 with `error: <file>: <what is wrong>`.

### XP, streaks and freezes: `parley streak simulate`

Each correct, typo or almost answer earns 1 XP; finishing a lesson earns 10 more, and 5 more
again with no wrong answer; finishing a review earns 5. Nothing is ever taken away. The daily goal
(20 XP by default) is met when the day's XP reaches it.

A day with a finished lesson or review keeps your streak going. Every 7 days of streak earn a
freeze, and up to 2 can be banked; a missed day uses one (the streak stays) or, without one, the
streak starts again. Freezes are only earned, never bought. Until you practise today, your streak
is yesterday's. A session counts on the day it started, where you are. When a week's XP first
passes your best earlier week, you see "New weekly record!", once that week.

`parley streak simulate` replays a list of sessions. This `days.json` has one session on Monday
26 October, then one a day from Monday 2 to Sunday 8 November, none on the 9th, and one on the
10th, all at 19:00 in a time zone one hour east of UTC:

```
{"today": "2026-11-10", "utc_offset_minutes": 60, "goal_xp": 20, "sessions": [
  {"started_at": 1793037600000, "xp": 20},
  {"started_at": 1793642400000, "xp": 15},
  {"started_at": 1793728800000, "xp": 15},
  {"started_at": 1793815200000, "xp": 15},
  {"started_at": 1793901600000, "xp": 15},
  {"started_at": 1793988000000, "xp": 15},
  {"started_at": 1794074400000, "xp": 15},
  {"started_at": 1794160800000, "xp": 15},
  {"started_at": 1794333600000, "xp": 15}
]}
```

```
parley streak simulate days.json
{"length":8,"freezes":0,"active_today":true,"frozen":["2026-11-09"],"events":[{"local_date":"2026-11-08","kind":"earned","streak_len":7},{"local_date":"2026-11-09","kind":"used","streak_len":7}],"days":[{"local_date":"2026-10-26","xp":20,"sessions":1},{"local_date":"2026-11-02","xp":15,"sessions":1},{"local_date":"2026-11-03","xp":15,"sessions":1},{"local_date":"2026-11-04","xp":15,"sessions":1},{"local_date":"2026-11-05","xp":15,"sessions":1},{"local_date":"2026-11-06","xp":15,"sessions":1},{"local_date":"2026-11-07","xp":15,"sessions":1},{"local_date":"2026-11-08","xp":15,"sessions":1},{"local_date":"2026-11-10","xp":15,"sessions":1}],"records":[{"local_date":"2026-11-03","message":"New weekly record!"}]}
```

The missed days after 26 October reset the streak; the seven days from 2 November earn a freeze,
which covers the 9th, so the streak is 8 on the 10th. The second session of the new week passes
the 20 XP of the week before: a weekly record. `utc_offset_minutes` defaults to 0 and `goal_xp`
to 20; a file that is not a days file exits 1 with what is wrong.

### Scoring a spoken sentence: `parley speak score`

`parley speak score <input.json>` scores a transcript against a sentence exactly as a speaking
check does, offline and with nothing stored: both texts become words (a hyphen between letters
splits a word, an apostrophe stays inside it, and digits from 0 to 100 are spelled with the
course's `content/<lang>/numbers.yaml`), accents are folded, and the words are aligned. The file
names the language, the sentence, what was heard and, optionally, the pass mark (0.8 when left
out):

```
{"lang": "es", "expected": "Tengo tres gatos y un perro.", "heard": "pues tengo 3 gatos y perro"}
```

```
parley speak score input.json
{"words":[{"expected":"Tengo","heard":"tengo","status":"ok"},{"expected":"tres","heard":"tres","status":"ok"},{"expected":"gatos","heard":"gatos","status":"ok"},{"expected":"y","heard":"y","status":"ok"},{"expected":"un","heard":null,"status":"missed"},{"expected":"perro","heard":"perro","status":"ok"}],"extra":["pues"],"score":0.8333333333333334,"pass":true,"rating":3}
```

Each expected word is `ok`, `missed` (heard `null`) or `substituted` (with the word heard
instead); `extra` holds the words said in addition, which do not lower the score; `score` is the
share of expected words that were right, `pass` whether it reaches the pass mark, and `rating` the
card's rating a first take would give (3 for a pass, 2 for half or more, 1 below). A file that is
not such an input exits 1 with what is wrong.

### A local speech model: `parley whisper download`

`parley whisper download <tiny|base|small> [--dir <dir>]` downloads one model of
`models/registry.toml` into `<dir>` (default `models/whisper`) as `ggml-<name>.bin.part`, checks
its size and SHA-256, and only then names it `ggml-<name>.bin`; it prints the model's name, the
path of the file and its size, `{"name", "path", "bytes"}`. A damaged download is
removed and exits 1 with `error: The download was damaged. Try again.`. It reaches the network,
so it is for you and the CI job that tests local Whisper, never for tests.

## Coming next

In the order of `docs/ROADMAP.md`: conversations, then photos and media.

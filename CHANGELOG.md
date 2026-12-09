# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project aims to follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html)
once it reaches its first tagged release.

## [Unreleased]

### Fixed
- **What the app keeps no longer piles up where nothing took it away.**
  - The key a held terminal's tab is given, written once for each tab on
    this PC and on each machine with a SHIKISHA bridge, stayed after the tab
    was closed. The keys no app has given for a week are taken away.
  - The copy of a record taken before a new version changes it was kept for
    every version there ever was, each the whole record. The two newest are
    kept.
  - The browser store from before each page had a folder of its own (some
    hundreds of megabytes of cache), and what the program's `data` folder
    held once this machine's state was taken to a folder of its own, stayed
    for good -- in a program folder a cloud drive keeps, on every machine.
    Each goes once nothing has written to it for 90 days, as long as the
    record of conversations is kept.
- **The tests leave nothing behind.** Each test process keeps its temporary
  files in a folder of its own and takes it away as it ends; one stopped
  before it could is taken away by the next a day later.

## [0.32.1] - 2026-12-04

### Added
- **Security scans by the AI alone.** The security-scan guide starts with
  the simplest way, which needs neither Docker nor a scanner: the AI reads
  the code itself and writes the report. Each step of the guide, from
  registering a Sakura AI Engine token to the finished review, has a picture
  of its screen.

### Fixed
- **0.32.0 for Windows.** Its build put the names of the app's functions
  in the wrong folder and stopped, so 0.32.0 came out for Linux only.
  0.32.1 brings everything in 0.32.0 to Windows as well.
- **A tab's connection chosen in the settings is saved.** Picking a
  connection for a Claude Code or OpenCode tab -- or taking it away -- in
  the settings, the Add a tab dialog among them, was lost on saving, and the
  tab went on as the CLI is signed in. A tab made to start another program --
  by its kind or by its command typed anew -- lets go of its connection,
  rather than keeping one that stops it from starting.
- **Adding an AI provider says it is kept once the settings are saved,**
  rather than that it is saved while the settings still wait for their Save.

## [0.32.0] - 2026-12-04

### Added
- **Claude Code and OpenCode on a model of your choice.** An AI tab of
  either can now work through one of the AI providers registered in the
  settings: choose the connection and model on the tab, and the CLI starts
  with that service's address, key and model -- no sign-in, no variables to
  type, and the key never written into a file or onto a command line. What
  the CLI's own settings name -- another address in Claude Code's
  settings.json, another provider for an OpenCode agent -- does not take the
  tab elsewhere; only settings an administrator manages on the PC come
  first, as the CLI's own rules have it. Claude Code works through connections that speak the
  Anthropic-compatible API; OpenCode through any. A model's own name may hold
  a slash, such as `preview/GLM-5.3-Flash`.
- **A guide to security scans with an AI tab.** `docs/SECURITY-SCANS.md`
  gives prompts to paste for two ways round: the AI runs Semgrep and ZAP
  itself, or it judges results a CI job left behind -- each finding read
  against the code and set down as real or not, with its file and line --
  and how to work through small and large code bases. It is on the website
  too (Security scans), step by step from issuing a Sakura AI Engine token,
  through registering it and installing Docker, to the first report.
- **OpenCode in a tab's list of AIs**, beside Claude Code and the rest, so it
  can be chosen rather than typed. The Sakura AI Engine preset links to where
  its token is issued.
- **Anthropic-compatible and Responses connections.** An AI provider can now
  speak Anthropic's Messages API or OpenAI's Responses API as well as Chat
  Completions, for model tabs, `ai_text` and the rest. **Try the connection**
  asks the service over all three with the model given, says which answered
  and how long a conversation the model holds when the service says so, and
  fills that in to be saved. The AI providers list now offers the Sakura AI
  Engine.
- **Saved diagnostics that answer the question by themselves.** One press of
  **Save diagnostics** now also reads what can only be read at that moment:
  what every program on the machine is using of the processors and the
  memory and how much it reads and writes (the system's own programs and
  the virus scanner too, which the app could not see before), which part of
  the app itself is working, what Windows wrote down over the week about
  programs that crashed, memory running out and disks failing, what the app
  keeps on disk, and which of its settings are switched on. The zip's first
  file, `findings.txt`, says in words what all of it comes to: when
  something was off, what it was, which programs were behind it, and what
  the records cannot say. The week's record (`logs/health.log`) notes a few
  more numbers a line -- how busy the disk was, how much memory was being
  read back from it, how much of the machine this app and what it started
  were using -- and stays as small as it was.
- **Where the app was when it stopped answering.** When a part of the app
  has not answered for twenty seconds, what it was inside of is now written
  down with the fact that it stopped: the system's own call it was waiting
  in -- reading a folder, waiting for a program, for the network -- by name,
  and the app's own functions above it by name too: a release now carries
  the names of its functions in a file beside it (`SHIKISHA-TERM.names`).
  `hang.json` holds it, and the first page of the saved diagnostics tells
  it. None of the memory it was working on is kept.
- **Less of you in the saved diagnostics.** Of the app's logs, the zip
  now keeps only the words the app itself is written in, and the numbers:
  any other word -- the name of a desk, a branch, a machine, a file, in
  whatever line it turns up -- is left out, and the line still says what
  happened. The names of your desks, folders, tabs and machines are put as
  numbers ("[desk 1]", "[folder 2]", the same numbers `storage.txt` uses), a
  path is told by no more than its file, and only when the file is a program
  or one of the app's own, and what a line quotes of what you or an AI wrote
  is cut. What you typed into the settings, the PC's name and who is logged
  in are never in it. The message shown after saving says what can still be
  there.

### Fixed
- **Links between the manual's pages on the website.** A link from one page
  of docs/ to another led to a page that does not exist on GitHub; it now
  leads to the page on the site, or to the file where it really is.
- **A model's own allowance is on the usage row once any of it is used.**
  Claude's week for Fable alone runs out before the subscription's, and it
  reached the row only at 80% -- too late to choose another model in time.
  It is there from the first use now; a model nothing was spent on (Codex
  lists ones a person may never use) stays in the hover.
- **What an AI asked says after it is woken by its own work reaches the AI
  that asked.** A Claude Code tab asked to build something put its test
  suite in the background, ended its turn with "waiting for the results",
  and wrote its report when the suite was over. The AI that asked heard
  only "waiting for the results", and the reports of three such tabs
  reached nobody for an hour. Its reply came by one hook at the end of the
  turn and its list of work still running by another, at the same moment:
  taken before the list, the reply was the answer. The hook that brings
  the reply now brings the list with it, from the same event, so the two
  arrive together -- a conversation taken up again with `--resume`
  included. A hook on another machine set up by an older version, which
  passes no list, has its reply wait a moment for the list instead. And a tab that answered is watched for up to two
  hours: what it says by itself after, with nobody speaking to it, goes
  into the asking AI's inbox.
- **A tab at work is no longer told to be waiting for a person every
  second.** A Claude Code tab running a command, with permission prompts
  switched off, was reported 33 times in as many seconds as "waiting for a
  person to approve or choose". The screens differed only in the spinner
  and the seconds counting. Words like a question in output above Claude
  Code's own "at work" mark are no longer taken for a question (Gemini,
  which writes a busy word under its own dialogs, is read as before).
  Another question while the tab still waits is told once the last has
  stood half a minute, or two seconds once the tab has been seen at work
  in between, and a moment at work between two looks at the same dialog
  does not make it a new one.
- **Saying mail is dealt with works from PowerShell.** `shikisha inbox
  '{"dealt":668}'` typed in PowerShell reached the app as `{dealt:668}`,
  because PowerShell takes the inner quotes out of what it hands a `.cmd`.
  The inbox passed over it without a word, the mail was never marked, and it
  came back every time, hiding the replies that came after it. Options
  written as JSON that lost their quotes this way are now read as the JSON
  they were, while a command such as `[ -f x ]` stays text. Options can be
  written as words (`shikisha inbox --dealt 668`), which every shell passes
  as written, and the next step an answer gives is written that way. The
  inbox refuses a word or an option it does not understand, or a `dealt`
  that is not a number, and shows what it was given.
- **The app stays light on a large desk.** Measured with forty terminals
  printing at once, the loop that runs the tabs now spends a fifth of its
  time working instead of over a quarter, and the parts that grew with the
  square of the number of tabs or folders now grow with the number itself:
  - Nothing the board shows on every pass reads the disk any more: how far
    each folder is from the remote and whether an open file was changed by
    somebody else are read on threads of their own, a few folders at a time,
    so a share that stops answering no longer stops every tab. The settings
    file is read again only when it has changed, not several times a pass.
  - Which tabs share a folder, which folder each row is under and which
    project each folder belongs to are worked out once a pass, not by
    comparing every tab or folder with every other.
  - A terminal that is printing moves only its bars of output: the window is
    handed those and draws only them, rather than the whole desk five times
    a second. The copy kept for a phone is taken only when the board changed.
  - An AI CLI's record of the conversation is not looked for again at every
    look while it has not been written yet (a Codex tab walked every day's
    folder of every conversation every two seconds), and a record lying still
    between turns is not read again.
  - The worktree dialog reads the branches and what can be carried once as it
    opens, not at every letter typed, and a repository of tens of thousands of
    branches offers the first 200.
  - Searching every conversation reads each record a few megabytes at a time
    and stops in the middle of one when the search is typed over, instead of
    holding a record of hundreds of megabytes whole.
  - Worktrees nobody works in, and how far folders are from the remote, are
    looked at two at a time: two hundred worktrees no longer start eight
    hundred gits at once.
  - Long lists are made a part at a time with a button for the next: the Git
    panel's branches, a GitHub Project's columns and table (100 cards each),
    and the decisions (ADR) list. The decisions' search folds each record's
    words once, not at every letter; the conversation's search is drawn once
    a word rather than once a letter; and the Ideas panel, the issue page, the
    folder manager, the AI conference and the tab list stop redoing work for
    every item against every other.
  - A commit message longer than a command line can be is committed, and a
    folder on another machine with many conflicted files is asked about in a
    few commands, not one per file.
  - The decisions (ADR) list of a project on another machine reads all its
    records over one connection, a few at a time, instead of opening a new
    one twice for each record: a hundred records took eleven seconds even on
    the same machine, and now take a tenth of one. They are read a few dozen
    at a time, so a folder of large records is never held in memory whole.
  - **Resolve with AI** hands the assistant AI the small conflicted files a
    few to a question (six at most), and asks up to three questions at
    once, instead of starting it once for each file: six ordinary conflicts
    took half the time. A file the shared answer left out, or answered with
    a marker still in it, is asked about again on its own. On another
    machine the files are read over one connection and written back a few
    at once. A resolved file now keeps the last line break it had, and a
    file with code samples of its own (a README) is no longer cut down to
    its first sample when the answer is unwrapped.
  - Sending or fetching a folder, or several files at once, in the transfer
    panel hands the files over a batch to a connection (a few dozen files,
    or a few megabytes), and lists a folder's subfolders together, instead
    of opening a connection for every file and every folder: a build output
    of a thousand files was a thousand connections. A script can do the
    same with `shikisha.sftp_each`.
  - The branch list the git panel offers to bring in asks git for the
    servers' names once, not once for every branch: a repository with
    thousands of branches took minutes and was given up on. The base list
    of a pull request from a folder on another machine is cut at what a
    picker shows, the server's default first.
  - Worktrees nobody is working in are looked at with git only when
    something git keeps in them has changed (or every ten minutes), not
    every twenty seconds each. Whether a branch has already gone into its
    base is worked out once for each pair of commits, not on every look at
    the git panel. Every tab's branch on the server is looked up in git's
    packed list read once each time it changes, not read whole for every
    tab every two seconds.
  - A folder on another machine says its branch and repository in one
    command, not two; the folder a pull request's branch is checked out in
    is looked for a server at a time; editors open on files there ask
    whether the files changed in one question for each machine; pictures in
    a Markdown preview are read in one request each, not two; Markdown
    templates and a MicroVM's files of one folder are sized and read
    together; and a download sent to another machine finds a free name from
    one listing, not one question a name. A conversation on another machine
    without the bridge is read two megabytes at a command, not a quarter of
    one, and its record is found once rather than at every look.
  - A failed CI run fetches the logs of its first few failed jobs together
    and names the rest; a pull request's or issue's page asks GitHub for its
    parts together rather than one after another.
  - Naming folders and servers starts the assistant AI for two of them at a
    time, not for every folder on the desk at once. Review threads and
    failed checks handed to an AI fit in forty thousand characters, long
    comments and long threads shortened and what was left out counted; a
    pull request's draft lists its newest two hundred commits and how many
    more there are.
  - The orchestration board is read from its record only when the record
    changed, through indexes, not four times a second through whole tables;
    the conversation search, the folder view of conversations and the
    reading of a tab's conversations stop reading what they do not need.
    Both records let go of what is past keeping once a day while the app
    runs, not only when it starts.
  - Searching across tabs, copying a terminal's text and taking an AI's
    answer at the end of its turn read the history a screen at a time, not
    a whole screen laid out for every line; a search across tabs leaves
    each tab where it was scrolled to. A tab asked something by another
    reads on from where it last stopped, not its whole turn again every
    five seconds. The phone's copy of each tab is rebuilt when the tab
    changed, not five times a second.
  - The usage meters and the conversation search stop re-reading records
    and settings that have not changed, and a new AI tab remembers whether
    its folder has past conversations. `crash.log` and `memory.log` are cut
    back to their latest part once they grow past a megabyte, and only
    their ends are read; one very long line in a record is skipped rather
    than held whole.
- **The time at the master password lock is no longer taken for the window
  not answering.** The window was timed from when it opened, but asked to
  answer only once the lock was open, so the seconds spent typing the
  password -- or a whole night the app waited at the lock -- were written
  down as the window being late, and past twenty seconds as the window
  having stopped, with a message on the board saying so. The window is now
  asked to answer from the start, the lock included. When a part of the app
  is three seconds late, short of stopping, where it was is written in the
  log once, so a real hold-up says what held it.
- **The window no longer stutters over a folder with thousands of changed
  files.** A folder whose build output git does not ignore lists every one
  of those files as new, and the Git panel made a row for each of them again
  every time the board was drawn -- several times a second while a tab was
  at work. The panel now makes its lists again only when what they show has
  changed, and shows the first 200 files of a long list with a button under
  them for the next ones. The counts at the head of each list are still the
  whole number, and the buttons that act on every file still act on every
  file.
- **"Stage all" works with thousands of files.** A replace across a project
  changes thousands of files, and "Stage all", "Unstage all" and throwing
  changes away named all of them on one command line -- more than Windows
  lets one hold, so git never started. They now run git as many times as
  the files need, and while they go the button says how many of the files
  are done ("1,769 / 6,000 files"). Any change in the Git panel that takes
  longer than a moment now says it is working rather than looking stuck. Taking
  files git should no longer follow out of a repository has the same fix.
- **A huge change opens without slowing the window.** The change of a
  generated file -- tens of thousands of lines -- shows its first 2000
  lines with a button for the next ones, in the Git panel and in a pull
  request, and is no longer compared line by line every time the board is
  drawn.
- **Long lists elsewhere stay light too.** A name search in the Files panel
  that finds thousands of files, a folder of thousands of entries, and the
  list of files a worktree would lose when it is removed show their first
  200 with a button for the rest. The conversation panel no longer draws
  its whole list again every few seconds while an AI works when nothing new
  has been said. A worktree nobody works in that holds thousands of new
  files is looked at less often, in step with how long one look takes.
- **The AI-written commit message covers a change of thousands of files.**
  The diff it is given is cut after its first pages; it is now told first
  how many files the change touches and which, and the cut ends on a whole
  line.
- **This PC's terminals move to the new version once the old ones end.**
  After an update, the background process of the version before went on
  holding every new terminal too, until the app was started with none
  running. It still holds the terminals that ran across the update for as
  long as they run; once every one of them has ended, the next terminal
  opened replaces it with the new version's. Where what it holds cannot be
  told, it is kept.
- **The app no longer searches the whole PATH sixty times a second.** To
  say which assistant AI there is, the work loop looked for its program in
  every folder of the PATH each time it described the screen. With nothing
  happening that was a third of all the loop did; on a PC with a long PATH,
  or a disk busy with something else -- an AI at work, a folder being
  deleted -- every one of those lookups waited its turn, and the whole
  window with it. The answer is now kept for a few seconds.
- **The window no longer stops every two seconds to read the machine's
  processes.** To show which ports each tab's programs listen on and what
  each tab costs, the work loop read every process and every listening
  socket on the PC, twice over, on the thread that draws the window. That
  is now read once, on a thread of its own, and the window shows what it
  last found. The list of skills each AI has, looked at every few seconds,
  no longer builds every pattern of the AI's profile to find its name, and
  what is read out of the settings on every frame is no longer a copy of
  all of them.
- **Several files can be staged from PowerShell.** PowerShell hands the
  tab's `shikisha` a list such as `["a.txt","b.txt"]` as `[a.txt,b.txt]`,
  without its quotes, and the command looked for one file of that name. Staging, unstaging and throwing away changes now say so and
  how to write it instead -- each file as a word of its own,
  `shikisha git_stage otter a.txt b.txt` -- rather than guess where a name
  with a comma in it ends. One word in brackets, such as a folder named
  `[slug]`, is still that one file, and every other command is handed the
  text as it was written.
- **A background process left over from before the app's data was cleared
  no longer keeps every terminal from opening.** After the app was reset,
  or taken off and put on again, the process that keeps this PC's terminals
  running could still be there from before, with its key gone: no tab could
  reach it, and each waited for good. The app now ends such a process, with
  what it held, starts a new one, and says so.
- **Removing a large folder no longer has a second program walking it the
  whole time.** While a worktree was being deleted, the count of what was
  left started again the moment it ended; in a folder of hundreds of
  thousands of files that doubled the work of a disk already busy with the
  deleting. It now takes a fifth of the time at most.
- **A fault that repeats no longer fills the log.** When this PC's resident
  process could not be reached, the same line was written every two seconds
  and pushed everything else out of the log. It is written once, and then
  every so often with how many times it has been.
- **Merging a pull request into a branch with a merge queue.** GitHub
  refuses a merge straight into such a branch, and the merge button only
  said so. The pull request is now put in the queue -- as soon as its
  checks pass, where the repository lets a merge wait for them -- and
  GitHub merges it when the queue's own checks pass. One already in the
  queue is left there. `shikisha.github_pr_merge` does the same and answers
  `{merged = false, queued = true}` -- or `when_ready = true` while it waits
  for its checks before going in.
- **Windows' proxy setting is used.** On a PC whose way out goes through a
  proxy set in Windows (Settings > Network & internet > Proxy), the update
  check, GitHub, the limits readings, notifications, phone push, the
  judgment model and a page's own requests went straight out and were
  stopped. They now go through the proxy Windows names -- by scheme, where
  it names one per scheme -- and leave out what its list of exceptions
  names. This PC, the local network, the tailnet and `.local` names always
  go direct. A proxy given in `HTTPS_PROXY` / `HTTP_PROXY` still wins. A
  setup script (PAC) is not read.
- **An AI that runs another AI no longer has its tab taken over.** When the
  AI in a tab ran `claude -p` or `codex exec`, that run reported through the
  tab's hooks as if it were the tab's own conversation: the tab was put
  down as finished when the run finished, while its own turn went on, and
  the conversation it would be taken up in after a restart became the
  run's. A conversation that begins while the tab's own is in the middle of
  a turn is now known for what it is, and nothing it says is the tab's.
- **Codex set to approve for you no longer reads as waiting for you.**
  With Codex's own reviewer deciding its requests for permission, every
  command it let through put the tab down as waiting for you, for a moment,
  with a notification. A request is now taken as yours only when the
  conversation's record does not say Codex's reviewer decides it.
- **A question Codex asks without stopping its turn says it wants you.**
  Codex can put questions to you while it goes on working; nothing showed
  it, and the tab read as working until the turn ended. The tab now reads
  as waiting for you -- and the notification for questions goes out --
  until every question is answered, you send a message of your own, or the
  turn ends. The Codex hook gains an entry for this, written for the
  asking tool alone, so the app asks again before writing it.
- **Usage limits for more accounts.** A Cursor member of a team whose
  limit the team sets showed nothing for the month; it now shows the
  member's own allowance (the team's spending stays out of it), and a plan
  whose base allowance reads as used up while the plan still has room
  shows the plan. A Claude seat with no five-hour or weekly window (an
  organisation's plan) shows how much of the month's spending cap is used.
  Kimi Code 2 pointed at another service keeps its sign-in in a file of
  its own; it is now found there, and the usage is asked of that service.
- **A pull request sent from a fork to the project it was forked from.**
  Working on somebody else's project from a fork, the pull request is in
  their repository, and neither the folder's row nor the git column found
  it. Both now look there when the fork has none of its own: the row shows
  it with an arrow (`↑#12`), the git column lists it, its checks are read
  where they run, and merging it, handing its review or failed checks to an
  AI, and the notice when its review comes back all go to that repository.
  Opening it shows it on GitHub. Bringing its base in from the git column
  is not offered for it: the checkout's own base is not its base.
- **Removing a folder inside a worktree no longer deletes its files.** A
  folder opened on the desk from inside a worktree was taken for the
  worktree when it was removed; git refused it, the refusal was read as git
  having got part of the way, and the folder was then deleted file by file.
  It is now refused, with words saying to remove the worktree's own folder.
  The same is checked on a server.
- **A long first command in a terminal on a server runs whole.** The
  command a tab on a server starts with is typed into the shell there; on
  a Mac a terminal takes no more than 1024 bytes of a line typed before the
  shell edits it, and the rest -- the Enter with it -- was dropped, so a
  long one (a deep folder, a conversation taken up again) never started. A
  long one is now handed to the shell in its environment as it starts, and
  only a few words are typed to run it. This is done by the SHIKISHA bridge
  on the server.
- **A browser tab whose page crashed comes back by itself in the window
  app.** When a page's own process died, the tab was left showing the
  browser's error where the page had been. It is now opened again at the
  address it was at -- not loaded again the way it was reached, so a page
  reached by sending a form does not send the form a second time. One that
  dies three times in a minute, or for want of memory, is left as it is.
- **Typing after widening a Windows terminal lands on the right row.**
  When a terminal on this PC was made wider, its lines were laid out again
  keeping the last row in place, while Windows' own console keeps the top
  row in place; the next thing typed went where Windows put the cursor,
  which was two rows above the prompt here, over other text. Both now lay
  the screen out the same way (measured with what the console really sends
  around a change of width).

## [0.31.0] - 2026-11-17

### Added
- **Reset terminal** (`Ctrl+B` then `e`, or "term_reset" in the command
  palette). A full-screen program that is killed, or loses its connection,
  leaves what it switched on in the terminal: the shell then gets
  `^[[<35;40;12M` typed at it when the mouse moves, pastes arrive with
  `[200~` around them, and the arrow keys type letters. Reset terminal
  puts those modes away for the tab in front. The screen and the program
  running in it are left as they are.
- **A week of how the machine was doing, in the saved diagnostics.** While
  it runs, the app now notes once a minute how busy the processors are, how
  much memory is left, how late its own parts answer and how much room the
  disk has. When something is off it also names the programs using the most
  of the processors and of the memory, by file name only. The notes are
  kept for a week in `logs/health.log`. **Save diagnostics** in the settings
  puts that week in the zip, with the week's memory notes and a
  `storage.txt` that says how full each disk is and how much each folder
  of the desks holds. Folders are numbered there, not named.
- **Copy to clipboard, among the scissors' tools.** Frame a part of the
  screen and choose **Copy to clipboard** (or press `X`): the part goes to
  the clipboard as an image, at the screen's own pixels, and the tool
  closes. A click without dragging copies the whole screen. It is the first
  tool on the list, so Enter chooses it once a frame is drawn. It can be
  given a key of its own in the key settings.
- **Move, in the image editor.** The hand at the top of the tool rail (`V`)
  picks up an arrow, box, text, hidden part or pen line already drawn and
  puts it somewhere else. The thing under the pointer is outlined before it
  is picked up, and a move is undone like any other step.
- **GitHub Projects on the Issue tab.** Beside Issues and Pull requests
  there is now Project. It lists the GitHub Projects that matter to the
  repository: the ones linked to it first, then its owner's, then your own.
  A project can also be opened by its address. The project is read with
  the account the repository already uses. Its saved views are shown as
  GitHub keeps them:
  - **A board** is in columns by its Status, or by the field the view
    sets for its columns, with the cards that have none first. A view
    grouped by a field is split into a lane for each of its values. A card
    is moved to another column by dragging it or with its ⋯ button, which
    also works on a phone. Dragged into another lane, it takes that lane's
    value too.
  - **A table** groups and sorts as the view does. Status, iteration, date,
    number and text are changed in place.
  - **A roadmap** is a timeline: each card a bar from its start date to
    its end date (or over its iteration), grouped as the view groups, with
    a line at today. It is shown by months, quarters or years, and the
    choice is remembered. Cards with no dates are listed and counted.

  - **Cards are added** where they are wanted: under a column (and lane),
    at the end of a table's group, or under a roadmap. A title adds a
    draft; `#12`, `owner/repo#12` or an address adds that issue or pull
    request. A card starts with its column's and group's values.
  - **Each card's ⋯** moves it to another column, up or down among the
    cards beside it (in a view that does not sort them), archives it, with
    Undo beside the board, or takes it off the project after a yes. On a
    board a card is also dropped above or below another.
  - **A draft opens on the tab**, to write its title and description and
    change its fields, and to make it an issue of one of the desk's
    repositories. Words GitHub did not take are kept and offered again.

  - **Every card opens on this tab**, whichever repository it is of: an
    issue or pull request of a repository the desk has no project for is
    read, commented on and changed here, as the board's account.
  - **An issue's own fields are changed from the table** and on its page:
    assignees, labels, milestone and issue type. A draft is assigned from
    its cell and on its page. A multi-select field takes several choices.
    Linked pull requests, reviewers, the parent issue, sub-issue progress,
    the issue type and the created, updated and closed dates are shown.
  - **An issue's page** now edits its title and description, and lists its
    sub-issues: opened, put in order, removed, and another issue added as
    one. Its parent issue is set and removed there too.
  - **Several cards at once.** Select puts a box on every card; the
    selected ones are given a field's value, archived, or taken off
    together.
  - **Where a card is added, typing finds** the issues and pull requests
    of the desk's repositories with those words, to add with one press,
    and offers to create what is typed as a new issue of a repository.
  - **The archive** (under the board's ⋯) lists the archived cards, each
    with Restore.
  - **A roadmap's bars are dragged** to other dates, or by an end to
    change one date; a card's ⋯ sets the dates exactly, which is also the
    way on a phone.
  - **A view with more than 1000 cards** is shown by its first thousand,
    says how many there are, and reads the next thousand when asked.
  - **Views** (under ⋯): add, rename, change the layout, delete, choose
    and order the fields shown, and save the filter written on the tab as
    the view's own. Grouping, sorting, a board's column field and a slice
    are chosen here too and kept in this app only: GitHub has no way to
    change those from outside its own page.
  - **Fields** (under ⋯): add a text, number, date, single-select,
    multi-select or iteration field, rename or delete one, and edit a
    field's options (name, colour, order) or iterations. A board has
    "Add column" at the end of its columns.
  - **Charts** (under ⋯): cards counted, or a number field summed, by a
    field and stacked by another; or how many cards there were and how
    many were closed over time. Drawn from the cards read, and kept in
    this app.
  - **Project settings** (under ⋯): name, description, README, public or
    private, close and reopen, status updates, linked repositories,
    who has access, the workflows (listed, and deleted; GitHub lets them
    be made and changed only on its own page), make an organization's
    project a template, copy the project, delete it. A new project is made
    from the list of projects.

  The view's filter is GitHub's own search and can be replaced for a look.
  The GitHub Project chosen is kept in the project's git settings, and the
  view last looked at is remembered on the screen.

  The token needs the Projects permission. Without it, the tab says what to
  add and offers the account's settings, and the token help in the
  settings now lists the permission. A person's own GitHub Project is
  reached only with a classic token (`read:project`, or `project` to change
  it), as GitHub gives fine-grained tokens no Projects permission for an
  account. For automation there are `shikisha.github_projects`,
  `shikisha.github_project`, `shikisha.github_project_set`,
  `shikisha.github_project_add`, `shikisha.github_project_move`,
  `shikisha.github_project_archive`, `shikisha.github_project_remove`,
  `shikisha.github_project_draft`, `shikisha.github_project_to_issue`,
  `shikisha.github_issue_edit`, the `shikisha.github_sub_issue_*` commands
  and, for the board itself, `shikisha.github_project_about`, `_create`,
  `_copy`, `_update`, `_delete`, `_template`, `_view_add`, `_view_set`,
  `_view_remove`, `_field_add`, `_field_set`, `_field_remove`, `_status`,
  `_status_remove`, `_link`, `_access` and `_workflow_remove`, each with
  its own row in the permission table. `github_issue`, `github_pr`,
  `github_comment` and the state commands also take `"owner/repo#12"`.

### Changed
- **This PC's records are kept in a folder of this PC's own.** A copy
  unzipped into a folder that Google Drive or the like synchronises kept
  its databases, keys and the marks of a run beside the program, so two PCs
  running at once wrote the same database through the copying -- which
  breaks it or drops one side's writes -- and handed each other their keys.
  They are now kept under `%LOCALAPPDATA%\ShikishaTerm\state\` on Windows
  (`~/.local/share/ShikishaTerm/state/` on Linux), one folder per copy of
  the program. The first start of this version copies what the `data`
  folder held there and leaves the `data` folder as it is, so another PC
  that shares it takes its own copy; settings stay beside the program. A
  script pointed at the old `data\api-token` still finds the key. Going
  back to an older version copies the records back into the `data` folder
  first, and starting this version again takes them across anew. The
  Store's copy, an installed one and the Mac app already lived in a folder
  of the PC's own and are unchanged.
- **A page's alert, confirm and prompt are no longer answered for you.**
  The app used to press OK on every box a page in a browser tab opened,
  so "Delete this?" was answered yes before anybody read it. Now the page
  waits. The tab in front is asked about on the board (and on a phone),
  with the site's name in the title, and OK and Cancel are the page's
  own; a tab that is not in front is marked as waiting for you and asks
  when you look at it. A script or an AI is told that a box is open, with
  its words, by whatever it asked of the page, and answers with the new
  `shikisha.browser_dialog(id, "accept")` or `"dismiss"`. **A script
  that relied on the automatic OK now stops at the box** and needs that
  one line. "Leave this page?" is still never asked, and the app's own
  pages (the settings, the guide) are answered as before. A browser on
  another device goes on pressing OK until both ends are this version.
- **A new worktree starts from the base as the server has it now.** A new
  branch was cut from `origin/main` as the checkout last saw it, which
  could be days old, so the branch started behind. Before cutting, the app
  now fetches that one branch from the server. The line is shown with the
  `git worktree add` line under **More**. With no network, or a server
  that does not answer in twenty seconds, the branch is cut from the base
  as it stands on the machine, as before. A base that is a local branch,
  a tag or a commit is not fetched.
- **The server's browser no longer listens on a port.** The browser the
  server version runs was reached through a DevTools port on the
  loopback, which any program of any account on the same machine could
  also connect to and drive its pages, the signed-in ones included. The
  app now talks to that browser over a private pipe, and the browser
  opens no port. **Open DevTools beside it** still works: DevTools
  connects through a door of the app's own that needs a key made for that
  one page.
- **DevTools opened on a page stays with that page.** DevTools speaks a
  protocol that can list every page in the browser, attach to any of
  them, open and close pages, stop the browser, read every site's cookies
  at once and change what any site is allowed. Both in the window and on
  the server, those are now refused: DevTools can no longer attach to or
  drive another tab, the browser-wide commands are answered with an
  error, and a request for cookies is answered for the inspected page
  only. Each page's DevTools has a key of its own, so the address of one
  tab's DevTools does not open the next tab's. DevTools' own panels work
  as before. What stays possible is what inspecting a page means: DevTools
  can do anything to its own page, including sending it to another site
  and reading what that page then holds. DevTools sets and deletes
  cookies, and clears a site's storage, only for where its page is: a
  cookie for the page's host or a domain above it, stored data for
  exactly the page's scheme, host and port. On the server that counts the
  frames in the page too; in the window it is the page's own address, so
  a cookie of a frame from another site cannot be edited there.

### Fixed
- **A second Codex account no longer asks again about folders you
  already trust.** Codex keeps the folders it trusts in its settings, and
  an added account's settings are a copy made when the account was
  added. A folder trusted since then under your usual account was asked
  about again by the other account's Codex each time a tab started with
  it, and work the app typed into such a tab went into that question.
  Folders trusted under the usual account are now added to the account's
  settings when a tab starts with it. A folder the account's own settings
  already mention is left as it is there.
- **A browser tab whose page crashed comes back, on the server
  version.** When the process drawing a page died (out of memory, a
  fault in the page), the tab stood as it was last seen: its picture did
  not change, and everything a script asked of it waited out its
  deadline. The page is now opened again at its address -- where it had
  moved to, what follows the `#` included -- and not loaded again the way
  it was reached, so a page reached by sending a form does not send the
  form a second time. One that dies three times in a minute
  is left down, and the log says so. (In the window app the browser shows
  its own error page, as before.)
- **Approving this app's hooks in Codex no longer starts Codex's
  plugins.** The approval is asked of a Codex started for a moment and
  ended again. With plugins switched on, that Codex began fetching them
  as it started and was ended in the middle. It is now started with its
  plugins off.
- **A side chat in Codex no longer marks the tab as finished.** A side
  thread begun inside a conversation (Codex's `/side`) reports through
  the same hooks as the conversation it is in. Its start was taken for
  the tab moving to another conversation, and its end for the tab's turn
  ending while the main turn was still running. What a side thread
  reports is now left out.
- **Looking at the git column no longer fills the repository with loose
  objects.** To tell whether a branch has already gone into its base
  (squash merges included), the app asks git what merging it would give.
  Git wrote the trees it worked out into the repository each time, and
  nothing ever referred to them: thousands a day in a repository with
  several worktrees. They are now written to a folder of their own that
  is thrown away. (On this PC; a repository on a server is asked as
  before.)
- **`shikisha` run by an AI that filters its environment says what to
  change.** An AI's CLI set to hand its commands only part of its
  environment (Codex with `shell_environment_policy`) takes away what
  tells `shikisha` which tab it is in, and the command said only that it
  was not in a tab. It now names the variables to let through.
- **A tab whose program does not read no longer freezes the app.** What
  is typed into a tab was written straight into its terminal by the one
  thread that draws every tab. A terminal holds only so much for a
  program that is not reading (it is stopped, or busy, or was just pasted
  more than it takes at once), and then the write waited: the whole app
  stood still, for as long as the program took. Each tab now has a thread
  of its own that types what is in line for it, so a large paste into a
  slow program holds up only that tab.
- **A sign-in window opened over a tab is what the phone sees.** In the
  window app, a window a page opens stands in front of its tab. A phone
  watching that tab went on being shown the tab underneath, while every
  tap on that picture went to the window in front. The phone is now shown
  the page in front, and again the tab when the window closes.
- **A picture of a tab that is not in front, and an Enter pressed on
  one.** A script that asked for a picture (`browser_snapshot`) of a tab
  behind another waited out its whole deadline: a hidden page draws
  nothing to take a picture of. The page is now woken for the picture, as
  it already was for a click. A key pressed by a script
  (`browser_press`) on such a tab was taken by the page and did nothing;
  the page is now made to act on it.
- **Keys typed quickly on a phone arrive in the order they were typed.**
  Everything the phone's page sends to the PC was a request of its own,
  and two on their way at once arrived in whichever order the network
  delivered them: letters could swap, and the Enter after a line could
  overtake the line. They now leave one at a time, in order. One that
  gets no answer is given up on after 15 seconds so the rest still go.
- **A panel on the phone no longer waits for ever after the connection
  blinks.** The answer to something a panel asked for (a commit, a list,
  a saved file) is said once. A phone whose connection dropped between
  asking and the answer came back to a panel still waiting. The PC now
  keeps what it said once for 90 seconds, and a page that reconnects is
  told what it missed.
- **A phone page nobody is looking at lets go of its connection.** With
  the page left open in a pocket, the PC went on drawing every screen for
  it and sending it over the phone's network, and kept its terminals cut
  to the phone's width. A page hidden for a minute now disconnects, and
  connects again the moment it is looked at.
- **"Only while I am away" works when you use the board from another
  computer.** Whether you are away was read from the keyboard and screen
  lock of the machine the app runs on. On a server there is neither, so
  the phone was told everything while you worked on the board from a
  laptop. Doing something on the board from a desktop browser now counts
  as being there for three minutes, on the server version and when the
  PC's own screen is locked.
- **AIs left running on a server outlive the logout on more servers.** On
  a Linux server where your account's own service manager stays up
  without a login (`loginctl enable-linger`), the bridge's resident
  process is now started under that manager, out of reach of the login
  it was started from. On a server set to end an account's programs at
  logout (`KillUserProcesses=yes`) without that, the app now says so when
  it connects, with the one command that fixes it; before, the AIs
  simply stopped when the PC disconnected.
- **A server connection that is up but no longer answers is made again.**
  When the bridge's resident process on a server was stopped or stuck
  while the SSH connection itself stayed up, every tab on that server
  showed a screen that no longer moved, for as long as the app ran. A
  bridge that has said nothing for 40 seconds is now asked whether it is
  there, and a connection nothing answers on within 20 seconds is let go
  of and made again. What the app says to a server is also written by a
  thread of that connection's own: a server that stops taking what is
  sent no longer holds up typing in the app's other tabs.
- **Tabs on a server come back as soon as the PC wakes.** After the PC
  slept, a tab whose connection had gone could wait up to a minute before
  the server was asked again, because the tries made while asleep had
  already stretched the wait. Waking is now noticed, and the server is
  asked at once.
- **A server given a second kind of host key is not reported as
  changed.** The app remembers one key for each server. A server first
  met by its RSA key and later given an Ed25519 key beside it showed the
  newer one, and the app said the server's key had changed. The app now
  remembers which kind of key a server is known by and asks for that kind
  first, as `ssh` does.
- **An SSH key path that is not a file no longer hangs every
  connection.** With the key in the settings pointing at a named pipe or
  a device, reading it never ended, on the one thread all SSH connections
  are made on. Only a plain file of up to 1 MB is read now, and the error
  says what the path is instead.
- **Two servers that share one home folder no longer end each other's
  tabs.** Where an account's home is kept on a file server and mounted on
  several machines, the bridge on each machine kept its doors, its key and
  its lists in the one shared folder. The second machine to start took the
  first one's doors for leftovers and deleted them, wrote its own key over
  the first one's, and read the first one's running tabs as tabs of its
  own that had ended. Each machine now keeps these in a folder of its own
  (`run-` and a few letters made from the machine's id), beside the
  programs they share. A bridge already running in the old folder is used
  until it ends. Taking the bridge off one such machine while it runs on
  another is refused, with the reason.
- **One tab on a server that stops reading no longer freezes the others.**
  On a machine with the bridge, everything the app said to it was handled
  by one thread: a program that did not read what was typed into it (it
  was stopped, or busy), or a tab opening in a folder on a file server
  that had gone away, held that thread. Every other tab of the app on
  that machine stood still, and after a minute the app was taken for gone
  and its connection was cut. What is typed now goes to each tab on a
  thread of its own, and a tab opens on its own thread. When a program
  has left more than 8 MB untaken, what is typed after that is dropped
  and the app is told, so it is not taken for sent.
- **Connecting to a server just as its bridge was leaving no longer
  fails.** The bridge's resident process leaves a little after the last
  app has gone. An app that connected in that moment was let in and then
  lost its connection at once. The process now decides to leave and stops
  taking apps in one step, takes its doors away first, and an app that
  finds it leaving starts a new one.
- **The first command of a tab on a server waits for the shell's prompt.**
  The line that goes into the folder and starts the AI was typed the
  moment the shell was started, while it was still reading the account's
  start-up files. It showed twice on the screen, and a start-up file that
  asks a question took the line as its answer, so the AI never started.
  With the bridge, the line is typed once the shell is at its prompt (a
  start-up file that waits for a single key is not taken for one);
  over plain SSH, once the server has said something and gone quiet.
- **A lead is no longer woken every ten minutes about the same idle
  worker.** A worker that ended its turn without reporting was raised to
  its lead again every ten minutes for as long as it sat there, which a
  worker that wakes by itself, or one you are talking to, does all day.
  It is now said once. It is said again after the lead has told the
  worker something and the worker has stopped without reporting on that.
- **A report that arrives after its assignment was given up on reaches
  the lead.** When a worker's tab looked gone, or the lead stopped it, and
  the worker reported afterwards, it was answered "already reported" and
  what it had found was dropped. The lead is now handed the report as a
  note, once; the task stays as it was left.
- **A job whose lead is gone is said to you.** When the tab leading a job
  was closed, or the AI in it ended, the job stayed open and its workers
  went on reporting to nobody, with nothing on screen saying so. After two
  minutes you now get one notification naming the job, with what to do.
- **"Tell me when it is done" for a tab on another desk arrives when it
  is done.** A tab's notification (and "also when it stops to ask") was
  held until its desk was brought to the front, so it arrived after you
  had already gone to look. It is now sent when it happens, with the
  tab's name and the opening of its answer. The reply link is added only
  for tabs of the desk in front; the desk's own automation (`on_done`
  and the rest) still runs when the desk is back in front, as before.
- **Ctrl, Shift and Alt with the arrow keys reach the program.** Ctrl+Left
  arrived in a tab as a plain Left, so a shell did not jump a word, an
  editor did not select with Shift+arrow, and an AI CLI that switches on
  Alt+arrow did nothing. The arrows, Home, End, Page Up and Down, Insert,
  Delete and the function keys are now sent with their modifiers, spelled
  as terminals spell them (`ESC [ 1 ; 5 D` for Ctrl+Left). Alt+arrow is
  sent that way too, where it used to be an Escape followed by the arrow.
  The Ctrl and Alt buttons of the phone's key row now apply to those keys
  as well.
- **The arrow keys in a full-screen program that asks for its own.**
  A program that puts the cursor keys in application mode (vim, less, some
  file managers) is now sent the arrows, Home and End in that mode's
  spelling. Sent the ordinary one, some of them took an arrow for Escape
  and a letter.
- **A program that asks for the terminal's colours is answered.** An AI's
  CLI set to follow the terminal's theme asks its terminal for the text
  and background colours as it starts. The question went unanswered, so
  the CLI waited and then guessed, and on a light theme drew itself for a
  dark one. The tab now answers with the colours of the theme in use: in
  tabs on a Mac, on Linux and on a server. In a tab on this Windows PC
  the question is taken by Windows before it reaches the app, as before.
- **Closing a tab on a Mac or Linux hangs up before it kills.** The
  programs in a closed tab were killed outright, so a shell lost the
  history of that session and an AI's CLI had no chance to put its
  session away. They are now sent the hangup a closing terminal sends,
  given up to 0.3 seconds, and only what is still running then is killed.
- **A screen redrawn by a full-screen program is shown whole.** Programs
  that redraw the whole screen (the AI CLIs do, many times a second) ask
  the terminal to hold what they write and show it all at once. The app
  showed each piece as it came, so a phone saw a flicker of half-drawn
  screens, and the state shown for a tab could be read off a screen that
  never was. Output between "hold" and "show" (`CSI ? 2026`) is now put
  on the screen in one step, however the request is cut up on its way and
  whether or not it is sent with other modes; a program asking whether
  the terminal can do this is told that it can, and whether it is doing
  so now. A question the program puts to the terminal in the middle of a
  picture (where the cursor is, what the terminal is) is answered at
  once: what is held is shown up to the question. A picture never said
  to be whole is shown after one second, or when the program ends.
- **A key held down repeats on a Mac.** Holding a letter in a terminal
  typed it once: macOS shows a menu of accented letters for a held key
  unless a program opts out. The app now opts out for itself the first
  time it starts, if that setting was not already made. To have the accent
  menu back, run `defaults write` for the app with
  `ApplePressAndHoldEnabled -bool true`; the app does not change it again.
- **Merge merges the commit you were looking at.** The Merge button on a
  pull request merged whatever the branch held at that moment. A commit
  pushed after the checks were read as green was merged with them, unseen.
  The button now names the commit the panel shows, and GitHub refuses the
  merge if the branch has moved; read it again and press once more.
  `shikisha.github_pr_merge` takes the same as `{head = sha}`.
- **The server's browser no longer says it is a robot.** A browser run
  without a window calls itself `HeadlessChrome`, and many sites answer
  that with a refusal or a puzzle. The server version's pages now call
  themselves Chrome, as the same browser with a window does. Where a tab
  sets its own user agent, the rest of what a browser says about itself
  (`Sec-CH-UA`, `navigator.userAgentData`) is now sent to match it on
  the server too; before, it was dropped there. In the window app, a user
  agent naming a Mac or Linux was announced as Windows beside the name;
  the system announced is now the one in the name.
- **A phone left on the page stops knocking on a PC that is off.** When
  the line to the PC dropped, the page tried again every second and a
  half for as long as it stayed open. Each try in a row now waits twice
  as long, up to half a minute, and a page that is not on screen waits
  until it is looked at again and then connects at once.
- **A phone on a slow line no longer has everything it missed kept for
  it.** Pictures of a page being relayed, and the board's state, were
  queued for each phone without limit. A phone that fell behind (in a
  pocket, on a bad signal) made the app hold all of it, and when the line
  came back it was shown the page as it had been minutes before. A phone
  is now sent only the newest picture, and one more than 300 state
  messages behind is disconnected; its page connects again and takes the
  board as it is now.
- **DevTools that stop reading are let go.** What a page said to its
  DevTools was kept in memory until DevTools read it. With DevTools left
  open in a tab that had gone to sleep, a busy page could fill memory
  without end. DevTools more than 64 MB behind, or taking nothing for
  thirty seconds, are now disconnected; open them again to go on.
- **A page cannot open windows without end.** The pages of one browser
  tab could open any number of windows over it, each a whole page with
  its own process. Past eight open at once, the next is refused.
- **A link that opens in a new tab, in the server's browser.** On the
  server version, a `target="_blank"` link or `window.open` did nothing
  that anybody could see: the new window was made where no screen shows
  it and stayed running. For a page that is a tab, the address now opens
  as a browser tab in the same folder, beside the page that asked, kept
  like any tab until it is closed. It comes to the front when a press on
  the page opened it; one a script opened by itself is added without
  taking the screen. The new tab is the window itself, taken as it
  stands: it is not fetched a second time, it is still the window its
  opener opened (so a sign-in that hands its result back to the page that
  started it completes), and what was posted into it is there. It shares
  its opener's storage, private or not, and uses the same browser profile
  and user agent. A window opened blank and sent to an address a moment
  later (how many sign-ins start) is followed to that address. Each
  window gets a tab of its own, even when another tab already shows that
  address, and only the tab made for a window takes it. A window that
  closes itself (the last step of a sign-in does) takes its tab with it.
  A private tab's window stays open after the private tab is closed, and
  the private storage goes when the last of them does. A page that opens
  windows without end is stopped at six a minute. When the app is
  started again, the tab is opened afresh at its address, like any tab.
- **The git column follows a commit or checkout typed into a terminal.**
  It read its folder again only when an AI tab there finished work, so
  after `git commit` or `git checkout` in a plain terminal it went on
  showing the folder as it had been.
- **Stopping a clone, or a git that took too long, stops all of it.** Only
  git itself was ended; the programs it had started -- the one talking to
  the server, the one unpacking -- went on, writing into a folder that
  was then removed or holding the repository's lock for the next command.
- **A pull request with more than a hundred checks, reviews or comments
  is read whole.** Only the first hundred of each were read: a failing
  check past the hundredth was counted as passed, and a pull request
  reviewed many times showed the decision it had long ago. Commit
  statuses were cut at thirty.
- **A tab that did not pick up its mail is told again.** A tab was told
  once that mail from another tab had arrived; when an AI lost that line
  (a busy screen, its memory of the turn cut down) the mail sat unread
  for good -- a report nobody collected, a reply nobody read. Unread mail
  is now pointed out again after fifteen minutes, three times in all.
- **Work handed to a new Codex tab is no longer typed into Codex's
  "Update available" question.** A tab the app opens for another AI
  (`open_ai_tab`) is typed into as soon as it is up, and when Codex opened
  on that question the Enter answered "update now": Codex updated itself
  and the work was lost. Such a tab now starts without the question. A
  Codex tab you open yourself still asks.
- **A `.cmd` or `.bat` in a folder with a space in its name starts with
  its arguments.** Given an argument that also had a space, the tab said
  the first word of the path "is not recognized as a command" (for
  example a tool installed under `Program Files (x86)`).
- **Tapping a notification on a phone opens the tab it is about.** Unless
  the tab was set to send a reply link, the tap opened the board wherever
  it was last left, and the finished tab had to be found by hand.
- **When the SHIKISHA bridge cannot be put on a server, the reason is
  said.** A full disk and a home folder that programs may not run from
  (`noexec`) both ended as "did not run there". Each is now said as what
  it is, with how much room is needed.
- **The server gets its browser back after the browser dies.** When the
  server's Chromium crashed or was killed for the memory it used, every
  page opened afterwards failed until the server was restarted; a new one
  is now started for the next page. And a Chromium left running by a
  server that was killed no longer keeps the next start from opening
  pages: it is found and ended first.
- **A WSL distribution installed while the app runs is recognised.** The
  list of distributions was read once at start, so a tab in a new one did
  not follow its folder until the app was restarted; and on machines
  where `wsl.exe` answers a program with an empty list, none was known at
  all. The list is read again when a new name appears, and from the
  registry when `wsl.exe` says nothing.
- **Stopping the server lets it finish properly.** `systemctl stop`,
  Ctrl+C and a closed terminal used to end `shikisha-server` where it
  stood: AIs set to go on while it is away were ended with it, a MicroVM
  was not paused, and what was on screen was not written down for the
  next start. It now leaves the way Quit does. Started under `nohup`, it
  still ignores the terminal closing.
- **Conversations on a Mac reached over SSH can be searched and read
  without the bridge.** The commands used in its place asked `stat` and
  `base64` for options only the Linux ones have, so on a Mac they found
  nothing. Applying a change from the git panel on such a server had the
  same trouble on older macOS.
- **A server that was paused no longer drops every connected app as it
  wakes.** The SHIKISHA bridge on a server counted the time the machine
  slept or was paused as time the apps had said nothing, cut every line
  on waking, and could leave before the app came back. That time is no
  longer counted.
- **The editor no longer rewrites a file's line endings.** A file that
  ended some lines with CRLF and others with LF was shown as changed the
  moment it was opened, and saving it gave every line the ending of the
  first one. Now each line keeps its own ending, a line you type takes the
  ending most of the file uses, and undo puts back the endings it removed.
  A CRLF Markdown file edited in the visual editor also stays CRLF.
- **The git panel's ✨ no longer stays on "The AI is writing the message"
  for good.** The message the AI wrote was lost when the settings were
  saved while it wrote, which happens on its own, for example when a new
  worktree is named. It was also lost when automation was off: turning
  automation off left the AI's answer unread. Turning automation off now
  leaves what a person pressed running. The emergency stop (Ctrl+B x) still
  stops it, and the button then says it was stopped. The same goes for the
  ✨ that writes an issue or a pull request.
- **The editor no longer calls unsaved typing saved.** Text typed while a
  save was on its way was marked as saved, and text typed while a file was
  being read again was replaced. Both are kept now, and a second Save
  pressed while one is running waits its turn.
- **A stored password is typed only into the page it belongs to.** It is
  written from where the page's own script cannot reach, the address is
  checked again at the moment of writing, a field inside another site's
  frame is refused, and a password prompt (Basic auth) is answered only for
  the secret's own site. A secret allowed for part of a site cannot answer
  a password prompt: allow the whole site for that.
- **Removing a working folder no longer forgets other working folders.**
  Folders on a drive or share that was away at that moment lost their git
  record. A making that failed no longer removes a working folder that was
  already standing under the same name. A working folder with submodules is
  checked for work that exists nowhere else before anything is closed.
- **The phone's Send gives the text back when it could not be sent**, and
  says so. A line to the PC that has gone quiet is dropped and reconnected,
  instead of showing the last screen as if it were live. A phone that only
  reconnected no longer takes the terminal's width from the person typing at
  the PC. The page works again on iPhones older than iOS 16.4.
- **An SSH tab left idle is no longer disconnected after an hour.** A
  sign-in the server refused is not repeated in the background, which could
  get the address banned; restarting the tab tries at once.
- **Ctrl+C and other Ctrl keys work on keyboards laid out for other
  scripts** (Russian, Korean, Greek). Ctrl+Space and Ctrl+[ are sent, and
  the characters typed with AltGr are typed.
- **A commit with slow hooks is no longer stopped at 20 seconds.** The git
  panel no longer collides with an AI's git over the index lock, shows a
  branch's open pull request when a newer one was closed, and does not call
  checks passed when more of them exist than it read.
- **A timed prompt runs once on the day the clocks change**, and work handed
  to another AI survives a restart of the app.
- **Pasted text cannot run itself.** Text that carried the terminal's "end
  of paste" mark was typed, and run, past that mark.
- **On a Mac and on a server, deleting a file says that it cannot be
  undone**, which is what happens there.

## [0.30.1] - 2026-11-10

### Fixed
- **0.30.0 did not come out for Windows; this is it.** One of the tests
  the Windows build runs waited for a terminal that never started, because
  it did not answer the terminal's question of where the cursor is. The
  test now answers as a tab does. The app itself is the same as 0.30.0,
  and everything listed under 0.30.0 is in this version.

## [0.30.0] - 2026-11-10

### Added
- **A new issue can follow the repository's issue template.** When the
  repository has templates in `.github/ISSUE_TEMPLATE` (or its owner keeps
  them in a repository named `.github`), "New issue" asks which one first,
  the way GitHub's own page does, and offers "No template" when the
  repository allows blank issues. A form (`.yml`) shows its fields; a
  Markdown template (`.md`) starts the description. The template's title
  start, labels and assignees are put on the issue. The ✨ writes the fields
  from the notes above them: only what the notes say, a choice only from the
  template's options, and a required field the notes did not cover is named
  before anything is made. The issue's description is written the way
  GitHub's page writes it from the same form. A repository without templates
  works as before.
- **Images and videos can be attached to an issue, a comment and a pull
  request's description.** Paste or drop one into the box, or press "Attach
  images or videos" under it (on a phone too). It goes on GitHub the way a
  paste into GitHub's own page does, and its link goes where the cursor was.
- **The ✨ only fills in.** A title, a field, labels or people somebody wrote
  or chose stay as they are, and "Put back what was there before the AI"
  returns the whole form to how it was when ✨ was pressed.
- **You are told when a pull request's review or CI comes back.** After a
  push, a row on a pull request says "awaiting review" while a reviewer is
  expected (one asked for, or a bot that reviewed it before), then "3 to fix"
  (findings not yet given to an AI) or "no findings"; "CI running" and "CI
  failed" likewise. When the review comes back -- findings or none -- and when
  CI ends, the desk's default destination is told, and with the window open a
  message appears with the button that hands the findings or the failure to
  an AI. A failed check is named by its workflow, as GitHub names it
  ("lint / check"). A reviewing bot does not mark its own threads resolved,
  so once it puts its 👍 on the newest commit, its threads on code changed
  since are neither counted nor handed to an AI again. A bot that finds again
  what its open thread already says posts nothing new and gives no 👍; its
  round ends when its 👀 goes, or when its summary comment stops changing
  with no 👀 up, and its open threads are what it found. Turned on or off per
  project, under "Review and CI notifications".
  The rows of every desk are watched, and GitHub is asked one question per
  repository, more often only while something is awaited, and never once
  little of the account's hourly allowance is left.

### Changed
- **The global "Notifications" settings are now called "Phones",** which is
  what they are: registering the phones that receive notifications. Where a
  desk's notifications go is still the desk's "Notifications", which links
  to it.

### Fixed
- **Pressing "Have the AI answer the review" or "Have the AI fix the failed CI"
  a second time hands over what is new.** Before, a tab already at the work was only brought
  to the front, and the new review comments or failed checks went nowhere.
  Now they go to that tab: at once when it is waiting, after its turn when it
  is busy. What was handed before is not handed again, even when nobody marked
  the thread resolved on GitHub; when there is nothing new, the git column says
  so. With the tab closed, what is still open is handed to a new one, which is
  told some of it may already be done.
- **Labels past a repository's hundredth are offered on a new issue.**

## [0.29.0] - 2026-11-09

### Added
- **The app notices when it stops responding.** When the app's work or its
  window does not respond for 20 seconds, the app writes that down, and says
  for how long once it responds again. On Windows it also keeps a record of
  where it had stopped (a dump, in `logs/dumps`; the newest 8 are kept). A run
  that ended while it was frozen is told at the next start, in the bar at the
  top, with where the record is. Nothing is sent from the PC.
- **Gemini CLI can be spared asking about every new worktree.** Gemini CLI
  asks whether to trust a folder the first time it starts there, and asks
  again in every new worktree of a project it already trusts. When a worktree
  is made in such a project, the app asks once whether it may write the same
  yes into Gemini CLI's own list of trusted folders for each new worktree from
  then on. A project Gemini CLI does not trust is never written. The answer is
  kept under Settings > AI agents > Trusting new worktrees.
- **Notifications turned off in Windows are pointed out.** Under "Show
  notifications on this PC", the settings say when Windows will not show them
  -- notifications off for the whole PC, off for SHIKISHA-TERM, or off by the
  administrator -- with a button to Windows' notification settings.

### Changed
- **The list of existing tabs for an empty pane opens in the folder of the tab
  beside it**, and its way back climbs to that folder's project and then to
  the top, instead of starting at the top every time.
- **The reader (📖) is on the window too, not only on a phone.** A full-screen
  AI CLI keeps no scrollback, so a long answer cannot be selected past the
  rows on the screen. 📖 stands over the right edge of every AI tab whose CLI
  keeps a record of the conversation, in the same place on the window and on
  a phone, and shows the conversation as text that can be scrolled, selected
  and copied (selecting copies it, as on the terminal). On the window it
  covers only the pane it reads, and Esc closes it. It reads the tab's earlier
  conversations too, the way the conversation panel does, and a tab whose
  conversation has not been identified yet no longer says it cannot be read.
  A shell has no 📖 on a phone any more.
- **A list is copied as it is laid out.** Text selected over a list, in the
  reader or anywhere else on the board, keeps its numbers and bullets when it
  is copied, and an item inside another is set in by half-width spaces as far
  as the words of the item it is in. An AI's answer nests its lists the way it
  writes them, and a numbered list that carries on after a blank line keeps
  its numbers.

### Fixed
- **An AI asked for work it finishes later is heard to the end.** An AI that
  ends its turn while helpers or commands it started are still running ("waiting
  for the review; I will go on when it ends") no longer has those words passed
  on as its answer. The tab that asked is told them as what it has said so far,
  marked as still working, and what the AI says once that work is over reaches
  the asking tab's inbox as its answer. Before, the ask ended at the first words
  and the report that came later went to nobody.
- **A tab on a desk that is not in front is told of its mail.** When another
  tab's answer, or a command's output, reaches the inbox of a tab on a desk
  the person has switched away from, that tab is told at once, as a tab in
  front is. A job whose tabs are on such a desk goes on being tended: its
  workers are no longer taken for closed, and stopping the job stops them.
  An answer that is held up by work behind a tab's prompt has the reason
  written to the log every ten minutes, with the processes that hold it.
- **A job's lead or worker finds the reply to its own ask in its inbox.** A
  reply that came after the call it was asked on goes to the asking tab's
  own inbox. A tab leading a job, or working on one, read only the job's mail
  with `shikisha inbox`, and was told of mail it could not find. It now reads
  its own first, then the job's.
- **Mail is pointed out again when the line about it did not get through.**
  When the line telling a tab it has mail cannot be typed into it (its
  terminal on another machine whose connection dropped), the tab is told
  again once it can be. Mail handed over to a wait whose caller had already
  gone, and not dealt with for two minutes, is pointed out too: before, it
  and everything after it in that inbox went untold until the tab read its
  inbox by itself.
- **A tab whose name is left blank is no longer started anew by every save of
  the settings.** A tab an AI added without naming it was written with an
  empty name, and was taken for a different tab than the one running each
  time the settings were saved. A blank name is now no name: the tab is
  called after its command, and is left running as it is.
- **The app no longer grows by every script a page answers.** Each script
  the app runs in a page is answered, and an answer that came in while
  something else was being waited for was kept for good -- also the many
  nobody waits on. A day of them, a quarter of a million, was copied through
  every look at the window's events, until one copy of 163 MB, on a machine a
  build had run out of memory, ended the app. An answer nobody is waiting
  for is now let go of after a minute.
- **An allocation too large for the reserve is written down as it happens.**
  When Windows refuses the app more memory than the memory it keeps aside for
  a shortage, the app still ends, but how much was asked for is written to
  `memory.log` first, and the next start's account of why it ended says so.
- **What a person said to Claude Code is shown once.** Newer versions of
  Claude Code also write down each message as it went to the model. Read as
  part of the conversation, every line a person typed showed twice in the
  conversation panel, and lines nobody typed ("Tool loaded.", a stop hook's
  reason) showed as the person's. These copies are now left out there, in
  naming folders after their requests, in the first request that titles a
  conversation in the search of all conversations, and in the request whose
  `<@name>`s say which tabs a lead may ask. A request sent with a picture
  pasted beside it is read there too, where before it was passed over, and
  the CLI's note that a request was interrupted is not taken for one.
- **A message that did not go in is sent again.** An AI tab with a long
  conversation behind it could take the Enter at the end of a pasted message
  as a new line, and the message sat unsent in its input box. When nothing
  starts after a message is sent, the screen is still and the message is
  still in the input box, Enter is pressed again, up to twice. Anything typed
  meanwhile stops this.
- **An answer reaches the inbox when the AI that asked stopped waiting.** An
  AI that asked another tab with a time limit of its own (`timeout 40 shikisha
  ask_tab ...`) kept the line it asked on open after it had gone, and the
  answer went down that line and was lost. The answer now goes to the asking
  tab's inbox. On a desk with no Lua of its own, saving the settings also no
  longer stops the watch over tab states and waiting asks.
- **No console window flashes up** when the app checks a worktree with git,
  checks its version for a bug report, or reads an AI CLI's `--help` for the
  settings. With Windows Terminal as the default terminal, each came to the
  front for a moment and took the keyboard.
- **The memory kept aside for a shortage is kept for the app.** It was given
  back to Windows the moment an allocation was refused, and whatever was
  growing fastest -- often another program -- took it first. Refused
  allocations are now answered out of it, and each shortage it rides out is
  written down.

## [0.28.1] - 2026-10-14

0.28.0 came out for Linux only. On Windows, this is the first version with
everything listed under 0.28.0.

### Fixed
- **A terminal kept on a Linux machine ends when it is stopped, even just
  after it opened.** Stopping one sends its program the hangup, and bash
  takes that hangup in a handler it acts on a moment later. A program bash
  had just become (`exec`) in that moment never heard of it, and went on
  running with its terminal reported as ending. What is still there two
  seconds after the hangup is now killed outright, with every process of its
  session.

## [0.28.0] - 2026-10-14

### Added
- **An AI tab can run as another Claude Code or Codex account.** Under
  "Settings → AI accounts", "Add account" makes an account, and "Sign in"
  opens a tab as that account, where the CLI asks for the sign-in in its own
  screen; this app never sees a password or a token. In an AI tab's settings,
  "Account" chooses which one the tab runs as, and a tab given another
  account starts again as it. The CLI is installed once: each account is a
  settings folder of its own, and conversations, skills, commands and plugins
  are shared with your usual sign-in, so a conversation had as either account
  is found, resumed and searched as always. Settings start as a copy of your
  usual ones. Each tab's usage line reads the allowance of the account it
  runs as. An account's folder is kept in this PC's own data folder, which
  nothing syncs, so each PC signs in by itself. "Delete" is refused while a
  tab runs as the account (or a desk kept in a file of its own names it);
  otherwise it removes the account's folder and sign-in, and moves its
  conversations and what was typed as it to your usual sign-in's. A tab
  whose account is gone from the settings waits, saying why, rather than
  running as somebody else. Accounts are for tabs on this PC; a tab on a
  server or a MicroVM runs as that machine's CLI is signed in. A
  `CLAUDE_CONFIG_DIR` or `CODEX_HOME` you set yourself is now where hooks,
  skills, records and the allowance are read from.
- **A conversation carries on with another AI, or another account, in a new
  tab.** "Continue with another AI…" in an AI tab's right-click menu (a long
  press on a phone), on its usage-limit notice, and beside "Resume" on a past
  conversation opened from "Every conversation", opens a dialog listing what
  the folder can start: this PC's AIs and the accounts added for them, a
  server's own, a MicroVM's. The chosen one opens in a new tab in the same
  folder, told where the old conversation's record is and asked to check
  where it stopped before going on. "How much it reads first" chooses
  between "From the end (recommended)" and "All of it, first". For a CLI
  whose record cannot be found, the last part of the old tab's screen is
  passed on instead. The old tab is left as it is.
  The new tab opens on the desk the dialog was opened from; if the desk in
  view, the tab, its folder or the chosen AI changed while it was being
  prepared, nothing opens and the dialog asks to be opened again. A folder of
  the same path on another machine is not used in place of one on this PC.
  If you type into the new tab before it is ready, your words are kept and
  the request to carry on is not sent. Opening the dialog no longer wakes a
  paused MicroVM: its record is looked for only once you press "Start in a
  new tab".
- **A prompt is handed to an AI at set times, from a form.** "Settings →
  Scheduled prompts" → "+ New scheduled prompt" takes a prompt, where it
  goes and when, with no script. "A new tab each time" opens a tab with the
  chosen AI in a folder and starts a fresh conversation; with "Close the tab
  when the AI has answered" ticked, the tab is closed afterwards, unless
  somebody typed into it or it is on screen. "A tab that is open" sends the
  prompt to an AI tab and carries on its conversation. It runs on days and a
  time, every hour at a minute, or at an interval, by this app's clock;
  nothing is registered with Task Scheduler or cron, and nothing runs while
  the app is closed or the PC sleeps. A time that went by is run once if no
  later than "Run late by up to". A run is skipped, with the reason, when the
  last one has not been answered, when the tab is busy or somebody is typing
  in it, or when the prompt's desk has not been opened since the app
  started; a prompt runs in its own desk whichever desk is on screen. A run
  waits 6 hours at most, and the emergency stop ends runs still waiting.
  "History" lists each run with how it went ("Answered", "Skipped", "Missed",
  "Not run", "Cut short") and the AI's answer, read from the conversation's
  record. "Run now" runs the prompt as saved. A tab a prompt goes to shows
  its next run as "⏰ 09:00". All of it works from a phone too.
- **Automation scripts run by the clock.** A hook can be named after a time
  the way the others are named after an event: `at_0900`, `at_weekdays_0900`,
  `at_weekends_1000`, `at_mon_0900` … `at_sun_0900`, `every_30m`,
  `every_2h`, as a file in an automation folder or a function in a script. In
  a tab's script it runs for that tab; in a desk's or the program's, once for
  no tab. The app keeps the time itself, so nothing is left on the machine.
  A time missed while the app was closed or the PC slept is run once if
  within an hour, otherwise written to `logs/hooks.log` as missed; an
  `every_` hook runs once on coming back, not once per missed time. A restart
  does not run one twice, and nothing runs while automation is stopped. A
  tab whose automation runs by the clock shows when it next runs, as
  "⏰ 09:00".
- **Codex signs in on a MicroVM from another device.** Codex's own first run
  waits for a browser on the machine itself, which a MicroVM does not have.
  The sign-in step on a MicroVM checkout now runs `codex login --device-auth`
  in a tab of its own and shows it, with "Copy the code" beside the one-time
  code and the address to open on this PC. A profile names its command for
  this as `login_on_linux`. "Sign in in the terminal" puts the step away with
  the terminal in front, and the step goes on by itself once the machine says
  the AI is signed in. A worktree waiting for the sign-in has "Open the
  sign-in step" and "I have signed in" on its row. Once signed in, the
  sign-in tab is taken off the desk, and the AI's own tab, if nobody has used
  it yet, starts again with its conversation.
- **See the tokens Claude Code and Codex used on this PC, and what they
  would cost by the token.** "Settings > Tokens and cost" reads the CLIs' own
  conversation records, the accounts added under "AI accounts" included, and
  shows for a period ("Last 7 days", "Last 30 days", "Last 90 days", "Last
  year") and an AI the totals (input, input read from and written to the
  cache, output, calls to a model), a bar for each day, and lists "By model",
  "By folder" and "Latest conversations". Archived Codex conversations are
  counted too. The cost is "Cost at API prices": what the same tokens would
  cost bought through each maker's API at its published prices, each Codex
  variant at its own price, with a long prompt's higher rate, Claude's fast
  mode and US-only processing priced per call. A subscription does not bill
  this way. Calls to a model with no known price are counted, left out of the
  cost, and the card says how many. The first look reads every record and
  takes a while; after that only what was added is read, and "Read again"
  reads once more. Records that could not be read are said and tried again.
  The counts are kept for a little over a year, even after a CLI deletes its
  own records. Servers and MicroVMs are not counted.
- **An AI that asked another tab is told when you stopped that tab's turn,
  or gets the answer to what you said instead.** When you refuse the asked
  tab's request at its dialog ("No, and tell Codex what to do differently")
  or press Esc, `ask_tab` no longer hands back what the tab had said on the
  way as its answer. If you then give the tab other words, the asking AI gets
  what the tab answers to them. If you leave it, the asking AI hears the new
  `STOPPED` state, is told that the person stopped the turn, and is told to
  ask you whether to ask again. Only words you typed yourself are followed:
  another ask, a script, a scheduled prompt or an orchestration's brief put
  into the same tab ends the stopped ask instead, so their answer is never
  passed off as the answer to it.
- **The settings can be searched.** The column of settings screens has a
  "Search the settings" box at its head. While it holds words, the column
  lists every setting on every screen that matches by its name, its line of
  explanation, its card or its screen. Pressing one opens its screen with the
  setting brought into view and lit for a moment. Enter goes to the first,
  Esc clears the words, and "No setting says that." is shown when nothing
  matches.
- **A tab's menu copies its reference.** The menu of an AI, terminal or page
  tab -- in the list and in the strip, held on a phone -- has "Copy this tab's
  reference", which copies its `<@id>` for pasting where the @ list in the
  input is not: another tab's prompt file, a chat, an issue. Before, the @
  list was the only way to get it.
- **A tab that answered while you were elsewhere is marked unread.** A tab
  that finishes, asks something or hits a limit while another tab is in
  front (or while it is in no pane of a divided screen) shows its name in
  bold with a small mark beside it, in the list and in the strip a phone
  sees. The mark goes when the tab is brought to the front. Before, the blue
  dot kept saying a tab had answered after the answer was read, so with many
  tabs nobody could tell which answers were new.
- **Phones can be told only while you are away from the PC.** A phone among
  a desk's notification destinations has "Only while I am away from this PC".
  Away is when the PC's screen is locked, or nothing has been typed or moved
  on it for 3 minutes; sitting at it, you have the PC's banner already. Where
  the system cannot say, the phone is told as before. A phone set up before
  this is told always, as it was, and Test still sends at once.
- **An AI answers a pull request's review.** "Have the AI answer the review"
  in the git panel's ▾ reads the review threads nobody has marked resolved --
  each with its file, its lines, whether the code under it has changed since,
  and who said what in order -- and opens an "Answer review" AI tab in the
  branch's folder with them, the same way a failed CI is handed over. The AI
  fixes what the reviewer is right about and commits without pushing, and
  asks you about questions and anything it disagrees with; replying and
  resolving on GitHub stay with you. The prompt is the project's own,
  editable under "Answering a review" in the settings beside the CI one. A
  branch with no open pull request, or one with no open thread, says so.
- **Notes on the lines of a change go to an AI together.** A line of a change
  opened from the git panel has a menu (right-click, held on a phone) to
  write a note for the AI on it, as a document's paragraph has. The line
  numbers are the file's as it is now, so the AI reads the line the note
  means; select several lines first to note all of them. The notes are drawn
  under their lines and handed to an AI tab by the same bar as a document's.
  Before, a change could hand only one `path:line` at a time to the input.
- **A terminal's history can be searched from the board, on a phone too.**
  Ctrl+Shift+F in a terminal tab, or "Search this terminal" in the tab's
  menu, opens the board's search bar over the terminal (not Ctrl+F alone,
  which programs in a terminal use themselves). It looks through everything
  that has gone by, brings the newest line holding the words to the middle
  of the view and marks it. Enter goes to the newer match, Shift+Enter to the
  older one, and Esc closes the bar and puts the view back at the newest
  output. Before, a terminal could be searched only in copy mode from the
  PC's keyboard, and not at all from a phone.
- **"Save diagnostics" for a bug report.** Settings has "Save diagnostics"
  beside "Report a bug". It saves the app's log, the crash log, how the last
  run ended and what an update was doing as one zip, where you save things,
  and sends nothing anywhere. In the zip, keys, addresses, links to anywhere
  but this machine, mail addresses, the home folder and your user name are
  hidden, and the words of the AIs' conversations are left out. The message
  after saving counts what was hidden and says that folder and branch names
  are still in it, to look inside before attaching it. It works from a phone
  too.
- **A whole folder can be searched for every place the words are, and a file
  opened by a few letters with Ctrl+P.** "Inside" in the file list's search
  now lists every place the words are, grouped by file with the words lit;
  pressing a line opens the file at it. Buttons under the box choose "Match
  case", "Whole word" and "Regular expression", and "Files to look in" names
  the files to look in (`*.rs, src/**`) or leave out (`dist, *.min.js`). The
  files looked in are those git keeps and new ones it does not ignore. A
  search stops at 1,000 places and says so, and files over 4 MB are counted
  as not looked in. Ctrl+P (Ctrl+Shift+P in a terminal tab, whose programs
  use Ctrl+P) opens a file of the folder in view by part of its name: the
  letters need not be side by side (`rntm` finds `runtime.rs`), and
  `name:12` opens it at line 12. With nothing typed, the files opened there
  lately are listed. On a phone it is "Open a file" in the command palette.
  Both work in a folder on another machine, which says when the folder is
  not there. A file read again because somebody else wrote it keeps the
  place it was being read at.
- **A web page's notifications come as SHIKISHA-TERM's own, asked about once
  per site.** The first time a page in a browser tab asks to show
  notifications, the board asks "Allow notifications from this site?" with
  "Allow" and "Block" (a phone watching the board is asked too). The answer
  is kept per site. On Windows, an allowed site's notification shows as a
  SHIKISHA-TERM banner, headed with the site's name in front of the page's
  own title ("example.com: New message"), and pressing it brings that tab
  forward. A page decides the words, never whose they look like: the title
  and text are cut short, and the site's name is always put in by the app.
  The new "Site notifications" page in Settings lists the sites that asked
  and your answer, and "Remove" lets a site ask again. A notification a site
  sends only from its service worker is not shown.
- **The board says when a page's sound is not reaching the phone.** When the
  sound of a page watched from a phone cannot be taken, a notice "The page's
  sound isn't reaching the phone" stands at the top of the pane on the PC,
  with the reason and "Close", and the same words appear under the speaker
  on the phone, whose speaker goes back to off. It says to press the speaker
  again to try once more. Before, the speaker said it was on and nothing
  played, with no word of why.
- **Git Bash is one of the shells a tab can be.** On a PC with Git for
  Windows, the Command kind offers Git Bash beside PowerShell and the command
  prompt, the same three Basic > Default command offers.

### Changed
- **The ports panel says what each server is, and opens it where it said.**
  Each line now says the folder the server runs in and what it runs
  (`apps/admin · vite`), with the whole command on its tooltip, where it used
  to say only `node.exe`. A server that printed its address on a terminal as
  it started (`http://127.0.0.1:5173/`) is opened at that address, `https`
  included. One bound to `127.0.0.1` alone opens at `127.0.0.1` rather than
  `localhost`: a browser takes the two for different sites, and a server that
  checks cookies or a CSRF token turned the other one away. In a folder with
  Auto on, the AI that writes automatic names also names each server ("Admin
  console"), once per server; what it is sent is listed under Automatic names
  in the desk's settings.
- **After a run that did not close properly, AI tabs come back one at a
  time.** The first AI tab starts at once and each of the others waits five
  seconds after the one before, saying "Starting in turn". After two runs in
  a row that stopped within ten minutes of starting, every AI tab waits for
  you ("Waiting for you to start it") with a "Start now" button on its card.
  A waiting tab still starts as the conversation it was to carry, or a new
  one, as its launch meant. Terminals on other machines and model
  conversations start at once. Before, every AI CLI came back in the same
  second, a few hundred megabytes each -- after a run that ran out of memory,
  the surest way to run out again.
- **An AI is told when the app renames the branch under it.** When the app
  gives a worktree's drawn branch name (`mighty-gannet`) the name of the
  work, each Claude or Codex tab in that folder is told once, as it starts
  its next turn, that only the name changed and nobody switched branches.
  Before, the AI found the new name, took the branch to have been switched
  by somebody else, and could go off to work in a folder of its own. The
  hooks the app writes into each CLI's settings say this in their
  explanation, and a new version asks before writing them again.
- **A phone reaches the right panel from the top bar.** A ◨ handle in the
  top bar's right corner opens and closes the right panel, the way ☰ opens
  the left one, kept clear of STOP. The list of closed tabs stands beside +.
  Before, the panel came back by an edge strip down the right side, which
  lay over the end of the row of tabs and took presses meant for the closed
  tabs.
- **The 🖥️ for server versions appears once one is paired, and opens it.**
  The button beside the folder list used to stand on every PC and open the
  settings. It now shows only when a server version is paired, and a press
  opens that server's board in its own window ("Open the server version
  <name>"). With several, it opens a list of them, ending in "Manage server
  versions…", which leads to the settings page where they are paired and
  removed; right-clicking the button opens the same list. A long list
  scrolls, and a name is shown exactly as it is written. A list opened from
  a button at the foot of the window now opens above the button rather than
  over it.
- **The ports panel also lists a server whose starting shell has ended.** An
  AI that starts a dev server in the background runs it from a shell of its
  own, and that shell ends while the server goes on. Such a server is now
  listed under the tab whose folder it runs in, and in place of a tab's name
  its row says "Tab unknown (the shell that started it has ended)". Before,
  it was missing from the panel.
- **Clearer words when there is nowhere to send notifications.** The test
  notification with no destination set now says "There is nowhere to send
  notifications yet. Add one in Settings > <desk> > Notifications." in place
  of a pointer to config.json. The test notification itself reads "Test
  notification" with a line saying that, if you can read it, notifications
  reach you there.
- **A download's folder is written the way every other path is.** The
  downloads list shows a path in your home folder as `~/Downloads`. Before, a
  long path cut at the front could show its leading slash at the end
  (`Users/me/Downloads/`).
- **On Linux, a tab's Command kind offers this machine's own shell.** The
  Command choices and the command field's example ("e.g. /bin/bash") now
  name the shell in `$SHELL` (or `/bin/sh`). Before, they offered PowerShell
  there too.
- **The window goes as soon as you choose to quit.** Stopping the tabs and
  writing the record takes a few seconds, and the window stayed on the
  screen, gone black, while it did. It is now put away the moment Quit is
  decided.

### Fixed
- **An AI that asked another tab hears when that tab's turn failed.** A Codex
  turn the model would not take ended without an answer and read like any
  other end, so an AI that had asked with `ask_tab` waited for good. The tab
  now shows as failed, and `ask_tab` answers `FAILED` with the error -- also
  later, typed into the asking tab, when it had stopped waiting -- and the
  lead of a job hears of it at once. `refused: true` marks a request the AI's
  provider would not answer, which asking again with the same words will not
  fix. A tab at its usage limit answers `LIMIT`, and one whose reply cannot
  be found after it moved on answers `NOREPLY`. This works for tabs on a
  server or a MicroVM as well, and a reply ends where the person spoke
  again. A scheduled prompt whose AI failed this way ends its run with "The
  AI stopped with an error before it answered."
- **A MicroVM checkout made again after its machine was gone clones and
  installs.** Before, it still named the gone machine and had nothing to
  check out.
- **An AI that asked another tab hears its answer after you approve a
  request there.** When the asked tab stops at a question for you, the
  asking AI is told once, with the tab's screen, to tell you and end its
  turn. Once you have answered and the tab finishes, its reply is typed into
  the asking tab and left in its inbox like any other. Before, the ask ended
  at "waiting for approval", and what the tab went on to write reached
  nobody. A second question in the same turn is told again; the same question
  redrawn, with the cursor on another choice or wrapped at a phone's width,
  is not. When the tab's record says the turn ended while its screen still
  looks like a question, the reply is passed on.
- **A Codex tab reads as "Waiting for you" only at Codex's own approval
  dialog.** Codex is now taken to be asking only when its dialog ("Would you
  like to run the following command?", "...make the following edits?",
  "...grant these permissions?") stands on screen with its numbered choices
  under it. Before, a word such as "approve", "(y/n)" or "[y/N]" anywhere on
  the screen counted, so a review whose text said "approve or object" was
  answered "waiting for approval" within seconds, and quoting the dialog's
  own words did the same.
- **A scheduled prompt whose turn you stopped is booked as "Cut short".**
  Its run says "The AI's turn was stopped before it answered." Before, a turn
  stopped with Esc or a refused request was booked as "Answered".
- **A version an update put in place that stops twice while starting offers
  the way back.** After two starts in a row that neither ran two minutes nor
  closed properly, a message box asks, in your language, whether to go back
  to the version you used before. Yes puts it back and starts it, and the
  failed version is not offered again (a later one is); No tries it once
  more. Before, the way back was a button in the settings, which a version
  that vanishes as it opens never shows.
- **A removed device is shut out for good.** Taking a device's key away now
  changes the board's link, so the link it came in by (in its tab, its
  history, a bookmark) stops working, and it can come back only by scanning
  the new code on the PC. The other devices keep working. Its phone
  notifications stop too. With a fixed token written in the settings, the
  confirmation says the device can come back by that link and to change
  "Fixed token" to keep it out. Before, opening the old link again added it
  back as a new device without asking, and its notifications kept arriving
  with what the AI said.
- **Saved files survive a power cut, two writes at once and an antivirus
  holding them.** A power cut could leave the settings, the paired devices
  or the token empty. Each file is now written fully to disk before it
  replaces the old one, keeps that file's permissions, and is tried again
  for a moment while something on Windows holds it. The phone notifications'
  keys and registrations, the mark of a run in progress and the backup of an
  AI CLI's hook file are saved the same way.
- **The question dialog has a box to type in again.** Questions that asked
  for something new -- a new folder's name over SFTP, a picture's address or
  a note in the visual Markdown editor -- hid their box because the starting
  text was empty, leaving nowhere to type.
- **A browser's bar no longer covers INDEX or the settings form.** The
  browser's bar stayed drawn over the top of the board (and under the notice
  about a run that ended badly), hiding its first lines. It now goes away
  with the panes and comes back with them.
- **Dragging the window by its bar keeps the spot you grabbed under the
  pointer.** On Windows, the window started to move only after the pointer
  had travelled a few pixels, and from then on trailed the pointer by that
  much. A maximised window dragged off its bar is still restored by Windows
  under the pointer, at the same place along its width. The bar also stays
  above a dialog's veil, so a window with a dialog open can still be moved,
  maximised and minimised.
- **A question that comes up during the first-start setup waits until setup
  is done.** The question about the AI hooks could arrive at the same moment
  as the first-start setup and show half under its box, and Enter meant for
  "Done" could answer it unseen. It now stays hidden and cannot be pressed
  or take the keys until setup is finished.
- **Notices at the top of a pane no longer cover what is under them.** "It
  stopped with an error last time" and the notice about the page's sound
  were laid over the top of the pane, hiding a browser tab's address bar,
  its search row, the first lines of a terminal, the board and every panel
  (git, editor, files, issues). Everything now starts below the notices and
  moves when they come, go or grow taller. The bubble for the first steps
  keeps out from under them too.
- **A tab whose program is under a path with spaces survives the settings
  screen.** A project added with Git Bash as its default command runs
  `C:\Program Files\Git\bin\bash.exe`; saving the settings wrote that back
  cut at its space, and the tab no longer started. The command field shows
  such a program in quotes, and keeps it whole when it is typed that way.

## [0.27.0] - 2026-10-09

### Added
- **"Back to main" once a project's branch has gone in.** When the project's
  own folder (not a worktree, not a MicroVM) is on a branch whose pull
  request has been merged, the git panel's main button now reads "Back to
  main" (or whichever branch the work went into). It switches to that branch
  and pulls what went in. Before, the next step offered was Fetch, and getting
  back meant picking the branch from the list. Git still refuses the switch
  if uncommitted work is in the way. A worktree keeps its own next step,
  removing the folder.
- **An AI makes worktrees through the app, and can clear away the ones it
  made.** The SHIKISHA-TERM skill now answers to "make a worktree", "hand this
  off" and "clean up the worktrees". It points the AI to a guide of its own,
  `shikisha skill worktree`: make the folder with `worktree_add`, open an AI
  there with `open_ai_tab` and give it the work with `ask_tab`. That way the
  folder and the AI working in it are on your desk, never a bare folder that
  says nothing. A worktree an AI made wears an "AI" mark naming the tab that
  made it. `shikisha worktree_list` lists the desk's worktrees, with who made
  each and the tabs in it. `shikisha worktree_remove` deletes one an AI made,
  through the same removal as the folder's menu. It is refused for a worktree
  a person made, one with a tab still at work in it, and one with uncommitted
  changes. The branch and its commits stay, and tabs resting in the folder
  close with it. Both commands have rows of their own in the automation
  permissions. `open_ai_tab` options that arrive as text instead of a JSON
  object are now refused with how to write them. Before, they were dropped
  without a word and the tab opened in the caller's folder.
- **A worktree with no tab in it says what is left in it.** Its card shows
  how many changes are uncommitted and how many commits are not pushed (or
  "Nothing left in it"), and when it last moved. Once nothing uncommitted is
  left, the same line has "Delete completely", the removal from the folder's
  menu. The branch and its commits stay in the project.
- **A job's tasks fold away.** The arrow on a job's heading folds its tasks
  into one line that counts them by state. A press on that line unfolds them.
  What is folded is remembered on this screen only. Questions waiting on you
  are never folded away.

### Changed
- **A decision record drafted from a conversation reads the way MADR writes
  it.** The chosen option begins `Chosen option: "...", because ...`, each
  consequence is a line of its own beginning `Good, because` or `Bad, because`,
  and each option of the pros and cons has a heading of its own -- in MADR's
  English words, whatever language the rest is written in.

- **AIConfer shows the folder's own conversations when no AI tab is in
  front.** With a terminal, page or other tab in front, AIConfer showed the
  whole desk's conversations under the folder's name, so AIs talking in
  another worktree read as this folder's. It now shows only the conversations
  that this folder's tabs took part in, including tabs since closed. A line
  above says "Conversations in <folder>", with "Show the whole desk's" to
  switch to the whole desk and "Only <folder>" to switch back.
- **The commit message box steps aside when there is nothing to commit.** On
  a branch with no changes, where the main button merges a pull request and
  GitHub writes the merge message, the box and its sparkle stayed up. They
  read as something the merge wanted, and the sparkle could only fail. The
  box comes back as soon as there is a change, when it already holds words,
  or when "Commit into the last commit (amend)" needs a message. An error from
  a Lua script now shows only its own words, without the code's address
  (`[string "snippet"]:9:`) in front. The log keeps the whole message.

### Fixed
- **A phone unlocks the master password lock after the PC has started
  again.** A phone already paired that came back to the lock page was told
  it was disconnected, since the sessions the PC gave ended with the program.
  Its own key now lets it open the lock (and nothing else), and opening it
  lets it back on the board. When the board has a password of its own, the
  lock page asks for it beside the master password from the start, rather
  than one field that changed what it asked for. The door is also locked from
  its very first request, so a phone reloading the page as the app starts is
  not handed the board.
- **An AI tab opened in a network folder works in that folder.** Command
  Prompt cannot start in a `\\server\share` folder and quietly starts in
  C:\Windows instead, so an AI installed through npm (Claude, Codex, Gemini)
  opened in a worktree on a share worked on whatever it found there. Programs
  npm installed are now started directly, without Command Prompt. This
  applies to tabs, the help check, the assistant AI and the hook server. Other
  commands that still need Command Prompt go through the drive letter this PC
  has given the share. With no drive letter, the tab does not start somewhere
  else: it says to use "Map network drive" in File Explorer. A tab that could
  not start now shows as a row in its folder, which leads to the reason.
  Before, the folder showed as an empty card. A folder that is a share itself
  is headed by the share's name, not by nothing.
- **The git panel reads the folder again when you come back to it.**
  Switching back to the window (or, on a phone, to the page) refreshes the git
  panel. Before, a file saved in an editor outside the app left the panel
  saying nothing had changed.

## [0.26.0] - 2026-10-06

### Added
- **The master password locks the whole app.** With a master password set,
  the app starts locked: no tab, no settings, no board and no call through
  the automation pipe until it is given, and no way past it but Quit. It can
  be unlocked from a phone too, on the board's address, over this machine,
  Tailscale or HTTPS (not a plain LAN address), so a restart made from afar
  no longer stops at a question nobody can answer. Terminals that run on
  their own go on behind the lock.
- **Files in the right column have a menu of their own.** Right-click a row
  of the file list (hold it on a phone) to put its path in the message box or
  copy it, or to rename, duplicate or delete it; a folder's row, and the
  empty part of the list, also make a new folder there. Renaming keeps the
  file in its folder; a duplicate is named "- Copy". A file on this PC goes
  to the recycle bin, where it can be restored; one on another machine is
  said not to come back, and a folder there is deleted only once empty.
- **Markdown, three ways.** A Markdown file in the editor is looked at as
  Text, Visual or Preview. Visual edits it as it reads -- headings, lists,
  checklists, tables, code with its language, Mermaid diagrams drawn under
  their code, formulas -- with a bar of buttons and `/` for the rest, and
  writes back only what was edited: the file's other spellings, blank lines
  and line ends stay as they were. A file it would rewrite (HTML, footnotes)
  opens as Text and says why. Preview draws GitHub-style Markdown with code in
  colour, KaTeX formulas, Mermaid diagrams, pictures from the folder (on a
  server or MicroVM too), footnotes and the front matter, and never runs a
  script in a document. Both have the contents of the headings beside them,
  a search (with replace in Visual), and links that open where they belong.
- **A Markdown document to PDF.** The PDF button in the editor saves the
  drawn document as a PDF where you choose: light on white whatever the
  screen's colours are, with formulas, diagrams (drawn again light) and
  pictures, and nothing cut across a page that should stay whole. A phone
  prints it with its own browser.
- **A web page to PDF.** Save as PDF, in the page's menu and on its tab's
  right-click, saves the page as it would print, named after its title, into
  the Downloads folder and onto the downloads list -- so a phone takes it too.
  Works for every browser tab, on this PC or far away; the app's own messages
  over the page are left off.
- **New Markdown from a template.** The file list makes a new Markdown file
  in the folder you right-clicked: you name it and choose a blank document or
  one of the templates the repository keeps in `.shikisha/templates/`, with
  `{{title}}`, `{{file}}`, `{{date}}` and `{{time}}` filled in. It opens in the
  visual editor.
- **Notes for an AI on a document.** Right-click a paragraph of the preview
  (hold it on a phone) to write a note beside it. The notes stay with the
  lines of the file they are about, and "Hand to an AI" puts them in an AI
  tab's input as `path:line` lines, to read and send.
- **Decision records (ADR).** A project can keep its decisions as records:
  short Markdown files in its repository, in the MADR format, saying what was
  decided and why. Turn them on in the project's settings, on its new ADR
  page (the folder is `docs/decisions` unless you write another; a folder the
  repository already keeps them in is offered). The ADR panel beside the
  project's folders lists them with their status, searches them (full-width
  and half-width letters alike), and answers a question about them with the
  assistant AI, naming the records it used. A new record is written in a
  form, in MADR's sections or a template's kept in the folder, and drafted
  from the latest conversation in the AI tab in front, with that AI added as
  consulted, and a record shows who was consulted on it. It is saved as a proposal, numbered after the last one and named
  after its title in any language, and can be proposed in a pull request in
  one press: that file alone is committed and pushed, on a branch of its own
  when the folder is on a protected one. A proposal is marked accepted or
  rejected; an accepted record is replaced by a new one, and both files say
  so. AI tabs with the SHIKISHA-TERM skill follow accepted records and ask
  before going against one; `shikisha adr_list` tells them where the records
  are.

### Changed
- **A project's Git authentication is on its git page.** In the settings, a
  project's "Git authentication" moved from its basic page to its "git"
  page, beside its protected branches and what the AI is told; every message
  that sends you there says so.
- **The question about a folder that could not be deleted offers to try
  again.** Beside taking it off the list, the question now has "Try again",
  as the folder's row did; a try that fails again is asked about again.

### Fixed
- **The question about AI hooks stops coming back at every start.** A second
  copy of the app on the same PC (one started to try something) shares your
  home folder, and answering its question with "Do not set up" took out the
  hooks of the copy you use, so that copy asked again the next time it
  started. A copy now leaves alone a hook that runs another copy still on
  this PC. If the question keeps coming, answer it once more.
- **The git panel's columns can no longer be dragged too narrow to use.** The
  middle column (the commit box and its buttons) keeps at least 300px and the
  branch list 120px, so a width once dragged down to a sliver, and kept, is
  drawn wide enough again. A double press on a column's edge puts it back to
  the width it ships with.

## [0.25.0] - 2026-10-04

### Added
- **The bar's menu (⋯).** The bar over a web page ends in one menu holding
  Find in page, Downloads and the Develop tools, in place of the Develop
  button, so a phone's bar keeps its address readable. It is one of the
  controls a tab chooses (Menu), as Find in page is: a tab saved before them
  has neither until they are ticked in its settings.
- **Find in page.** Press Ctrl+F on a web page, or Find in page in the bar's
  menu, and a search row opens under the bar. Every match is lit
  as you type, the one you are on in orange, with "3 / 10" beside the box;
  Enter and Shift+Enter (or F3 and Shift+F3) move through them, and Esc
  closes it. Ctrl+F pressed inside the page opens the same row instead of the
  browser's own little box, so a phone watching the same page sees the same
  search, and can open it from the menu. The words stay when the page
  moves on, and the new page is searched for them. It is one of the controls
  a browser tab chooses (Find in page); a tab without it keeps the browser's
  own small box.
- **Downloads.** A file a web page saves goes to the Downloads folder, and a
  **Downloads** list opens in the column beside the page: each file with how
  far it has got, the site it came from and where it went. Cancel one still
  coming; at the PC, open a finished one or show it in its folder (a program
  is only ever shown in its folder); from a phone, **Save to this device**
  brings the file to the phone. A page of a folder on an SSH server or a
  MicroVM saves to that machine's `~/Downloads` instead, where the AI working
  in the folder can use it; the list names the machine and the path, and
  **Save to this PC** brings a copy here. The menu's Downloads brings the list
  back. The server version saves what its pages download too
  (it used to refuse every download), and a script reads the same list with
  `shikisha.downloads()`.

### Fixed
- **A tab whose terminal ended just before the background process went is
  told it ended.** A terminal this PC's background process (or the SHIKISHA
  bridge on a server) kept, ending in the moment before that process itself
  stopped or was started again, was not written down as ended, so the tab
  came back saying it was not known whether it still ran. It now reads as
  ended. A process number that the system has since given to another program
  is no longer taken for the background process from before. On this PC the
  tab's messages name the background process that keeps its terminals,
  instead of a host address, and no longer call every program "the AI".

## [0.24.1] - 2026-10-04

### Changed
- **A project worked on in more than one place is listed once.** A project
  with folders on this PC, a MicroVM or an SSH host used to show up as a
  separate project for each machine. It now stands under one project
  heading. Under it is one line per machine (this PC first, then MicroVMs,
  then SSH hosts, in the order of the settings), saying the machine's name
  and kind. Each line has its own ▾ to fold that machine's folders and a `+`
  that makes a worktree on that machine. A project kept on this PC alone
  looks as it did.
- **The worktree dialog asks where a project is on a server without closing.**
  If you chose an SSH host with no checkout of the project under "Where it
  runs", the worktree dialog used to close and send you to the add-a-project
  list. Now "Say where the project is" opens over the worktree dialog and
  offers "Use a folder on {host}" or "Clone onto {host}", the second with the
  project's own address filled in. Either one becomes the project's checkout
  on that server; a clone does not start a project of its own. While the
  clone runs, the machine reads "cloning…" and the dialog says so. When it
  finishes, the worktree dialog goes on with the server, keeping the name and
  everything else you had entered.
- **A worktree that first makes a MicroVM's checkout asks for the AI's sign-in
  before copying it.** Every worktree on a MicroVM is a copy of the checkout
  machine, so a worktree copied before the sign-in has none. A worktree made
  from the worktree dialog that also made the checkout now stops at "Waiting
  for the sign-in to the AI on the MicroVM" and shows the same sign-in step
  as a project cloned onto a MicroVM. It continues on "Next" or "Later", and
  the worktrees asked for together with it are copies of the signed-in
  machine too.
- **The AI sign-in step says one thing at a time.** Under the terminal and its
  keys, one line now says what to do next. That line is either to follow the
  terminal (↑ ↓ to choose, Enter to go on), or, once the AI prints a sign-in
  address, to open it and paste the code back with "Send to the terminal".
  The address and the code box are shown only while they are needed. First-run
  questions still open after the sign-in are shown in a yellow box. "Next" can
  be pressed at any time, but turns blue only once the sign-in is done. In a
  server git's sign-in, what is left to do now sits right under the step's
  first line.
- **The bridge is called the SHIKISHA bridge, and adding a machine offers it.**
  Settings › Where it runs › a machine now reads "SHIKISHA bridge" with a line
  saying what it is. The box "Put the SHIKISHA bridge on this machine" is
  already ticked on the form that adds a machine, both in the settings and in
  the add-a-project dialog's "Add host" form, which now explains it beside the
  box. Unticked, the answer is kept. A machine added before this asks once,
  on the window or a phone, when one of its tabs is open: "Put the SHIKISHA
  bridge on {host}?", with "Put it there" or "Do not". Either answer is kept
  in the settings, and removing the machine forgets it. A question closed
  without an answer comes back at the next start. One pushed aside by another
  question comes back when that question is done.
- **A web page watched from a phone is laid out at the phone's width.** A
  page was drawn at the PC's width and stretched taller for a portrait
  phone, so it arrived shrunk and a site with a phone layout never showed
  it. Every page relayed to a phone now lays itself out at the size of the
  area showing it, as DevTools already did. It follows when the phone turns
  or the side list or a split pane changes that area, and it gets the
  window's shape back when the phone stops watching. With the program split
  in two, where the window watches the same relay as the phone, the page no
  longer flips between the PC's width and the phone's: its size follows the
  screen being used, as a terminal's does. A page shown on the board while
  another page was opened after it now sends pictures to the phone.

### Fixed
- **Work folders can be deleted once their tabs are closed.** Closing a tab,
  or deleting its folder (which closes its tabs), stopped only the program
  the tab had started. Whatever that program had started in turn -- an AI
  CLI's helpers, a development server, a build -- went on running in the
  folder, so Windows would not let it go and the deletion ended in "The
  folder could not be deleted". Closing a tab now ends everything started in
  it, in the app and in the terminals the background process keeps. A tab
  whose AI had finished could also stay "Running in background", because the
  console window an AI CLI opens for a helper was counted as work, and its
  folder was then refused for deleting and archiving; that console no longer
  counts. When a deletion stopped after git had already let the folder go,
  "Try again" refused it; it now finishes that deletion and keeps the branch
  as the first try would have. While a folder is being deleted the board
  shows only its deletion row, not the folder as well, and a folder at the
  same path on another machine is no longer hidden with it. A MicroVM folder
  that is the project's own checkout on that MicroVM can now be deleted (it
  was refused with "This is the project's own folder, not a branch cut from
  it."): the project forgets that checkout and the next worktree there makes
  a new one. A server's checkout is still kept. A deletion on a server or a
  MicroVM refused for work that exists nowhere else now always names the
  folder, even when the folder was asked for by its path alone.
- **A page watched from a phone shows its video.** When the relay moved from
  a run of pictures to video, the picture area kept its black background in
  front of the video, so the phone showed black -- or a last still picture
  that was being drawn as video took over -- while the video played unseen
  behind it. The video now shows through, and taps still land on the page.
- **A tab on another machine made an AI from Kind starts an AI that machine
  has.** Choosing AI as a tab's Kind in its settings put this PC's chosen AI
  in the command even for a folder on a server or a MicroVM, and the tab
  answered "command not found" when that machine did not have it. It now
  starts an AI the machine has, as a new tab there already did, with Yolo
  mode's flag when Yolo mode is on. "AI to use" marks the AIs that machine
  lacks as "(not installed)", and choosing one says under it that the AI is
  not installed on that machine and to choose one it has.
- **The sign-in step finds the checkout's tab on its own machine.** "Open the
  checkout's tab" and the terminal shown in the sign-in step looked the tab up
  by its folder's path alone. A folder at the same path on another machine or
  on this PC could be taken instead. They now also check the machine, and so
  does the check for whether a new checkout already has its AI tab open.

## [0.24.0] - 2026-10-03

### Added
- **This PC's terminals can outlive the app.** With Settings › Basic ›
  "Terminals on this PC" on, the terminals of this PC run in a background
  process of their own (the same program, started in another role), so
  quitting the app, updating it, or the app closing unexpectedly leaves them
  running; when the app starts again each tab is back on the same terminal,
  screen and all, and a `shikisha` command in it reaches the app running now.
  Quitting and answering "No" stops every AI and the background process. On
  unless turned off (shown as on; only an "off" is written), and said once on
  the board the first time a terminal is held that way, with the setting a
  press away. Quitting says how many of this PC's terminals go on. Turned off,
  new terminals run inside the app, terminals still held are gone back to
  rather than started twice, and the setting shows how many still run with a
  button that stops them. "Keep the PC awake" goes on applying to them after
  the app quits. The Store copy keeps its terminals across quitting and
  crashes, but not across a Store update, and its setting says so.
- **A new worktree no longer takes an AI tool's own working places with it.**
  Claude Code's `.claude/worktrees/` (its helpers' whole checkouts),
  `.claude/checkpoints/`, `.claude/mailbox/`, and the files where it
  records its state on this PC (`routines/.state/`, `agent-registry.json`,
  `assistant-daemon-state.json`, `scheduled_tasks.lock`,
  `scheduled_tasks.json`) are left out even when `.claude` is copied, by Default rules the app provides under the project's
  Worktree Creation Rules › Rules for places inside folders. A row can be
  changed to come along, put back to the default, or not used; only that
  change is kept in the settings, so rules a later version adds or removes
  reach every project. A rule new to a project says so until its rules have
  been seen once, and the worktree dialog says what is left out and how big
  it is.

- **Work folders can be pinned, archived, measured and deleted in bulk.**
  "Manage work folders" at the top of the left list (and in a folder's menu)
  opens a list of the desk's folders to search by folder, project or
  machine, show in use, archived or all, and act on a selection. Pin keeps a
  project and its pinned folders ahead of the others on the board, marked
  with a pin, across restarts. Archive closes a folder's tabs and takes it
  off the usual list while its files and tab settings stay; Restore brings
  it back and starts its tabs again, and a tab cannot be added to an
  archived folder (`open_tab` says so instead of restoring it). "Measure
  capacity" estimates each shown folder's size in the background without
  following links, at most half a minute per folder (a cut-short count shows
  as "≥"), and "Largest first" sorts by it. Archiving or deleting always
  asks first, and deletions go one at a time with each result left on its
  row. A folder is not archived or deleted while a tab in it -- on any desk
  -- is working, waiting for an answer or working in the background, or while
  one of its files is open for editing; it is not deleted while it is
  pinned, is the project's primary checkout, or is used, it or a folder
  inside it, by another desk. Deleting a folder from its own menu, the git
  panel or the settings now checks the same things.

### Changed
- **A new tab is named with two words** (`calm-otter`), so the name of a
  closed tab is rarely given out again.

- **GitHub tokens each have a name of their own, and the page says how to
  make one.** Settings › Git accounts is now Settings › GitHub / Git. Its
  first card lists personal access tokens, one row per token: several tokens
  for one GitHub account can be added side by side, each under any display
  name that is not already taken. A row says whether its token is
  fine-grained, classic, OAuth or a GitHub App token. Renaming a token keeps
  its stored value and every project and tab that chose it, because the app
  gives each token a fixed id of its own when it is added. SSH keys and
  GitHub CLI are folded under "SSH keys / GitHub CLI". The token dialog folds
  a guide under "Create a PAT and choose permissions": a link to make one on
  GitHub, and which permissions fetching, pushing, pull requests, issues, CI
  runs and workflow files each need, for fine-grained and classic tokens and
  for a GitHub CLI sign-in. "Remove" says that the token is not revoked on
  GitHub. A project's "Git account" is now "Git authentication", and its
  menu groups the choices into tokens, SSH keys, this PC's git and GitHub
  CLI.
- **Deleting a working folder shows what would be lost, and can take
  uncommitted work once you have seen it.** A worktree with uncommitted
  changes used to be refused outright. "Delete working folder" -- from the
  folder's menu, the git panel, the settings, Manage work folders or the
  phone -- now lists each changed and untracked file, with "View changes"
  and "View staged changes" opening its diff, says whether the branch and
  its committed history are kept, and deletes on "Discard changes and
  delete". If anything in the folder changes while the question is open,
  nothing is deleted and you are asked to look again. "Skip this
  confirmation for folders without changes" now applies only to clean
  folders, and the message after deleting names the branch that was kept. A
  MicroVM folder with commits that were never pushed is still refused.
- **The git panel knows when a branch's work is already in its base.** When
  the folder's current commit is contained in the base branch -- squash
  merges included, with or without a pull request -- the panel says
  "Changes are in main", offers "Delete working folder" as the next step,
  and stops asking for a commit or a push while nothing is uncommitted.
  Commits made after that point bring the usual steps back, and pushing them
  reads "Push N to working branch".
- **Destructive questions start with Cancel selected.** On the board, a
  question that deletes or discards something now puts the focus on Cancel,
  and Enter presses whichever button has the focus rather than always the
  main one.
- **The STOP button asks before it stops.** Pressing it says that all
  automation will stop and the AIs will be interrupted, and stops only on
  "Stop"; Cancel is where Enter lands.
- **Automation names of desks and tabs use one rule.** "Name used by
  automation" now takes ASCII letters, digits, `_` and `-`; a new or changed
  name outside that is marked in the field and not saved. A name saved
  before that breaks the rule still saves unchanged, and renaming it moves
  its secrets, SSH passwords included, to the new name -- unless another
  desk's or tab's secrets would overlap, which stops the save and says so.
- **A server reached over SSH for the first time is checked before anything
  is sent to it.** The first connection used to take whatever key answered
  as the right one. It now stops before any password or key goes out and
  asks you to compare the server's fingerprint with the one its owner gives
  you, the same question a changed key already asked; the key is trusted only
  once you say so, and only if it could be written down.
- **Automation asks for more before it reaches files and other sites.** An
  HTTP request allowed for one address no longer follows a redirect to
  another one, so a credential header or a body cannot leave with it: it
  stops and says to set the final address in the HTTP permission. A script
  opening a file on this PC in a browser tab needs read permission for that
  folder, the same as reading the file. Files such as `.env.local` are
  protected like `.env`.
- **A file on this PC opened in a browser tab shares only web files beside
  it.** Pages, styles, scripts, pictures, fonts and media are served; hidden
  files and folders, settings and secrets files, keys, source maps and other
  data files are not, even through a link. Opening such a file says so. A
  site that needs data files should be viewed through its own development
  server.
- **The network badge under a phone's QR code opens the phone guide.** Pressing
  "Tailscale", "LAN" or another badge opens the step-by-step page that starts
  with putting Tailscale on the PC and the phone, on the board and in the
  settings alike. In the settings, the "Step by step:" link now shows under
  the switch before phone access is turned on.
- **The picture tools speak through the app's usual message bar.** Their
  messages can be tapped away and copied. When a picture cannot be loaded,
  the warning stays on screen long enough to read, and the tool no longer
  closes itself a moment later.

### Fixed
- **Quick commands run in the tab they open again.** The queued command now
  keeps the identity assigned when the tab is saved, fixing new tabs that
  opened but never received their command. Buttons that open an AI tab to
  review or repair work use the same fix. Work waiting for a browser tab that
  is still opening reaches it too, and follows it when it is renamed, but not
  a new page given its name.
- **Messages keep their recipient when desks change.** An API call from a
  tab uses that tab's desk and permissions, even while another desk is in
  front. Messages from an older phone view and hand-offs waiting to be sent
  keep the original tab; closing it never redirects them to its replacement.
  An older page without the recipient's identity asks for a reload.
  Tabs of the same name on different desks also keep separate request limits.
- **Naming a page grants that page alone.** A page closed and opened again
  under the same name does not inherit permission from an earlier request.
  Captured permissions survive an app restart without reassigning old names.
- **Projects of the same name on different desks keep their own checkouts.**
  A remote project's main checkout is no longer mistaken for another project's
  worktree. CI repairs and merge-conflict helpers stay with their original
  desk and project; a result waits while its desk is out of view.
- **Earlier closed-tab history is carried over to its desk.** An unambiguous
  old desk name is adopted once, so renaming the desk keeps its history.
- **Two desks of one name are no longer mixed up.** Adding, renaming or
  removing a tab or a folder, starting a folder, and the note that a tab's
  program could not start went to the first desk of the name when the second
  was the one in use; they now go to the desk itself. Words a quick command
  waits to give a tab it opened go to that tab, and not to another given its
  id meanwhile, and a person's first words from the input bar are kept with
  the rest of the desk's conversations rather than under an older key.
- **An AI that takes a while to answer another now says its own line in
  AIConfer.** An answer that came after the asking AI stopped waiting (100
  seconds) lost the line the AI was saying for it, and the chat showed its
  first sentence in grey instead. The answer now goes to the asking AI the
  moment it is given, and the line is waited for on its own.
- **Stopping this PC's held terminals says when it did not work.** A stop
  that never reached the background process used to count as done, so its
  terminals, still running, were let go of; they are now taken as stopped
  only once the background process answers. Beside the setting, a stop that
  failed says why and asks for another press, and a count that could not be
  checked says so, with a button to check again, instead of reading as none
  running.
- **Changing desk or tab ids in the settings no longer loses secrets.** Two
  desks that swapped ids swap their secrets (one was written over the
  other's), and a secret that would land on a name already taken stops the
  save, naming it. The settings, the desk files and the secrets are saved as
  one: when any part cannot be written, the parts already written are put
  back, where a failed save used to leave the secrets moved under ids the
  settings did not have. A value that names a moved secret (`@name`) is
  pointed at its new name, wherever it is in the settings. A save cut short
  by the app ending in the middle of it is put back at the next start, and a
  save may hold as many desk files as could be saved one by one before; one
  too large says which, and nothing is saved. The open settings page takes
  the new names at once, so saving it a second time no longer writes the old
  names back.
- **A resident process that could not be reached is no longer taken for
  none.** Its door busy or refusing used to read as no resident process: the
  settings counted its terminals as none, and a second one could be started.
- **What was typed into a held terminal before it was reached is kept if the
  line drops just then**, and goes in when the terminal is reached again.
- **The settings say what they do.** "Keep the PC awake" no longer says
  "while this program runs" (it goes on for terminals left running after the
  app quits, as its hint says), and "Terminals on this PC" no longer promises
  that an update leaves them running: a line under it says what an update
  does for that copy of the app, and how to stop them has a line of its own.
- **A terminal this PC's background process holds reads as "working in the
  background" after the app starts again.** The new app was told nothing of
  the terminal's processes until they changed, and then learned a server
  already running behind the prompt as part of the program itself; the
  processes are now told to whichever app attaches, with what the app before
  learned of the program at rest.
- **Stopping the held terminals does not start the background process again.**
  Tabs whose terminals were stopped read as ended at once, instead of waiting
  for a line to a process that was told to go.
- **Calling off a quit no longer keeps a MicroVM running.** The quit question
  used to ask E2B to keep each MicroVM up before it was even shown, so
  "Cancel" left the machine extended and a slow line held the question back.
  It now only says how long each will go on; the machines are kept up once
  the quit is chosen, all at once and for at most 15 seconds, and when each
  pauses is left on a banner. Cut short by the account, not done, or not
  answered in time, the question comes back once with what happened, before
  anything stops.
- **A file on this PC opened in a browser tab can no longer reach outside its
  folder through a link.** A link named `index.html` in a shared folder, or a
  name swapped for a link between the check and the opening, served whatever
  it led to. The file is now checked where it really is once opened, and a
  name holding a stream (`a.html:x`) or a control character is refused.
- **A new tab no longer inherits a closed tab's record because it was given
  the same name.** A tab's conversations, the jobs it leads and the work it was
  handed, its mail, its place in a split, the key its programs call the app
  with and the terminal it left running elsewhere are now kept under a `uid`
  of its own, written on its line in the settings and never given to another
  tab. Before, a new tab could open with a closed tab's conversations in its
  Chat panel. The first start of this version writes the `uid`s and moves
  what was kept under names to them; what a tab of today's name kept before it
  cannot be told apart from the tab itself, and stays with it.
- **Desks and projects are kept by who they are, not by their names.** Each
  desk and each project now has a `uid` of its own, like a tab. Two desks
  with one name no longer have a change meant for one written into the other;
  a desk or a project renamed keeps its AIs' conference, its last session, its
  closed tabs, its MicroVM folders taken off the list and what was shown of
  the app's rules; and a desk or a project made later under a deleted one's
  name or id is handed none of that. Work that takes a while -- a worktree or
  a MicroVM being made -- writes what it finds into the project it began for,
  whatever it has been renamed to since, and no longer makes the project again
  under its old name. Changing a desk's or a tab's id on the settings page
  moves the secrets filed under it.
- **A tab put in under a removed tab's name is a new tab.** Taking a tab out
  of the settings and putting another in under the same name kept the
  removed tab's terminal running as the new one. The new line now starts a
  terminal of its own and the removed one stops.
- **An AI's question to another tab stays with that tab.** An `ask_tab`
  waiting on a tab that was closed, with another opened under its name, was
  sent to the new tab and answered from its screen. It now ends saying the
  tab was closed. The answer goes back to the tab that asked, not to one
  given its name since. Which tabs an AI may drive stays with what the
  person named: a terminal or an AI tab named with `<@ID>`, closed, and
  another opened under the same id, is not driven on that naming.
- **A MicroVM being prepared writes into the project it was asked for.**
  Preparing a project's machines, and the start-up check of what each
  machine was made as, found the desk and the project again by id and name
  when they finished: renamed meanwhile, they failed, and a project given
  the old name was written into instead.
- **An environment survey stays with the tab it was run in.** A survey
  waiting for its output, and the card it leaves for command suggestions,
  went to whichever tab had the name, even a new tab opened under a closed
  one's name.
- **A desk is found again by who it is when the settings are read again.**
  A desk renamed, given another id, and a new desk given its old id: the
  tabs running in the first one went to the new one. Each desk's running
  tabs now stay with the desk itself, whatever it is called or its id.
- **A line copied by hand in the settings is a new desk, project or tab, and
  stays one.** Its uid was worked out from where it stood in the list, so a
  desk added before it made it somebody else, and nothing was written down.
  The copy's uid is now worked out from the one it copied, the same every
  time the settings are read, and saving them writes it down.
- **"Stop everything and quit" quits only once this PC's terminals have
  stopped.** When the background process that keeps them did not answer, the
  app quit anyway with the terminals and their AIs still running. It now
  asks again, saying why: quit and leave them, try stopping them again, or
  stay.
- **What is typed into a tab just after a start reaches its program.** A tab
  whose terminal this PC's background process keeps takes keys before it is
  back on that terminal; they went nowhere. They are now held and sent the
  moment it is, in order.
- **A folder is found however its path is written.** A change meant for a
  folder on this PC whose path was spelled with the other slash, another case
  or a separator at the end no longer goes nowhere.
- **The Issue page cannot mix up two repositories of one name.** A checkout
  with no project written down, named for its folder, is given a number when
  that name is already a project's.
- **Saving the settings keeps what the settings screen does not show.** A
  split's arrangement, a tab's "start clean" and its git account, a
  conversation to resume were dropped from a tab's line on every save.
- **A tab on a desk that is not in front can still use `shikisha`.** Its
  key was retired while another desk was in front, so its calls and its
  CLI's hooks were refused until its program was started again.
- **A name with `</script>` in it cannot run code in the settings page.**
  Values the settings, the ? and the manual pages put into their scripts --
  a project's name among them -- are written so that nothing in them can
  end the script, and are put in once: a project called `__DICT__` no longer
  breaks the settings page.
- **The worktree dialog no longer waits on counting what is left out.** The
  places the rules leave out are counted to one limit for the whole dialog,
  not one each.
- **"Added since you last looked" is said only when it is so.** A rule of the
  app's was marked "New in this version" for a project that had simply never
  looked at the list.
- **A program whose tab was closed is told what to do** when it calls the app,
  in the app's language.
- **STOP and `close_tab` reach every desk.** Only the desk in front had its
  working AIs interrupted and its waiting automation thrown away; AIs busy
  or asking a question on other desks went on. Now every desk's working AIs
  are interrupted, and every desk's waiting automation is cleared, along
  with quick commands and words still waiting to be sent. A tab at rest is
  left alone. While automation is off, jobs handed between AI tabs no longer
  go on handing out work. `close_tab` closes a tab on a desk that is not
  displayed (a page tab's page included). Called from the API or MCP, it
  answers only once the tab is closed, so a `tab_list` straight after no
  longer shows it, and a tab that is working or waiting for an answer is
  left open with an error instead of an unseen question.
- **Each Codex tab runs a Codex of its own.** Codex shared one background
  process between its tabs, which kept the first tab's settings, so the
  other tabs reported to the app as that tab, and their commands did too.
  When the installed Codex offers `--no-daemon`, each tab is started with
  it, unless its command connects with `--remote`. On a server or a MicroVM
  the Codex installed there is checked, and an older Codex starts as before.
  A conversation another tab reported this way is not resumed in the wrong
  folder at the next start. The Chat panel and its search leave out a
  conversation recorded in another folder, which stays readable in all
  conversations. A tab moved to another folder keeps its own earlier
  conversations. Codex's project instructions (`AGENTS.md`) are no longer
  shown as something you said, or used as the request a conversation is
  named by.
- **The PC and the phone can read conversations at the same time.** The
  answers to the Chat panel and to the conversation search went to every
  open page, and a search from one page cancelled a search from another.
  Each page now gets the answers it asked for, and only a newer search from
  the same page replaces its own. Notes edited one after another are saved
  in that order, so an older note no longer comes back. Words you sent are
  credited to you or to the job that sent them by the conversation they are
  in, not by the same words said in another conversation. An answer that
  turned into work is no longer shown twice.
- **The Chat panel no longer drops or cuts what was said.** A request
  starting with a tag (`<my-widget>…`) was left out, and tags written with
  a hyphen or an underscore were cut from your words; only the wrappers the
  AI tools themselves add are removed now. A record written with spaces
  around its colons is read. A line still being written is not shown half
  done. A line bigger than one page no longer leaves "earlier" stuck where
  it is; a line over 64 MiB says it is too large.
- **An AI's line in AIConfer keeps its quotes and what it meant.** Quote
  marks at either end of a line were taken off even when they belonged to
  the sentence (「認証」と「認可」 lost its first and last mark). Quotes
  that wrap the whole line are still taken off. An AI is now asked to keep
  its answer's meaning, tone, scope and doubts in its one line, and to reuse
  an answer that is already short.
- **The settings page on its own can answer a server's key question.**
  Opened in a browser or from Settings.cmd, without the board, a connection
  to a server whose key was new or had changed had nobody to ask, and
  failed. The page now shows the question with the key's fingerprint
  (Cancel is where Enter lands), and the answer is remembered as it is from
  the board.
- **A settings save that cannot be finished says so.** When the record that
  marks a save as complete could not be written, the save was reported done
  and only noted in a log; now every file and secret is put back and the
  page says to close other programs using the settings files and save
  again. A save cut short that cannot be put back stops the next save, and
  the next start, with that message instead of letting the half-written
  settings be read.
- **A board with a password asks for it once.** A browser on a slow line could
  show the password box twice, and the second answer could cancel the first.
  A password sent again from a device that is already signed in, or from
  another tab, is accepted without counting as a wrong guess. A failed
  connection says "Could not sign in" instead of "Wrong password", a device
  the PC disconnected is told so instead of being asked again, and after too
  many wrong tries the box waits before it comes back.
- **A phone that opens the board gets a terminal fitted to it.** A key pressed
  at the PC before the phone connected kept the terminal at the PC's width
  until someone typed on the phone. Opening the board from afar now takes
  the width at once, and typing at the PC takes it back. A phone that reads
  the board without a live connection is no longer shown an empty or old
  terminal after a resize.
- **Copying and pasting work from a board reached over a plain address.** The
  "Copy" button on a missed call in the settings did nothing from a phone or
  another PC. A right press on the sign-in terminal, where the browser will
  not let the page read the clipboard, now puts the cursor in the code field
  and says to paste there and press Enter.
- **Phone access cannot be driven from another website.** Changes and live
  connections to the board are accepted only from the board's own address,
  port included, whatever cookies the browser holds. A connection that
  never finishes its request can no longer hold up other devices, and an
  oversized request is refused before it is read.
- **A folder whose path holds `&`, `%` or `^` can be shared with a new
  worktree.** Folders were shared through a command line that read such
  characters as commands, so they failed or were reported as unable to be
  shared. They are now linked directly.
- **A terminal gone back to after a restart is the one it was.** When the
  process keeping terminals in the background (on this PC or on a server)
  had itself been restarted, it could give out the same terminal numbers
  again: a late answer or a stop meant for its earlier run could reach a
  different tab's program and end it. Each message now names the run it
  belongs to. A terminal that never confirms it is back is tried again
  instead of leaving the tab waiting.
- **The settings page warns about a site address the save would refuse.** A
  secret's "sites" line with a port above 65535, or with spacing other than
  a plain space, passed the page's check and then failed on save.

## [0.23.1] - 2026-10-02

### Changed
- **The faces have more ways to look.** Eyes can be four-pointed sparkles,
  two arches shut in a smile, or a dark visor with a glint, and a head can
  wear pointed ears instead of feelers.

### Fixed
- **A Codex tab at rest reads as at rest while its model is Astra.** Codex
  draws a field of twinkling dots around its input box for that model, so
  its screen never stopped moving: the tab read as working forever, and work
  handed to it with @ was never sent -- the asking AI waited, was told it was
  still working, and gave up. The dots no longer count as the screen moving.
- **A Claude Code tab whose turn has ended is not held "running in the
  background" by a log watcher it left behind.** A watcher such as `tail -F`
  goes on after the shell that started it has gone, since on Windows nothing
  ends it, and the tab stayed in the background state for hours (6 h 40 min,
  measured). When the AI says what it left running as its turn ends, that is
  believed over the count of the tab's processes; an AI that says nothing,
  and a plain shell tab, are counted as before.

## [0.23.0] - 2026-10-01

### Added
- **A browser tab can show a file on this PC.** Write its path as the tab's
  address (`browser D:/site/index.html`) or type it in the address bar, as
  `D:/...`, `D:\...`, `file:///...` or `\\server\share\...`. The app hands the
  file to the tab over HTTP from a server of its own on 127.0.0.1, with the
  file's folder and nothing above it, read fresh on every reload.
- **A file path on a terminal's screen opens in a browser tab of that
  terminal's folder.** Pressing the path of a page, a picture or a PDF now
  offers "Open in a browser tab" beside the editor, and the tab is put in the
  same folder as the terminal, the way a web address already is.
- **A page tab that cannot open says why where the page would be.** It used
  to stand empty, with at most a toast after a settings save; it now shows
  the reason with "Try starting it again" and "Open settings", the way a
  program that cannot start does.
- **A place inside a folder a worktree inherits can come along its own way.**
  A line of an ignore file decides a whole folder, so `.claude/` used to be
  copied with every other agent's worktree in it. The worktree dialog's rows
  now open to what is inside them, largest first, each with the same four
  choices; a choice there is kept as the project's rule for that place. The
  rules are written the way a .gitignore line is, work at any depth, and can
  also be written under "Rules for places inside folders" in the project's
  worktree rules. The rule for the deepest place decides; nothing is written
  into .gitignore. A linked folder cannot follow rules inside it, and the
  dialog says so with a button to copy it instead.
- **The worktree dialog says when what it copies will take a while.** Once
  it has counted what the new folder inherits, a large copy is said above
  "More" with the amount, and a button opens the list on the row that costs
  it. Each row of the list says how much it holds, the large ones marked;
  making one a link or leaving it out takes the warning with it.
- **AIConfer: watch AIs ask each other things, as a chat.** The Chat panel
  has a third view beside "This conversation" and "Every conversation". When
  one AI tab asks another (after you name it with `@`, or on its own), each
  says one short line about it -- what it asks, what it found -- with a face
  for every tab, what each is doing along the top, and the full text of the
  request and the answer folded under each line. Press a line to mark it
  (👍 ❤️ 🎉 👀 ✅ ❓); an AI can share a commit, a pull request, a file or a
  page as a card that opens it; a decision made in a job shows as "Agreed".
  It opens by itself when one AI asks another (not while you are using the
  window; on a phone it is only chosen), and Settings > AIConfer turns that
  off or changes how long a line may be (80 characters). For automation,
  `ask_tab` now takes that line before what it asks
  (`shikisha ask_tab ID "line" "text"`); the old form is refused with the
  new one. An AI that was asked is asked once, as it finishes, for its line;
  the answer handed back is unchanged. New commands `say`, `react` and
  `share`. Claude Code and Codex are asked again about their hooks, since
  the end of a turn now asks for the line.
- **The AI command-line tools are asked, once, to report what they are doing.**
  When the app starts and finds Claude Code, Codex or Gemini used on this PC
  without an answer about them yet, it shows which settings file of each it
  would add one entry to and, a press away, that file as it will be, the
  lines it adds in blue beside the ones already there, and asks. Allowed,
  the entries go in and every start keeps them up to date; the dot beside each
  tab is then right, and two tabs of the same AI in one folder are told apart.
  Not allowed, those files are left alone and the question is not asked again.
  Closed without an answer, it is asked at the next start. The same question
  is on the phone. The answer can be changed under Settings › Carrying
  conversations across a restart, which shows it.
- **The AI command-line tools' hooks: Codex runs them.** Codex holds back a
  new hook until it is approved, so the hook set up from the settings did
  nothing until it was approved in Codex. The app now has Codex itself record
  the approval of its own entries (and only those) when it sets them up.
- **A check's log, one press from the git panel.** Open CI in the git panel
  and press any check: its job's log opens in an editor tab that only reads,
  named after the check and the commit, without the runner's colour codes,
  each line stamped with the time of day, and at the first error when there
  is one. A check still running, or one with no log to download, opens its
  page in a browser tab instead and says why. A log GitHub no longer keeps
  says that too.
- **A Ports panel on the right.** Press a port under a tab (`:3000`) or choose
  it from a folder's menu, and the column shows what listens in that folder:
  each port with the program holding it and the tab it came from, opened in a
  browser tab with one press, or in this PC's browser, or copied. On a server
  or a MicroVM the same panel lists what its machine answers on, asked when
  you press Ask; it replaces the list that used to float over the folder's
  menu. Scripts call it up with `show_panel("ports")`.
- **Develop, on a web page's bar.** Tick it among the browser tab's controls
  and the bar gets a list of tools for somebody building the page: the hard
  reload, picking elements for an AI (the list of what was picked now stands
  in the right-hand column, called up by this), DevTools, and the page's
  **source code** and **DOM** -- the HTML as the server sent it, read from what
  the browser already holds rather than fetched again, and the HTML as it
  stands now -- each in an editor that reads and does not save. The same list,
  less the reload, is on the page tab's right-click menu. A page whose server
  forbids keeping it says so, and points at the DOM instead.
- **A worktree being made or deleted says how many files it has copied or
  deleted, of how many, with a bar.** A folder of many small files, such as
  `node_modules`, can take minutes, and its row no longer sits on "Setting up"
  with nothing moving. Stopping a worktree while it copies stops at the next
  file.
- **Keep the PC awake while an AI works.** Settings > Basic > "Keep the PC
  awake": off (the default), while an AI is working, or always while the
  program runs. While it is on, the lower row says whether the PC is being
  kept awake right now, and pressing it changes the choice -- from the phone
  too. What a closed laptop lid does still follows Windows's power settings.
- **The AI allowance covers more AIs.** Gemini (signed in with a Google
  account), Kimi, Grok, OpenCode Go and Cursor join Claude and Codex, on the
  lower row and in Settings > AI allowance. A monthly allowance is shown for
  the AIs billed by the month, and Claude's allowance for a single model (such
  as Fable) is listed, and reaches the lower row once it is nearly spent. Each
  AI's own sign-in on this PC is read and never changed.
- **Point at parts of a page and hand them to an AI.** On a browser tab the
  input bar's picker has 🎯: press **Pick**, then press the button, card or
  heading an AI should look at. Each one becomes a chip with room for a note,
  and **Hand to an AI** puts them into that AI's input as a draft, not sent:
  what each one is, where it sits on the page, its selector, its markup and
  the styles that shape it (and the source file, when the page's development
  build says). The same panel works from a phone, whose presses on the page
  pick the same way. Automation reads them with `shikisha.browser_picks`.
  Before anything picked is kept, values that look like keys (the shapes
  GitHub, OpenAI, Anthropic, AWS, Slack, Google and Stripe give theirs, JSON
  Web Tokens, private keys, bearer headers, long random strings) and every
  secret the app itself holds are replaced with `[hidden]`, and the panel says
  how many were -- the draft is still yours to read. On a phone the page says
  to stop with the panel's button, since there is no Escape key.
- **Read a page's console.** The column on the right has a **Console** tab for
  the page in view: what its code logs, errors nobody caught, and what the
  browser says about it (a file that did not load, a request refused), with a
  switch per kind, **Clear**, and **Hand to an AI** (a draft of the newest
  lines). It starts listening when it is first opened on a page, with what the
  page said since it last loaded -- listening to every page all the time would
  trip sites that refuse a driven browser. The same tab works on a phone.
  Automation reads it with `shikisha.browser_console`.
- **A page's DevTools, beside it.** Right-click a page's tab (hold it on a
  phone) and choose **Open DevTools beside it**: the browser's own DevTools
  open as a page of their own in the other half of the pane -- elements,
  console, network, all of it -- and a phone is shown them and works them like
  any page. They reach their page through the app, on a key made at each
  start, so no debugging port is opened for other programs on the PC. When the
  app starts again, a split that had DevTools in it comes back with them,
  opened afresh for the same page. With the window and the work running as two
  programs, the console and DevTools work as well, on the browser the work
  runs its pages in.
  `shikisha.browser_devtools` opens them from automation.

### Changed
- **A tab's face is a small alien.** Each tab in the conversation between
  AIs has a two-coloured creature of its own -- one, two or three eyes,
  sometimes a mouth and feelers -- in the colours of the website's robots,
  picked from the tab, so the same tab is always the same alien.
- **Making an issue or a pull request shows how long it can take, under its
  button.** A bar fills toward the longest the press can take (50 seconds:
  the sign-in read at its slowest, then GitHub's answer), beside the seconds
  so far, and fills at once when GitHub answers. The button and Cancel are
  grey while it is made, and pressing them says why, so a second issue is
  not made by a second press.
- **The bridge on a server or a MicroVM is one resident process that holds
  its jobs.** It is started once for the account and carries every app
  connected to it, where it used to be one program per line. A tab's
  `shikisha` command goes to the app that started that tab, and is told at
  once when that app is not connected, rather than waiting. It still ends a
  few seconds after the last app goes. A machine holding an older build of
  the same version is given this one.
- **The server version's packages carry the bridge.** The .deb, the .rpm
  and the tar hold it for both kinds of processor, so a server version can
  reach servers and MicroVMs of either.
- **The hard reload moved into Develop.** The bar's own ⟲ button is gone; a
  bar that showed it no longer does (the old setting is read and left alone),
  and Shift or Ctrl on the reload button still reloads hard.
- **Picking elements for an AI left the input bar.** It is opened from
  Develop, and its list stands in the right-hand column as Picked elements.
- **The right-hand column holds only what the tab in view is used with.**
  Files, Git and Chat beside an AI tab, Files and Git beside a terminal or an
  editor, and Console beside a web page -- the rest leaves the strip instead of
  saying "not here" when pressed. The panel chosen is remembered for each kind
  of tab, in the settings, so a page and an AI tab each come back to their own.
  A panel called up by a button (the search of every conversation) joins the
  strip with its own ✕ and stays until that is pressed. Scripts call one up
  with `shikisha.show_panel(name)`.
- **An answer from the source code says which code it was read in.** When this
  build's own code is not public, the release of the same version is read
  before the newest code, and the answer names the one it used.
- **Codex's allowance is asked of Codex's service,** with the sign-in Codex
  keeps on this PC, and read off Codex's records only when that cannot be had.
  A window that has reset since it was read says so instead of showing 0%, and
  every reading says when it was taken.
- **Keeping the PC awake counts the AIs on every desk.** A desk you are not
  looking at keeps its tabs' state current, so an AI working there keeps the PC
  awake for as long as it works.

### Removed
- **The ? no longer offers to send a question to GitHub as an issue.** A
  question and its answer can hold names, paths and work of your own, and an
  issue is public. Nothing you ask the ? leaves this PC except for the AI that
  answers it.

### Fixed
- **An @ typed straight after Japanese opens the list of tabs.** "直して、@" or
  "codexに@" now offers the tabs as "... @" does; an @ inside an address
  (user@example.com) still does not, and a picked badge after Japanese takes
  no space in front.
- **An AI that answered another tab says its line in the language on screen.**
  It was asked for the person's language and took it from the other tab's
  ask, which is often in English; it is now told the language by name.
- **A phone's moving code lets in one device, even when it reaches both doors
  at once.** The code is held while it is being used, so the same code sent
  to the address and to the loopback at the same moment opens only one.
- **A check's log whose last line alone is too long to show keeps that line's
  end.** It used to open empty; it now shows the end of the line and says the
  line begins part way.
- **The usage figures belong to the account they were read for.** After an AI
  CLI signed in as another account, a reading that failed showed the previous
  account's numbers; they now go, and the new account is asked at once.
- **A far machine's ports show the newest answer.** Asking twice, an older
  answer that came back late replaced the newer list.
- **Closing a panel called up over the right-hand column goes back to the
  panel you chose.** It fell back to the first panel of the strip.
- **A DevTools closed straight after opening does not stay attached to its
  page.** A session that arrived after the DevTools closed is let go at once.
- **A phone moving to the PC's new address is not let in on doors that have
  since changed.** The one-time code a watching phone is handed when the
  board moves now only opens the board while its link and password are the
  ones it was handed behind; after either changes, the phone is told to scan
  the QR code again. "Disconnect" drops the codes waiting to be used.
- **A phone that could not be let in at the new address is told why.** A phone
  taken off the list of devices, or one the PC could not note down, was sent
  to a board that did not know it. It now says which it is, and a failure to
  note it down is tried again with the same code.
- **A very long check's log is no longer held whole before being cut.** Only
  its end is kept as it downloads.
- **A pick is counted on the page when it is kept.** A press that came too
  soon after the last one showed as picked while the app turned it away; the
  page now counts what the app kept and says when a press was too soon. The
  second press of a double-click is not a second pick.
- **Keeping the PC awake never claims to hold a machine it cannot.** Outside
  Windows it said the PC was held while nothing asked the system. A Linux
  machine (the server version) is now held with systemd's inhibitor lock, and
  where the system refuses or cannot be asked, the lower row says so.
- **An AI's settings file on another machine is replaced only while it is still
  the file the change was worked out from, checked on that machine as the new
  file goes in.** The last moment between reading it here and writing it
  there is gone.
- **A check's log whose line only looked stamped opened instead of stopping
  the program.** A line starting with something shaped like a time stamp,
  with a letter of more than one byte where a digit belongs, was cut in the
  middle of that letter. Such a line is now shown as it is.
- **A long check's log opens on its first error.** A log too big to show whole
  keeps its end, and the jump to the first error did not account for the
  lines cut from its start, so it landed on the wrong line or on none. It now
  lands on the error, and opens at the top when the error was in the part
  cut away.
- **An AI's settings file on another machine is not written over a change made
  there meanwhile.** It is read again just before being written; if it changed
  since, what to write is worked out again from what is there now, and a file
  that keeps changing is left alone with a line saying so.
- **A page that is being picked on cannot fill the list with anything it
  likes.** What a page reports as picked is kept only at the size and pace of
  what the page's own script sends for a person's press; a report larger than
  that is dropped with a line saying so.
- **With the screen run as a program of its own, a locked secrets file says
  where its password goes.** The master password is not typed into that
  window (it would have to travel over the board), and starting up only said
  the secrets had been skipped, as if somebody had pressed cancel. It now says
  the password is typed in the program's own window, and how to get that window
  back; setting or changing it from the menu says the same. The settings and
  the ? already worked from that window, through the same pages a phone uses.
- **Nothing is written into an AI's settings on another machine without
  asking.** The hook that lets an AI on a server or a MicroVM report what it
  is doing was written into that AI's settings file there on its own. It is
  now asked about first, per machine and per AI, on the window or a phone,
  showing that file as it would be; without "yes" nothing is written and the
  tab's state is read from its screen. Unticking the AI on that machine's page
  under Settings > Where it runs takes this app's entry out the next time the
  machine is reached, leaving the rest of the file and a `.bak` beside it.
  Removing a server can take the entry out first. A machine an earlier
  version already wrote into is asked about once: keep it, or take it out.
- **A Claude Code tab stays "at work behind its prompt" while its helpers
  run.** When Claude hands work to a helper (a subagent) in the background
  and ends its own turn, the tab went blue (answered) whenever the helper was
  only thinking, and turned the ring colour only while the helper ran a
  command. The helper runs inside Claude, where no count of the tab's
  processes can see it. Claude's hooks now also say when a helper begins and
  ends, and the list of what still runs that Claude hands over at the end of
  each turn is read, so the tab reads BACKGROUND for as long as any helper is
  at work -- pressing Esc on the turn included -- and comes to rest when the
  last one ends. Something not heard of for three hours is let go of, so a
  lost report cannot hold a tab at work for good. Automation can say the
  same with `shikisha.set_helper` and `shikisha.set_running`.
- **Hooks agreed to earlier are asked about again before anything is added
  to them.** A new version that adds events to an AI CLI's hook no longer
  writes them on its own: the question at start comes back, showing the file
  as it would be and naming what this version adds.
- **A worktree an AI made for its own helper is no longer offered as one of
  yours.** Claude Code keeps a worktree inside the project
  (`.claude\worktrees\agent-…`) for each helper it runs apart. Those were
  counted among the project's found worktrees and offered for the desk, and
  a pull request's branch could be opened in one. They are now left to the
  tool. A project whose settings say its worktrees go in that very place
  keeps them as its own.
- **A MicroVM paused by somebody on purpose is not started again.** Only a
  machine paused by the longest run its E2B plan allows is started again at
  once while something works on it; any other pause is said on its
  terminal, and a key pressed there starts it. The quiet-moment restart also
  waits while the app has work of its own running on the machine.
- **A question for a tab on a desk not in front ends when its wait does.**
  It used to stay queued past its time and could be sent long after the
  asker had stopped waiting.
- **"Do not set up" at start takes out an entry this app put in before.**
  And a hook is not written when the file as it was cannot be kept beside it.
- **The bridge is not taken off a machine another copy of the app is
  using**, a resident bridge slow to answer is not replaced by a second, an
  update leaves older builds that may still be running in place, and a
  command cut off by its app going is told it may or may not have been done.
- **A page's DevTools stands in the page's folder.** Opened from the phone
  (and from the window alike), it was listed apart from every folder, far
  from the page it inspects. It now stands under the page's folder, and
  pressing "Developer tools" again brings forward only that page's own
  DevTools -- a page that merely carries its name is replaced rather than
  shown. Closing a page closes its DevTools with it.
- **A page's source, its DOM and a check's log stand in their folder on a
  server or a MicroVM too.** Opened for a folder on another machine, the
  read-only editor was listed in no folder at all; it now stands in that
  folder, on that machine.
- **DevTools can be read on a phone.** It was drawn at the PC's width and
  shrunk onto the phone, which left its lettering about a third of its size.
  On a phone watching it, DevTools is now laid out at the phone's own width
  and drawn with a pixel for every pixel of the phone's screen, and a press
  on it lands where it is seen. In the window it goes back to its own shape
  and size when the phone stops watching. (With the program split in two,
  DevTools takes the phone's width but is not drawn sharper than one to one.)
- **A page watched from a phone moves more smoothly.** Undoing each picture
  cost most of the relay's time in a development build; that part is now
  built optimised, and a page that changes ten times a second went from
  about 3.5 to about 9 pictures a second at the same load on the PC.
- **The wheel scrolls a full-screen program that asks for arrow keys.**
  Codex's transcript, and any program that turns on xterm alternate scroll,
  wants the wheel as up and down arrows and does not watch the mouse. The
  wheel scrolled the tab's own history instead, which a full screen does not
  have, so the tab stopped scrolling. Each tick now reaches such a program as
  three arrow keys.
- **An AI on a MicroVM keeps working past the longest run the E2B plan
  allows.** E2B pauses a machine once it has run for as long as the plan
  allows (an hour on the smallest), however much time it was asked for, and
  the work on it waited for somebody to press a key. The app now pauses and
  starts such a machine itself at a quiet moment in the last minutes of its
  run, which begins the run again without cutting anything off. A machine
  that reaches the end while something is at work on it is started again at
  once, and its terminal says that a reply an AI was receiving may have been
  cut.
- **A phone follows the board when the address it listens on changes.** When
  Tailscale connected after the program started (or dropped), or when only
  where the board listens was changed in the settings, the old address went
  quiet and a phone watching it kept trying it for ever. The phone is now
  told the new address and opens it by itself, let in on a one-time code
  rather than a token in its address; a phone that cannot reach the new
  address says so, and names it, instead of spinning.
- **A port listening on one address only opens at that address.** The ports
  panel opened every port at localhost, so a development server told to
  listen on the LAN address alone was listed and then answered nothing. The
  panel now opens such a port where it listens, and names the address on its
  line.
- **The phone settings say where the link is really reachable from.** They
  said only people on the same network could connect and that nothing was
  put on the internet. The address the board listens on is a Tailscale or LAN
  one, but a router's port forwarding, a cloud machine's public IP or a
  firewall rule can still carry the internet to it; the settings, the README
  and the security notes now say that, and that the program forwards nothing
  itself.
- **Text that ran past the edge of a terminal survives the window getting
  narrower.** Making a tab narrower cut every row at the new width, and the
  characters past it were gone for good -- the pseudo console does not draw
  the screen again after a resize. A long address printed before a resize
  came back two characters short at every row break, and opened nowhere.
  Lines that ran on are now laid out again at the new width, scrollback
  included, the way a terminal with scrollback does.
- **A program's file link that names another computer opens that computer's
  file, not this PC's.** A `file://server/share/file` link was opened as
  `/share/file` on the tab's own machine -- the name of the computer was
  thrown away. A link naming no computer, `localhost`, or the tab's own
  machine (as `ls --hyperlink` writes it) is still a file there. One naming
  another computer opens as its file share (`\\server\share\file`) from a tab
  on this PC; from a tab on another machine it is not opened, and the list
  says why.
- **A phone is told to stop picking with the button, not with Esc.** The pick
  button's description said "Esc on the page stops" on a phone too; on a
  screen with no keyboard it now names Stop picking.
- **Messages reach the screen when the program runs in two parts, or as a
  server.** "Saved", "could not read the page" and every other message the
  program says were left out of what a window over a split program, a window
  connected to a server, and a phone watching either one were given, so none
  of them saw it. They are there now.
- **An answer asked of another AI tab arrives when the AI finishes, even if
  its screen still looks busy.** A Codex tab could go on looking busy after
  its turn was over, and the answer waited in its record until something on
  screen changed -- once, for a whole night. The tab's own record says when a
  turn ends (Codex and Claude Code both write it), and that is now read too.
  Why a tab still looks busy is written to hooks.log when an answer is held
  back for a long time, and every change of a tab's state is logged whether
  automation is on or off.
- **A Codex tab still at work reads as working, even when its screen looks
  idle.** A Codex that lost its connection mid-answer waits minutes before it
  asks again, and all that time its screen and title look exactly like a
  Codex with nothing to do. The tab now also reads Codex's own record of the
  conversation, where a turn begun and not yet ended is work -- on this PC,
  on a server over SSH and on a MicroVM alike. A paused MicroVM is not asked,
  so reading it never wakes one.
- **An answer asked of another AI tab is the answer to that question.** Asked
  the same thing twice in a row, a tab could be handed the first answer for
  the second question; and an AI that answered "still waiting", left the wait
  running and was woken by it could be handed that first reply instead of
  the one it went on to give.
- **Switching desks no longer sends a message into the wrong tab.** Text
  still going over to a tab when the person switched to another desk went on
  into whichever tab of the new desk sat in the same place, and its Enter
  with it; the tab it was meant for kept it unsent in its input box. It now
  goes to the tab it was meant for, on whichever desk that is.
- **An AI tab on a desk not in front answers what it is asked.** Its
  conversation is found as it is for a tab in front, so its answer is read
  from its record rather than guessed from its screen, and a question for a
  tab on another desk waits until that desk is shown again rather than
  failing.
- **An answer from an AI on another machine is not an older one.** When how
  long its record was at the moment of asking could not be found out, the
  question could be matched with an earlier one of the same opening words;
  the answer is read from its screen then.

## [0.22.1] - 2026-09-29

### Added
- **The ? answers from the manual, and can search the source code when that is
  not enough.** Every question now carries the manual of the version running,
  so how to reopen a closed tab or which key does what is answered from it.
  Under an answer, "Not what you were looking for?" fetches this version's
  source once and has the assistant AI read it (read-only). What only the code
  could answer can be sent in as a GitHub issue, from a form you read and change
  first and GitHub's own page after it.

### Changed
- **The program with no window is called `shikisha-server`.** It was
  `shikisha-serve`; the program, its manual page (`man shikisha-server`) and
  the Linux downloads carry the new name. The package is still `shikisha`, and
  the service is still `systemctl --user … shikisha`.

## [0.22.0] - 2026-09-29

### Added
- **One AI tab can hand a job out to others and see it through.** Ask an AI
  to, say, have <@claude> implement something and <@codex> review it until
  nothing is left, and it becomes the job's lead: it adds tasks, assigns them
  to the tabs you named with @ (or AI tabs it opens itself), and waits in an
  inbox that keeps every report, question and stop until it is dealt with.
  Workers report how it went and ask the lead, not you; a decision that is
  yours (merging to main, say) is asked of you. A card shows the job's tasks
  and who is on each, and its Stop ends the whole job. A job closes only once
  nothing is left open. How many assignments a job may make and how deep jobs
  may nest are under Settings > Limits on handing work.
- **A bridge for servers and MicroVMs.** Ticking "Put the bridge on this
  machine" (Settings > Where it runs > the machine) puts a small program
  (about 1 MB) in `~/.local/share/shikisha/bridge/` there, so the AI tabs on
  that machine have the `shikisha` command too: they can be handed tasks,
  report back and ask their lead, and Find and the conversation reader run
  there and send back only the answer. It runs only while this app is using a
  tab on that machine, and unticking the box deletes it.
- **A Chat panel in the right-hand column** shows what was said in the AI tab in
  front, newest first, and who really sent each line: you at this PC or from
  afar, another tab, a job, or automation. Checkboxes narrow it to what you sent,
  what an AI sent, the AI's replies, tool runs and events (a question answered
  and by whom, a stop and by whom); typing narrows it at once and then searches
  every conversation the tab had, tool output included. Lines can be pinned and
  given a note. What only the app saw is kept in `data/conversations.db` without
  any of the words; pins and notes in `config/conversation-marks.json`.
- **The conversation panel searches every conversation, too.** One search box:
  under it, "This conversation" narrows the one being read, and "Every
  conversation" lists what the search of every machine found -- which tab's
  conversation each is, who said the words (you from the phone, another tab, a
  job), a pin, a note that holds the words. A row opens that conversation in the
  panel at the place it was found. Resume over it reopens it where it was had;
  when that worktree was removed, it offers the branch made into a worktree
  again or one of the desk's folders, and writes nothing into the settings
  until one is chosen. Find (INDEX, the palette) opens the panel this way.
- **`shikisha.tab_conversation` reads another tab's conversation the way the
  phone's reader does**: from the CLI's own record, on this PC or on the server
  or MicroVM the tab runs on, so a long answer comes back whole. Through the
  pipe or MCP, paged with `want` and `before`.

### Changed
- **Find reads every record all the way through**, not the first 512 KB of the
  newest 400, and matches only what was said or run: a word that appears only
  in the folder a conversation ran in no longer matches every conversation had
  there. This PC's records are searched away from the window, and a search
  gives way to the next one typed.
  Servers and MicroVMs are searched the same way. Where the bridge is on the
  machine, the search and the reading run there and only the answer comes back;
  elsewhere, what their records note about themselves is taken out there, and
  what is left is judged here.
  Find says when a machine could not be searched, and when a search stopped
  before the end, instead of showing either as nothing found; a match inside a
  long stretch of tool runs is always kept on the page it opens.
- **The `shikisha` command in every tab takes the commands' own names.**
  `shikisha ask_tab ID "..."` is `shikisha.ask_tab("ID", "...")`: the first word
  names any command Lua has, the rest are its arguments (JSON where written as
  JSON), under the tab's permissions. `ask`, `run`, `do` and `tabs` are now
  `ask_tab`, `tab_run`, `browser_do` and `tab_list`, and the old names say so.
  The skill is rewritten with the new names the next time the app starts.
- Asking an AI on a server or a MicroVM with @ brings its answer back from the
  record kept on that machine, whole, instead of what fits on its screen.
- **Installing an update says how far it is, and the window keeps answering.**
  The press on "Install and restart" is answered at once; the files are replaced
  away from the window, under a bar that moves by the megabyte, and "Starting
  version …" is said before the window closes and opens again. Unpacking a
  download has a bar too, and the Store copy shows the Store's own percent.

### Fixed
- The update's progress bar was drawn only at phone width; at window width it
  had no height.
- A command written with a Windows path (`C:\...\claude.exe`) is known as
  the AI it runs when it is started on a Linux server, so a tab that runs
  without asking is shown as such there too.

## [0.21.0] - 2026-09-28

### Added
- **@ in the input bar hands work to another tab.** The @ button (or an @ typed at
  the start of a word) lists this desk's other tabs, nearest first, and a pick
  becomes a chip in the text; what is sent names the tab as `<@id>`, the way
  Slack does. The AI in front hands it on with the `shikisha` command every tab
  now has on its PATH: `shikisha ask` another AI and read its reply,
  `shikisha run` a command in a terminal and read its output, `shikisha do` a
  goal on a web page through that page's own 🗣 run. A terminal or a page is only
  driven when the person named it with @. The first @ asks before writing the
  skill that teaches the AI this (Settings > AI agents takes it out again).

### Changed
- **A finished turn's reply is read from the CLI's own record.** What an AI said
  is taken from the conversation file the CLI keeps (Gemini's too), counting only
  what was written after the turn began, so the previous answer can never pass for
  this one. The copy scraped off the screen is used only for CLIs that keep none.
- On a phone, Backspace is the first key of the key row, and the input row no
  longer has a ⌫ button of its own.
- A model tab keeps one conversation: a line another tab hands it goes into the
  same chat as a line typed at it, shown with who sent it, and the model
  answers with the earlier turns in front of it.

### Fixed
- An idle Codex tab reads as done again: the app's own MCP server and Codex's
  helper process are no longer counted as work in progress.

### Removed
- **The 🎯 target panel.** Aiming an AI at another tab and having it write Lua
  every turn is replaced by @ and `shikisha ask / run / do`. Its limits stay, as
  Settings > "Limits on handing work".
- **AI-vs-AI discussions.** The desk's discussion card (participants, order,
  judge, stances) and the topic banner are gone; @ another AI does the same
  job from the input bar. A `discuss` block left in a settings file is ignored,
  and discussion records already saved still open in the result view.

## [0.20.0] - 2026-09-27

### Added
- **The AI starts a machine's server.** A folder on a MicroVM or a server
  has "Have the AI start the server" in its list of ports. How a server is
  started differs from project to project (PHP, Python, Node...), so the AI
  that machine has reads the project, installs what is missing, starts it in
  the background so it keeps running, and says the port, the log and how to
  stop it -- in a tab of its own. On a MicroVM it listens on every address,
  which is how its addresses reach it; on a server only on 127.0.0.1, which
  is carried over SSH.
- **What a server listens on opens in a browser tab here.** A folder on a
  server reached over SSH has "Open the server's ports" on its menu: the
  ports its own user listens on (a development server started in a
  terminal there), and each one, opened, is carried over the SSH connection
  to 127.0.0.1 on this PC -- the same number when it is free -- and opened in
  a browser tab. Nothing on the server is opened to anyone else.
- **A worktree on a server is deleted there.** The red "Delete" on a
  worktree's menu, and the git panel's clean-up after its pull request, work
  on a folder on a server reached over SSH: git there removes the worktree,
  and its branch stays in the project's repository on the server, as one here
  does. Something not committed stops it and is said first, before anything
  is closed; the project's own folder there is never removed.
- **A terminal on a server whose connection goes is opened again.** A
  server's entry has a connection check (every 30 seconds unless it says
  otherwise, shown as a value in its form, 0 for none). Three checks with no
  answer are a connection that is gone -- a router that forgot it, this PC
  asleep -- and the terminal says so; once the server answers again, the tab
  is opened again on its conversation. A shell ended with `exit` ends its tab
  as before.
- **Work in a folder on a server goes to an AI the server has.** The server
  is asked which AIs a login shell there finds (again every 10 minutes), and
  merging, fixing CI, a pull request's conflicts, the quick buttons, a tab
  added in the settings and the worktree dialog's "AI" choose from those --
  the one chosen in the settings when the server has it, else the first it
  has. A server with none says so rather than typing a command that is not
  there.
- **The worktree dialog says whether a server's AI is signed in.** Every
  worktree on a server shares its sign-in, so signing in once in the
  checkout's tab is enough; the dialog says whether that has been done, with
  the tab a press away.
- **The editor and the file list work on a MicroVM.** Beside a folder on a
  MicroVM (or on a server over SSH), the column's file list shows that
  machine's files, the search by name and by what is inside runs there, and a
  file opens in the editor and saves back to that machine -- in its own
  encoding, and refusing to land on a file somebody changed since it was read,
  as on this PC. While the AI in a terminal on that machine is working, an open
  file follows what it writes; when everything there is still, nothing is asked
  of the machine, so a paused MicroVM stays paused.
- **A project's worktree creation rules, on a page of their own.** The
  project's settings are pages now, chosen the way a desk's are -- a banner
  that lists the projects, and under it Worktree Creation Rules, Basic, git
  and Setup. The rules are the three things every worktree of the project is
  made with: the name in front of its branches, **where its folders go**, and
  the **files it inherits from the original** (the card that was "What a new
  worktree gets"). Each is one line of what it is now, opened with Change.
- **Worktree Placement.** A project says where its worktrees go, and what the
  place is measured from: `{worktrees}` (the app's place), `{origin_folder}`
  (its checkout), or an absolute path -- with `{project}` and `{origin}` for
  its name and the checkout's. Nothing written is `{worktrees}\{project}`,
  shown as it is written. Beside the checkout (`{origin_folder}\..`) each
  worktree is named `<checkout>-<name>` and stands at the checkout's depth,
  which is what a site served where it stands needs. The app's place, beside
  the checkout, or a folder picked are a press each; the page shows where a
  worktree would really be made, and refuses a place inside the checkout or
  one that does not say what it is measured from. A machine reached over SSH
  says where its worktrees go the same way.
- **Host-dependent projects.** A project a server or another program reads
  where it stands (an `.htaccess`, a `web.config`, a path through `htdocs`) is
  offered the place beside its checkout when it is added -- written into its
  rules, to keep or change, and never assumed behind them. What counts as a
  sign is under Settings > Worktrees.
- **Set up with AI.** On the files a worktree inherits, the assistant AI reads
  what each ignore line matches -- how large it is, and which files name the
  checkout -- and proposes Copy, Copy and replace, Link or Leave out for each,
  with a reason. "Is this right?" shows every line of a file a replacement
  changes, before and after, and nothing is saved until it is pressed. What
  was told to the AI is kept with the project for the next time.
- **A replacement can write the worktree's own name.** `{name}`, `{folder}`,
  `{origin}` and `{origin_folder}` in what a copied file's text becomes. A
  server reads the files by its own path, not this PC's, and the folder's name
  is the part the two share.
- **What each line of the ignore files holds**, in size and files, and for a
  large copy the fact that it is copied into every worktree -- with a link
  offered in its place where one can be made and the project is not served
  where it stands.
- **A project just added goes through its rules on the way to its first
  worktree**, in a dialog over the board -- the settings do not come up
  around it. Keep and continue is one press; a change made there is saved on
  the same press, and the worktree dialog opens with it.
- **MicroVMs: a project worked on in the cloud, the same way it is on this
  PC.** "Add a project" > "Clone onto a MicroVM" makes a machine for the
  project and clones it there -- its checkout, with a folder of its own on the
  desk -- and goes on through its rules to its first worktree. A project
  already here can have one too: choose a MicroVM under "Where it runs" in the
  worktree dialog. Every worktree is a copy of the checkout's machine as it is
  at that moment, on a machine of its own, so whatever was installed or signed
  in to on the checkout's machine is in each of them. A MicroVM is chosen the
  way an AI's connection is: the ones there are, and last "+ Add a MicroVM",
  the settings' own form over the board.
- **A MicroVM pauses instead of ending.** Untouched for its minutes, it
  pauses and keeps everything; a request to one of its addresses -- a webhook
  included -- or opening it again starts it where it stopped. Deleting its
  folder deletes the machine.
- **A MicroVM signs in to the git server without holding the token.** The
  project's git account is put on the machine's requests to the server on the
  way out, so nothing running in it -- an AI included -- can read the token,
  and a paused or copied machine carries none of it. What it signs in as is
  said before a machine is made; a token that never ends and may reach every
  repository is said as that, with a fine-grained personal access token as
  what to use instead -- and nothing stops somebody who chooses it anyway.
- **Public URLs.** A folder on a MicroVM lists, from its menu, the ports a
  server started there listens on, each with the address it answers on from
  anywhere, a press to copy.
- **A MicroVM comes with the AI, and with what the project needs.** "Clone
  onto a MicroVM" -- and the worktree dialog, when it makes a project's first
  checkout on one -- has "AI to install": Claude Code, Codex CLI, Gemini CLI
  or Aider, installed on the checkout's machine with its maker's own command,
  the assistant AI chosen from the start. The project's Setup page has
  "MicroVM setup": the AI, and a machine setup of one command per line (a
  language, a server, a database), which "Set up with AI" writes from the
  project's files and what the machine already has, shown before anything
  is saved. It runs once on the checkout's machine -- when the checkout is
  made, when the project goes on from its rules, or on "Save and run on the
  MicroVM" -- and every worktree copied after has it. The page says, for each
  machine, whether it has what is written now.
- **Work on a MicroVM is a row on the board, not a page held.** A project
  being cloned onto one, and a checkout's machine being prepared, each stand
  as a row under the project -- "Making the MicroVM", "Cloning the repository
  onto the MicroVM", "Installing the AI and the machine setup" -- with a ✕ to
  stop and, failed, Try again and Close, the way a worktree being made does.
  The dialog or the settings close the moment it starts, and the board opens
  what comes next by itself: the project's rules after a clone, the worktree
  dialog after "Save and continue". An install is not run again on a machine
  that has it.
- **A folder on a MicroVM opens on the AI its machine was given.** A checkout
  prepared with Claude Code, and every worktree cut from it, opens on Claude
  Code -- typed into the terminal there once it stands in the folder, the way
  a worktree here opens on what its original runs. A machine given no AI opens
  on its shell, as before. (The AI's proposal for the machine setup ends in
  "Put in the field", not a second "Save": it fills the field, and "Save and
  run on the MicroVM" is the next press. And the rules page of a project just
  cloned onto a MicroVM has one way on, "Set up the MicroVM and continue",
  which puts what is written on the checkout's machine and goes on to the
  first worktree -- not that beside a "Save and run on the MicroVM" that did
  half of it.)
- **Projects of different GitHub accounts share one server.** The SSH clone
  page has an optional GitHub account field, for a server that uses several
  accounts: empty uses the server's git as it is, and a name typed there --
  the accounts GitHub CLI on the server holds are suggested, asked of it
  while the page is open -- goes into the clone's address
  (`https://login@github.com/…`, never a token). GitHub CLI, asked by git
  with a name, hands over that account's token and no other's, so each
  project signs in as its own account whichever one is in front; signing a
  second account in adds it rather than taking the first one's place. The
  sign-in step names the account to sign in as in the browser.
- **A server whose git cannot sign in to GitHub is walked through it.**
  When a clone onto a server stops for want of a sign-in to GitHub, a step
  opens as the MicroVM's AI sign-in does: the server is looked at, and the
  commands that give its git a sign-in are drafted for what it runs -- GitHub
  CLI installed its makers' way for that system (left out when it is
  there), `gh auth login`, `gh auth setup-git` -- each with a copy button
  and nothing that runs it: the person reads it, pastes it into the
  server's terminal shown in the step, and presses Enter. The step asks the
  server every few seconds whether the repository can be read yet, and
  "Clone again" tries the clone's row again. The terminal is put on the
  desk for the step, in the folder the clone was to go in, and taken off
  when the step closes.
- **A clone onto a server that cannot sign in says what to set up there.**
  A private repository on a server whose git has no sign-in failed with
  git's bare "could not read Username"; the row now says the server's git
  could not sign in and how to set it up there (gh auth login, or the
  server's SSH key with a git@ address), with git's own line under it. The
  clone page says the same before anything is pressed.
- **One page for an SSH host, with cloning and adding a folder as tabs.**
  "Add a project" has one way in for a server, "SSH host": the server is
  chosen at the top -- with "+ Add an SSH host" last -- and under it the
  two things to do there are tabs: Clone (the address, the account, where
  on the server) and Add a folder on the server (walk to it and add it,
  asked for no address and no account). The "where" switch that turned the
  first page's cards into a server's is gone; everything it reached is on
  the server's page.
- **An SSH host added from the board can sign in with a password.** The
  form had only a key file, and a server that takes a password could not be
  added there. "How it signs in" now chooses a key file or a password; the
  password goes to the secret store under the name the connection reads it
  by, never into the settings file. The button that fills the form from
  `~/.ssh/config` says so ("Read from ~/.ssh/config"), and an alias with no
  key file there is taken as one signed in to with a password. A server
  added a moment ago stays chosen on the clone page while the settings the
  board has catch up.
- **"Clone onto an SSH host" is a page of its own, laid out as the MicroVM
  one is.** The address; the server chosen from the ones in the settings,
  with "+ Add an SSH host" last; and where on the server, which is the
  server owner's to say -- typed, or walked to with the same folder walker the
  "open a folder there" page uses. The server's own git clones and nothing
  is installed there: a server is set up by its owner before it is joined.
  A checkout of the same repository already where the clone would go is
  taken in as it is; another repository or a folder that is not one there
  is said, and nothing is touched. A project cloned onto a server goes on
  through its rules to its first worktree, as a MicroVM one does. The
  clone itself is a row on the board, as a MicroVM's is: the dialog closes
  on the press, the row says "Cloning the repository onto the server", and
  a refusal stands on the row with Try again and Close.
- **A terminal on a MicroVM whose link died without a word takes itself up
  again.** The stream carrying a terminal can be dropped on the way with no
  word to this end: typing still reached the shell over there, and what it
  printed never came back, so the screen stood still and looked deaf. The
  far end speaks at least every fifty seconds; a stream silent for well past
  that is taken for dead, and when the machine is running the same shell is
  taken up again on a fresh stream. A paused machine is left paused, and the
  next thing typed wakes it.
- **A file attached from the input bar reaches a folder on a MicroVM or a
  server.** It was saved beside the folder on this PC -- under a `C:\home\…`
  that exists nowhere -- and the AI over there was handed that path. Now it
  is checked here as before, sent up into the folder there (`.SHIKISHA/tmp/`,
  with its own ignore beside it), and the path typed is the machine's own.
- **A terminal on a MicroVM wakes the machine when it is typed into.** A
  machine untouched for its minutes pauses, and the stream carrying the
  terminal ended with it: the screen stayed, and typing went nowhere, with
  nothing said. Now the terminal says the machine has paused, and the next
  thing typed wakes it and takes the same shell up again -- the shell and
  whatever runs in it (the AI included) sleep with the machine and are there
  when it wakes; only one that has ended gets a new shell in its place.
  Nothing wakes a machine by itself: a terminal left open is not somebody
  working in it.
- **A project cloned onto a MicroVM asks for the AI's sign-in before its
  first worktree.** Every worktree is a copy of the checkout's machine,
  sign-in and all, so one cut before the sign-in has none -- and the way
  through went straight from the clone to the worktree dialog, leaving two
  Claudes signed in to nothing. Now, once the machine is ready, a step over
  the board -- as big as a project's settings page -- asks for the sign-in in
  so many words, with the checkout's own AI terminal drawn inside it (from
  that tab itself, so it is the same on a phone) and brought in front behind
  it, where keys go; a sign-in done there is seen within seconds. The
  terminal in the step takes a paste (Ctrl+V, a right press, or a paste
  anywhere in the step) and, beside it, a help for a sign-in done in a
  browser: the address the AI printed, to copy or open, and a field for the
  code that comes back, sent to the terminal with Enter -- a help only, and
  the terminal stays the way when an AI prints something else. Next goes on to the project's rules either way (a key given
  another way is a sign-in this cannot see), Later puts the step away. A
  machine that already has the sign-in -- a key put in by the machine setup
  -- is never shown the step.
- **"Add a project" works from a phone.** Cloning a project, making a new
  one, cloning onto a MicroVM, listing a server's folders and writing a
  server into the settings were refused from afar without a word, so the
  dialog on a phone waited for an answer that never came -- "checking how it
  signs in…", "starting" -- and looked stuck. They reach no further than the
  worktree dialog already does from a phone, and are let through.
- **A folder on a MicroVM or a server is named and summarised too.** Its
  heading and summary are written from what the input bar sent its AIs, the
  way a folder here is written from what its AIs are asked; the record the
  AI keeps of its own conversation is on that machine, so what is typed
  straight into the terminal there is not read. A worktree made there with
  "name it from the work" starts on its branch's name, as one here does.
- **The git panel works on a folder on a MicroVM or a server.** Beside a tab
  whose folder is on another machine, the panel -- status, diff, staging,
  commit, history, branches, fetch, pull, push, catching up, untangling a
  merge, the AI's commit message -- runs its git on that machine, in that
  folder, and reads as it does here; the automation's `git_*` commands and the
  pull request pages do the same. Of the account, only the commit identity
  travels: the machine signs in its own way (a MicroVM at its proxy), and a
  token never leaves this PC. A new MicroVM is also told who its commits are
  by -- the account's own name and address, else the login and the no-reply
  address GitHub keeps for it, asked of GitHub from the machine -- so neither
  the panel's commit nor the AI's is refused for want of an author.
- **The worktree dialog says whether the checkout's AI is signed in.** A
  worktree on a MicroVM is a copy of the checkout's machine, sign-in and all,
  so one copied before the sign-in has none. On a MicroVM the dialog asks the
  checkout's machine -- the line each AI's profile gives, in a login shell
  there: Claude Code's credentials file or its key, Codex CLI's, Gemini CLI's,
  and for Aider the keys it reads -- and says "not signed in yet, sign in
  first in the checkout's tab", with that tab one press away; a sign-in done
  meanwhile is seen without closing the dialog. Nothing is stopped: a key
  given another way is a sign-in this cannot see.
- **"Clone onto a MicroVM" asks which git account the machine signs in as**,
  on screen: the app's accounts, the ones for the address's owner first and
  the first of them chosen, and this PC's git last -- two accounts can be for
  one owner, and which one is not decided behind the dialog.
- **A small MicroVM is given a swap file.** The service's plain image has half
  a gigabyte of memory, on which an installer that unpacks in memory was killed
  partway through. A checkout made on a machine with less than a gigabyte gets
  a gigabyte of swap on its disk, once, before anything is installed. Claude
  Code is installed with its maker's own installer, which needs no Node.
- **A project checked out on a server is one project with its checkout
  there**: the folder added over SSH is written as the project's checkout on
  that machine, and where its worktrees go there is on the project's rules
  page, beside this PC's.

### Changed
- **Instructions to the AIs are in English only; they answer in the screen's
  language.** The agents' briefs, protocols and what is sent back each turn
  (browser operation, operating another tab, discussions), the model
  system prompts and the pieces put into the CI and tab prompts were kept in
  two languages, which drift apart. They are written once, in English, as
  the git prompts are, and each asks for what a person reads to be in the
  language of the screen. Records, buttons and notices stay translated.
- **A worktree's folder is named for its work in one piece**: `feature/login`
  is the folder `feature-login`, no longer `feature` with `login` inside, and
  the project's branch prefix is left off it. Worktrees already made stay
  where they are. The same on a machine reached over SSH.
- **A placement already written says what it is measured from**: a relative
  one becomes the checkout's (`..` is `{origin_folder}\..`), and a machine's
  place for worktrees gains `/{origin}`, where the checkout's folder always was.
- **Everything an ignore line matches is copied unless the project says
  otherwise** -- `.env` and folders such as `node_modules` included. A worktree
  without them is one that does not run; what is large is said beside the line.
- The worktree dialog sends only the rows changed in it, and asks again when
  the settings are read in, so a rule saved while it is open is the rule the
  folder is made with.
- **Where a project is on a machine is the project's, not the machine's.** A
  machine's "where the project is" and "where branches go" are carried to the
  project whose folders are on it, as its checkout there; a machine no folder
  is on keeps what it said until one is. "Cloud sandbox" is called MicroVM
  everywhere, and its minutes are the minutes before it pauses.
- **"Where it runs" is asked on every PC**, with the machines the project is
  checked out on, the ones it could be, and a MicroVM to add.
- **Adding a git account asks for the name, the sign-in and the owners.** The
  display name, the server, the user name and the commit name and email are
  under one line, "More", open only when one of them is already written. The
  name is what the app refers to the account by; the display name is what the
  screen calls it, and says so.
- **The tools on a MicroVM trust its own certificates.** The sign-in to the
  git server is carried on a certificate of the service's that the machine's
  store holds; Node and installers with their own lists refused it, so an AI
  written in Node could not reach GitHub and an installer downloading from it
  stopped. Every checkout made there now points them at the machine's store.
- A command run on a MicroVM -- a clone, an install -- may take up to twenty
  minutes rather than one.

### Removed
- The warning under a line set to Link. It read as "deleting the worktree
  deletes the original", which never happens: the links are taken out first.

### Fixed
- **A machine's port opens as a tab of its folder.** Opening a port from a
  folder's list of ports put up a page of its own, in no folder: the row
  showed that page alone, and it was gone on the next start. It is now a
  browser tab written into the folder, beside its other tabs, and there
  again on the next start. An address anybody can open is kept as it is; a
  port carried to this PC (a server's, a private MicroVM's) is kept as the
  port over there, `far://PORT`, and carried again each time it is opened --
  the settings page takes that as an address and says what it is. A port
  pressed while the list was being asked again was said to be no longer
  listed; the list keeps what it said last while it asks.
- **"Public URL" on a MicroVM folder's menu shows its addresses.** Pressed
  while a terminal in the folder was at work, it did nothing: the list was
  hung on the folder's card, which is built again every time a tab in it
  changes. It is drawn where the menu was opened. The same held for a
  server folder's "Open the server's ports".
- **A machine's ports list only what was started there, one line each.**
  With no server of the user's running, a MicroVM or a server listed what
  its image runs as root -- SSH on 22, the port mapper on 111 -- as if they
  were the work's. The explanation looked like a choice, and each port took
  two lines. The list now opens under a heading that is read and not
  pressed; a port is one line that opens it in a browser tab, with a copy
  button for an address anybody can open. Every line of it wraps at the same
  width, and it stays inside the window.
- **A MicroVM taken off the list can be put back or deleted at once.** The
  settings' list of machines called a machine made in this run "being made"
  until the app was restarted, even after its folder was taken off a list,
  and offered neither putting it back nor deleting it. A machine is "being
  made" only until it is written down.
- **Deleting a MicroVM from the settings asks about its work first.** A
  machine whose folder was taken off a list is asked, as the board asks
  before deleting a folder, whether that folder has changes not committed or
  commits not pushed; with any, it is not deleted, and the refusal says to
  put the folder back on the list and push them first.
- **"Run on the MicroVM" pressed again while it runs is not lost.** A second
  press while the machines are still being prepared said it had started and
  did nothing, and the worktree dialog it was to open afterwards never
  opened. It now says it is running already, and the dialog opens once the
  one running is done. With settings saved since it began, it says so, and
  runs again with them once the first is done.
- **A MicroVM being set up says what it is doing.** Its row says which
  command it is on, of how many -- getting the machine ready, installing the
  AI, a line of the machine setup by its number -- and how long that command
  has run; stopped, it says it stops once that command has finished. A setup
  line's own words, which may hold a token, are shown only when asked for.
- **A MicroVM that could not be deleted can still be put back.** What its
  folder was is forgotten only once the machine is deleted, so a delete
  that failed on the way leaves it to put back on the list, and to be asked
  about its work again.
- **A machine that could not be reached is not said to hold work.** Deleting
  a folder on a MicroVM or a server, or a MicroVM from the settings, when the
  machine did not answer said there was work to commit and push; it now
  says the machine could not be asked, and to try again once it can be.
- **The same path on two machines is two folders.** A folder is its machine
  and its path: `/home/ubuntu/app` on staging and on production, or a
  project's checkout on two MicroVM entries, were one folder to the board --
  drawn once, with both machines' tabs under it -- and taking one off the
  list, renaming it, deleting it, or opening its settings could reach the
  other. Every folder is now known by its machine and its path, on the board,
  in what the page asks of the app, and in the settings; a page older than
  that, naming a folder by its path alone, still reaches the first of that
  path. What the board does on its own knows the machine too: a git, file or
  editor panel, a page and a split stand under their own machine's folder and
  are put away with it; the quick buttons, merging, fixing CI and a pull
  request's conflicts open their tab in that folder and hand it the AI that
  machine has; a folder's automatic name and summary, the issue a worktree was
  made for, the conversation a tab comes back on after a restart, and a
  worktree being made are each that machine's folder's alone. A tab added
  with no machine named goes into this PC's folder of that path.
- **A tab's own command on a server or MicroVM runs as it was written.** A
  command like `npm run dev && npm test` or `echo $HOME` had its `&&` and
  `$HOME` sent as text. Its quotes are the shell's too: `echo "a b"` printed
  the quotes, and an empty argument, or one with a line break in it, from a
  command written as a list was lost or cut the line short.
- **Closing the worktree dialog stops what it was asking.** Closing only hid
  it, and whether the checkout's AI was signed in went on being asked of its
  machine every minute, which woke a paused MicroVM and kept it running.
- **"Deleted" stays on screen.** Deleting a worktree writes the settings, and
  "settings read again" was said over "deleted", sometimes seconds later. A
  reload that says only that now leaves another message where it is.
- **Worktrees on MicroVMs are treated as the separate machines they are.**
  Each is a copy of the checkout's machine with a repository of its own, and
  several things assumed the one repository worktrees here share:
  - The worktree dialog opened from a worktree offered to grow from branches
    only that worktree's machine had, while the new one is copied from the
    checkout's machine. It now offers what the checkout's machine has.
  - The same branch could be made on two machines, since git on a new copy
    cannot see the others. A branch or place a folder on the desk already has
    is now in use, and the dialog asks the same question it asks here: that
    folder, or this one under another name.
  - Every call to GitHub -- the Issue tab, a branch's pull requests and CI,
    every few seconds while CI runs -- asked the checkout's machine for the
    repository, waking it for work done in another and keeping it from
    pausing. The repository, asked once and kept, is used instead.
  - Finding the folder a pull request's branch is on started every machine
    in turn; the one the board last heard is on it is asked first.
  - The settings called every folder on a MicroVM or a server "the original
    checkout", with no rename or delete. A worktree there is a worktree: its
    branch is renamed by git on its machine, and deleting it goes to the
    board, which asks the machine first.
  - With no folder on a pull request's branch, the message spoke of "this PC".
- **A pull request from a folder on a MicroVM offers where it can go.** The
  git panel's pull request form had nothing under "into": the list is read
  from git on that machine, and the line asking it carried
  `--format=%(refname:short)` bare, which a server's shell reads as a syntax
  error -- the whole line ran nothing and the list came back empty, with
  nothing said. Every word a far shell would read as its own is now quoted.
  The list is also asked of the folder the form is for, not the project's
  first folder elsewhere: each folder on a MicroVM is a machine of its own.
- **Bringing the latest in on a worktree grown from the server's default.**
  A worktree on a MicroVM or a server made with no base named is cut from
  `origin/HEAD`, and catching up asked the server for a branch called HEAD.
  It now fetches and merges the branch the default is.
- **A worktree on a server opens on what the server's checkout runs.** Asked
  to run "the same" as its original, a worktree cut on a server over SSH got
  one plain terminal, while a worktree here takes its checkout's tabs and one
  on a MicroVM opens on the AI its machine was given. It now takes the tabs of
  the checkout on that server -- its AI and its terminals there -- and a plain
  terminal only when that checkout has no folder on the desk.
- **A command tab added to a folder on a MicroVM appears.** The dialog says
  that a command left empty opens the machine's shell, and the tab was
  written down with nothing to run -- which the app counts as no tab at all,
  so it never showed. A tab of a folder on another machine with nothing
  written is now that machine's shell, so the ones already added appear too.
- **A MicroVM pauses when nobody has touched it, not while its AI is at
  work.** A MicroVM was given its minutes once, when the app first reached
  it, so it paused half an hour later whatever was running in it -- an AI in
  the middle of a long piece of work stopped with it. While a terminal on it
  is moving it is given its minutes again, so it pauses the set time after it
  was last in use, as the setting says.
- **An AI on a MicroVM comes back on its conversation when the app restarts.**
  A tab in a folder on a MicroVM started its AI without the conversation's
  arguments, so the app remembered a conversation the AI never had, and after
  a restart it said the conversation was gone and started clean. The line
  typed there now carries them as a tab here does: a new conversation under
  the app's id, and on a restart that conversation resumed -- looked for on
  the machine as the line runs, and started afresh under the same id when it
  is not there. A restarted tab on a machine that was already running also
  came up on a bare prompt: the line that starts the AI was sent to the shell
  by a name the MicroVM did not answer to, and is now sent by its process id.
  Quitting ends the shell on the MicroVM, so the next start does not put a
  second AI on the same conversation.
- **A tab added to a folder on a MicroVM offers that machine's shell.** The
  kind "Command" read "PowerShell / cmd" and offered both, and the line shown
  as what would run was this PC's -- a MicroVM is Linux. It says it opens the
  shell there, the line shown is what is typed into that shell, WSL is not
  offered, and an AI is not marked as missing because this PC lacks it.

## [0.19.0] - 2026-09-25

### Added
- **The git column says when it is the account, and where to put it right.**
  A fetch, pull or push that a server refused as the account -- 403, "not
  found" for a repository the account cannot see, a key the server does not
  know, or a credential git could not get at all -- is said as which account
  was refused and what the server said, under a button that opens the
  project's page at its git account card. Any other failure is reported as it
  came, with no button: a network that is down is not put right by choosing
  an account.
- **Settings > Git accounts, under AI agents.** The git accounts, and with
  them the GitHub accounts the credential store of git on this PC holds and
  the accounts GitHub CLI (gh) is signed in as,
  each with whether GitHub still accepts it, deleted with a press, and a
  token put in with another (into git's store the way a push that signed in
  leaves it, or into gh as `gh auth login --with-token` does). The window the
  account picker opens shows the same three cards, and comes back with a
  sign-in put into this PC's git chosen, as it does with an account made.
  Every one of them can be given a **display name** -- "for the client", "the
  company's" -- which is what the lists, the pickers and the worktree dialog
  then call it; a sign-in's row opens it, with Delete or Sign out at the
  left of that window.
- **Quick actions can be put in folders.** A folder is a button in the bar with
  the folder's drawing before its name; pressed, the bar shows what is inside,
  with Back first, as deep as the folders go -- the same walk the quick commands'
  folders take. Under Settings > Quick actions a folder is a row that says how
  many it holds: press it twice, or Enter, to go inside (Back is the first row
  there); let a carried row go over a folder to put it inside, and over Back to
  take it out. "+ Add a folder" makes one where the list is standing.

### Fixed
- **Closing the tab in front goes back to where you were.** A file opened
  from the file list and closed with its ✕ took the view to the Issue tab --
  the next row by number, which is drawn at the top of the list and was never
  next to anything. Now closing the row in front, with the screen undivided,
  goes back to the row that was in front before it: the shell the file was
  opened from, the tab a page was reached from, the INDEX board when that is
  where you came from. Only when that row is gone too does the view move on
  to a neighbour, and the Issue row and the settings page are never taken
  for one.
- **Every row's right-click has Rename and Edit.** A page, a git or file panel
  and an editor had neither, in the list on the left and on the tab over the
  pane alike; only a terminal did. Renaming one keeps the name automation
  calls it by, so the row stays the same row, and Edit opens that row's own
  settings.

### Changed
- **What git does is the project's, not the desk's.** The protected branches,
  and everything the AI is told when it writes a commit message, a pull
  request's title and description or an issue, or is handed a stopped merge or
  a failed CI run, are on each project's page in the settings (Projects > the
  project, or Project settings in a folder's right-click menu on the board).
  A desk held one answer for every repository on it, and a team's rules are
  its repository's: a client's project and your own sit on one desk and spell
  their commits differently. A desk's `git` is carried to its projects on the
  first start of this version -- a project a folder only named, or only stood
  in, is written down to take it -- and the desk's key comes off; a desk whose
  folders are not on this machine keeps it for the machine that has them. The
  folder page's "Set this folder's own" falls back to the project's. Edit on
  the ✨ buttons and on the git column's next step opens that project's card.
  `{language}` -- the language the screen is in -- can be written into the
  commit, pull request and issue prompts, as into the merge and CI ones, and
  the default commit and pull request prompts now ask for the message in it:
  a Japanese screen gets a Japanese commit message unless the project's
  prompt says otherwise. The ? panel and `docs/SETTINGS.md` list the
  project's page as a screen of its own.
- **The git accounts are the app's, not a desk's.** One list, under Settings >
  Git accounts, that every desk's projects and git tabs choose from; a desk's
  own `git_accounts` is gone and is not read, and a token is filed as
  `git/<name>`. The same move the AI providers made.
- **Nothing chosen is this PC's git.** A project that has chosen no git account
  fetches, pulls, pushes and reads its pull requests the way git on this PC
  already signs in, instead of refusing until somebody chooses -- most people
  never need to, and their git already works. Choosing is for the day that
  fails: a PC holding two GitHub accounts, or a repository this PC's sign-in
  cannot see. "This PC's git settings" is no longer a line of the picker, since
  it is what nothing chosen means; a choice of it written by an older version
  reads as nothing chosen. Each GitHub account the PC holds is a line of the
  picker whenever there is one, not only with two, and so is each account
  GitHub CLI (gh) is signed in as (`@gh:<host>/<login>`), whose token is
  asked of gh each time.
- **The account menu at the top of the git column is gone.** It was a choice
  made once and seldom changed, sitting where it read as something to change;
  the project's page is where it is made, and the refusal that needs it says
  so.
- **The AIs are one screen: Settings > AI agents.** The assistant AI, Yolo mode,
  the AI for automatic names and its model move there from Basic, joined by the
  **deciding AI** -- what picks the next move on a page driven in words, and
  answers a script's `ai_choose` -- and by the AI providers.
- **The AI providers are the app's, not a desk's.** One list, under Settings >
  AI agents, that every desk's tabs and scripts reach by name; a desk's own list
  is gone, and a `providers` entry written on a desk is not read. A key is filed
  as `provider/<name>`. The AIs installed on this PC head the list, marked as a
  subscription.
- **What an AI may be sent is agreed to on its row.** Open an AI under AI
  providers and tick "Send pages" and "Send pictures"; the row says how many are
  agreed. "Agree and run" beside a refused goal, and the picture tools' own
  question, write the same ticks. The desk's "Send pages to a model" and "Send
  pictures to the AI" are gone with it, and so is Desk > Browser: a browser tab
  still names its own two models, and follows the deciding AI otherwise.
- **The quick commands and the ideas open from any program.** Alt+Shift+K and
  Alt+Shift+M bring SHIKISHA-TERM to the front with them open, from the
  notification area too; pressed with the window already in front they open and
  close them as before. They replace Ctrl+Shift+K and Ctrl+Shift+M, which worked
  in this window only and are keys other programs use (an editor's "delete line",
  a browser's profiles) -- a key that works everywhere would have taken those from
  them. Ctrl+B k and Ctrl+B m still work. The keys are chosen under Settings >
  Shortcuts, in "Keys that work from any program".
- **Settings > Keys is called Settings > Shortcuts**, the name people look for it by.

## [0.18.0] - 2026-09-21

A phone watching this screen is sent it as video now, with the sound of the page
it is watching, and a mouse or a keyboard in another room works the board as one at
the window does. The ? beside the gear answers what a screen here is for and writes
into the box you point it at; a working folder's branch is named after the work; and
a tab comes back to the conversation it was having rather than a new one.

### Added
- **A screen watched from somewhere else arrives as video, not a run of pictures.**
  Every change to a relayed page used to be the whole picture compressed again from
  nothing and sent: measured against video, three times the processor and nine times
  the bytes, with nowhere to put sound. A phone now takes the same screen as video
  over a connection made straight to this machine, and says in the corner of the
  picture which of the two it is getting. Nothing here reaches the network on its own
  -- no public server is asked where this machine lives, which would publish somebody's
  home address as a side effect of showing them their own screen -- and where video
  cannot be had at all, on a network that blocks UDP or a page that will not be
  captured, the old way is still there and is stepped back onto within seconds.
  Windows uses the encoder it already carries; everywhere else VP8, behind a build
  switch, from a library that asks nothing of whoever builds this.
- **The sound of the page being watched travels with it, and nothing else does.**
  A screen that arrives without sound is half a screen: what is being watched is as
  often a video, a call or an AI reading something out as it is a terminal. Tapping
  the speaker on the phone opens what that one page is playing -- its browser and the
  processes under it, not the room. Another window, a notification, a call elsewhere
  on this machine comes back at zero, measured. Nothing is recorded until it is asked
  for, it stops when the picture stops or the speaker is tapped again, and it follows
  the tab being watched rather than staying with the one it started on. A screen
  somebody chose to share is not permission to listen to the room around it, and the
  way to be sure of that is to hold nothing.
- **A mouse points where it is pointing, and a finger keeps its trackpad.** The
  relayed screen could be aimed at one way only: a finger dragged an arrow around and
  a tap clicked wherever that arrow had got to. Right for a phone, where the finger
  covers what it is aiming at, and unusable with a mouse, which is already on the spot.
  The device is asked which it is and the first press corrects the guess. Pointing
  directly, a press lands where it was made, a drag drags, a double click arrives as
  one, and the pointer passing over the page is seen there. The switch between the two
  stands in the page's own row of controls, or on the "in control" banner where the tab
  shows none.
- **A keyboard on another machine types into the terminal itself.** The sub-input bar
  was written for a phone, whose soft keyboard stands over the very screen being typed
  at, and it had quietly become the only way in for everything that is not the window
  -- so on a laptop looking at the board from another room, keys pressed at a terminal
  went nowhere at all, with no error and nothing in any log. A touch screen keeps the
  bar; anything else types straight into the pane, caret and IME and menu keys, as at
  the window. A phone with a keyboard beside it still calls itself a touch screen, so
  the first key pressed with nothing focused says so and is handed on rather than
  swallowed. Whoever wants the other one says so: "Screen" in the keys panel hands
  typing to the terminal and is remembered for that machine, and the pen that summons
  the bar takes it back.
- **A change can be thrown away from its own row.** In the list of changes a row now
  drops what it holds -- after it has been asked, and shown the command that will run.
  What goes is said plainly for each case, because there is no way back: the changes
  not in the next commit, a new file removed from the disk, or every change to a file
  including what is already staged.
- **An AI typed into a terminal is noticed, and the tab is handed back when it goes.**
  A tab is its command, so somebody who opened a shell and typed `claude` was looking
  at an AI in a tab that went on calling itself a shell: no mark, no states, and the
  emergency stop with nothing to press. What answers it now is the tab's own job,
  which lists exactly the processes this tab started and nothing else on the computer.
  What a fence is built on has not changed hands: a restart still uses the command the
  tab was started with, because a title is a string the program in the tab chose.
- **The build stamp at the foot of the window is the button that copies it.** Which
  build is on screen is the first thing anybody is asked when something looks wrong,
  and the only way to answer was to read a timestamp and a short hash off the bottom
  of the window and type them into a message. Pressing the words puts the line in the
  clipboard. Nothing is drawn beside them: the stamp is already the first thing that
  bar gives up when the window narrows.
- **A working folder that is not on this machine says so in a card, with all four
  answers.** It used to be drawn with line characters in the terminal, and what could
  be done about it lived behind a ⚠ in the sidebar. It stands as a real card in the
  pane now, and carries the lot: put the folder here, choose another folder, look away
  until the next launch, or take the folder off the list. Fetching runs on its own
  thread and says which step it is on, so a clone of any size no longer stops the
  window for as long as the network takes. Looking away is held in memory and nowhere
  else, so the next launch shows the folder again, and anything that brings such a
  folder's tab to the front brings the folder back with it -- typing into a tab nobody
  can see is the one outcome this must not have. The worktrees git knows about and the
  desk does not list can be deleted from the line that names them, through the same
  question a folder on the desk asks and with the same refusal while anything in them
  is uncommitted.
- **A long message says how far it has got.** A terminal takes a paste one character
  at a time, so it is handed over a chunk at a time and paced by what it draws back:
  34,765 characters is twenty seconds of that, and for those twenty seconds the
  composer had emptied, the screen had not moved, and the only reading left was that
  the message had been lost. "Sending 35% - 34,765 characters" now stands above a bar
  at the top of the dock, which grows upward, so nothing moves under the finger that
  has just pressed Send.
- **A CLI can be asked, from a terminal, to report which conversation it is running.**
  That report is how the app knows a CLI has moved on its own -- somebody resuming a
  different conversation, a `/clear` -- and without it the books go on naming a
  conversation nobody is having, with nothing saying so until a restart brings the tab
  up clean. The real install had the hook in none of its CLIs; nothing had removed it,
  it had never been put in, and the only place that could have said so was a settings
  screen nobody had opened. A neighbour's entry in the same file survives both
  installing ours and taking ours away.
- **The ? beside the gear answers, instead of leaving.** Ask how something here is used
  or set up and the assistant AI answers in the language you asked in, from an index of
  this copy's own settings screens -- so the answer is about the settings you actually
  have, down to the words on the boxes. Under an answer that is about one screen stands a
  button that opens it; nothing opens until it is pressed. A floating panel on the window,
  moved wherever you want it and left there; a sheet up from the bottom on a phone. The
  manual on the site is a line inside it.
- **It can fill a box in for you.** With the ? open, press a box on the settings screen
  and it is marked; ask, and the answer is written into that box. What the box is called
  and what goes in it are read off the screen you are looking at, and its value is never
  sent anywhere. A box holding a secret cannot be picked at all, and saving is still
  yours to press.
- **A reference to every setting, written by the program.** `docs/SETTINGS.md` and
  `SETTINGS.ja.md` -- every screen, every box and the line under it, in the order the
  settings list them. It is written out of the settings screen itself, and a test fails
  if what is in the tree is not what the program would write, so it cannot come to
  describe a box that has moved. It is on the site and in the download.
- **The manual stops listing what ships by hand.** Its table of keys and its list of
  settings screens are written from the program, between marks in the file; the prose
  around them is still written by a person. A path it sends people down --
  "Settings > Basic > Deleting a worktree" -- now fails a test if the settings stop
  calling any of it that.
- **A working folder's branch is named after the work, the once.** A folder cut with
  nobody's name in mind starts on a name this app drew (`mighty-gannet`), and that name is
  what a pull request, a merge and every list of branches afterwards would have said. The
  first time the folder names itself from what its AIs were asked, the branch takes that
  name too -- `yourname/login-form-crash` -- and the folder stays where it is, tabs and
  builds with it. Only a name this app drew is ever written over, only while the branch is
  still on it, and never once the branch has been pushed, since renaming then would orphan
  the branch on the server and any pull request open on it. One line of git, written to the
  log in git's own words. A desk that would rather keep its drawn names turns it off under
  "Automatic names".
- **A project keeps the name that goes in front of its branches.** `yourname/` or `feat/`,
  typed once in the project's settings, goes in front of every branch made for it -- typed,
  drawn, or written by an AI afterwards.
- **Which AI writes those names, and how small a model it may use, are asked app-wide.**
  Under Basic, beneath the assistant AI: naming a folder is not the work the assistant AI
  was chosen for, and the smallest model a CLI has writes a name for a fraction of the
  tokens. A desk can still choose another AI, or a model connection, for itself.

### Changed
- **One thing's settings stand over the board rather than replacing it.** A panel's
  ⚙, a folder's or a tab's "edit" now open a sheet laid over the board they were asked
  from, wide enough to hold the settings' own two columns instead of folding them into
  the narrow arrangement meant for a phone. The gear that opens all of them still
  opens a screen, and a screen too small to leave any board around either of them is
  given the whole of itself.
- **An AI wears its colour on the tab being looked at, and on no other.** An
  unselected AI tab is the quiet row a terminal gets: name in the ordinary text
  colour, mark dimmed, left edge bare. Lit all at once, the colours were saying what
  selection says, and the tab that really was selected had nothing left to say it with.
  Nothing moves as tabs are switched -- weight is not colour -- and a summary of tabs
  that are put away is not a tab, so it keeps its colours.
- **Arriving somewhere hands the composer the caret.** The bar shows itself wherever
  there is something to type into, and then stood there empty-handed: a move to
  another tab or another folder is nearly always followed by writing something, and
  every one of those moves cost a click in the field first. The caret now follows the
  move into the bar, at the window and from anywhere else, whenever the bar is the
  thing standing there.
- **The relayed address bar keeps what is typed, and has a button that opens it.**
  Enter was the only door, and on a phone that key is as often the keystroke that ends
  a conversion as it is an answer to the box it is in -- the two cannot be told apart
  in time -- so what was typed opened nothing. The row is also rebuilt several times a
  second, and what was typed was kept only while the field held the focus, so closing
  the keyboard put the page's own URL back. A device that needs the button is given
  it, what is typed stays until it is opened or the page moves on (Esc gives the field
  back), and the manual stops saying the field opens http and https only: words have
  been searched for since the day it read them.
- **A tab says which folder it works in, or it waits -- with the folder to give it
  on the same screen.** A working folder left empty used to mean "beside the app",
  which came to whichever folder the app itself had been started from: the same tab
  worked in one place from the shortcut and another from a script, no screen said
  which, and an AI allowed to run without confirmation went to work there. Such a
  tab now waits instead, and its screen carries every folder this desk has, the
  button that moves it into the one chosen, and "another folder" for one the desk
  has never heard of -- so the answer is given where the question is asked, rather
  than in the settings. The tab bar's + asks for a folder while the tab is being
  made, for the same reason. Pages, file panels, the git panel and the editor need
  none, and neither does a terminal on another machine or a conversation with a
  model. Settings written before this keep working: the first start writes `"."` --
  the app's own folder, relative so it still means that on another PC -- into the
  groups that were relying on it, and the folder they were already using is now on
  screen and can be changed.
- **A tab that lost the conversation written down for it says so, and keeps saying
  it.** "Earlier conversation" in the caption used to go the moment you typed --
  which is usually a moment before you notice your conversation is not there. On a
  tab that lost one, the offer now stays until it is taken up, and it is in the
  warning colour rather than grey. A tab that simply starts clean in a folder that has
  been worked in before is unchanged: a remark, in grey, until somebody speaks.
- **A tab that comes up clean although it could have carried a conversation writes
  down why.** The log said so when the record had gone and said nothing in the other
  cases -- which is what made a whole desk's worth of lost conversations impossible to
  explain afterwards. Every reason is written now: the settings said to, the record is
  gone, or conversations were remembered for that CLI in that folder and none could be
  told to be this tab's.

### Fixed
- **Video arrives as fast as the pictures it replaced.** It was 382ms behind them --
  on a screen somebody is typing into, the difference between a relay and a recording
  -- and is now 78ms against their 54ms, the rest being what it costs to be video at
  all. Three things, each found by asking a measurement where the time went. Nearly a
  quarter of a second was a queue: the connection's thread waited on the socket and
  read the pictures afterwards, so on a screen that changes once a second a picture
  sat there until something happened to arrive from the far end. Another 84ms was the
  far end holding pictures back to smooth out a network, which is right for a film and
  wrong for this. And the encoder was set up for compressing a film: it held seventeen
  pictures before letting the first one out -- nothing at all for seventeen seconds on
  a page that changes once a second, which is a terminal, a form, almost anything
  being worked in. That is what "choppy at first, then suddenly smooth" was, and what
  made video look like something that simply never started.
- **Putting the window away no longer shrinks what a phone is shown.** Windows reports
  a minimised window as a small rectangle of its own -- 128x220 on this machine, not
  zero, so a guard against zero never saw it -- and the board laid itself out to that
  and relayed the page 128 pixels wide, which arrives on a phone hugely magnified.
  Putting the window away is exactly what anybody does once they are watching from
  another room, so this broke the thing they had walked off to use. It outlived the
  window coming back, too: what a phone is shown was measured once, when the phone
  first said what shape it was, and never again. Nothing is measured from a window
  that is put away, the board is held at the last size that meant something, and a
  window that changes size has its page measured again.
- **The settings, the manual and the tools stay at the foot of the sidebar however
  long the list above them gets.** They were held down by a margin that holds only
  while everything fits, so with enough projects and tabs to fill the bar the row
  became the last thing in a scrolling column and walked off the bottom -- reachable
  only by scrolling to the end of the list, on exactly the machine where that list is
  longest. It is stuck to the floor of the bar now, with the rows passing under it,
  and the drawer a phone pulls out is the same bar.
- **A key that types nothing is not swallowed by an empty input bar.** The bar was
  written for a phone, where every key is a soft one and the only thing to do with one
  is type, so Esc, Tab and the arrows stopped in the box -- and Esc is how a person
  stops an AI. Pressed with nothing typed, they go on to the program in the pane, at
  the window and from a browser alike.
- **A question the window puts up is put to a browser as that question.** What reached
  a phone or another machine was a screen of settings instead of the framed dialog the
  window shows, and a key pressed at it went to the terminal underneath rather than to
  the dialog.
- **Deleting a worktree no longer drags a folder put out of sight back onto the desk.**
  Hiding a folder takes its rows off the list but not out of it, and every place that
  moves the view on its own could drop it on one of those rows -- whereupon the view
  resting there was read as somebody asking for that folder. Deleting a worktree does
  exactly that: the row goes, the view steps onto the neighbour, and the neighbour was
  the folder nobody wanted to see. Which rows are drawn is one question in one place
  now, and where the view lands is settled once, after everything that could have moved
  it, by name rather than by a number renumbered against a list nobody is holding yet.
  A tab asked for still brings its folder back; a view merely carried there by rows
  moving underneath steps on to one that is drawn. And a folder put out of sight is
  still a folder on this desk, rather than being offered back by its own project as a
  worktree nobody has.
- **A page added from a folder's + stands in that folder.** It carried no folder while
  every panel beside it carries one, so it was drawn under no folder at all -- a row of
  its own below the whole list -- that folder's tab bar did not have it, and its + then
  added the next tab to the first folder. The pane that asked for the tab was also
  handed "the last row nobody is looking at", which is the new tab only when the folder
  it went into happens to be the last one; anywhere else the pane was given somebody
  else's tab, and when that tab's folder had been put out of sight the folder came
  straight back with it.
- **A worktree with nothing running in it answers the press its card invites.** The
  card wore a pointer and lit under the hand like every other row in the column, and
  then did nothing at all: the press only went through for a project's own folder. It
  now asks the same question the "+ Add a tab" line under it asks, so the row and the
  line are one door said twice rather than one door and a wall.
- **The line an AI says on its way to a tool is not filed as an answer.** An AI writes
  a line before every tool it reaches for, and those were kept exactly like an answer:
  read back with the tool calls stripped out, they ran together into a page of orphaned
  sentences. A record said in the same breath as the call that follows it is left out
  with the rest of the machinery, told by the shape of the call's name, so neither CLI
  needs a spec of its own.
- **"A reply arrived" is offered when something was actually said.** It was raised on
  the tab ceasing to look busy, which it does for a question, a redraw or a slow tool
  -- so the offer opened onto the page already on screen and looked like a button that
  does nothing. The newest page is compared with the one being read instead.
- **The ? answers a phone's own presses instead of reaching for the PC.** Both buttons
  in the panel asked the app to act, and the app acts on the PC: the manual opened a
  browser at a screen nobody was standing at, and the walk to a settings screen was
  left for the loop that draws the window. From a phone, pressing either did nothing at
  all. Framed on a phone the panel answers for itself, and the two stand beside each
  other rather than one over the other -- so the ? that sent somebody to a screen is
  still there to be asked again, and the screen beside it can be written into.
- **The Japanese for a folder git will not work in reads as Japanese.** Three lines
  about the same thing: a repository on another machine's share, whose files belong to
  another account, which git refuses to touch until it is written down as trusted. They
  carried the English sentence's shape rather than its meaning, the heading and the row
  disagreed about what was wrong, and the folder underneath was called 枝 against
  sixty-seven places that say ブランチ. Both now say the folder is one git does not work
  in, and the row says what makes it work again. English is untouched: it is the base
  the rest is laid over.
- **A failed CI is handed to an AI from a branch that has no pull request.** The
  button was offered only where one was open, and what it sent named it, so a
  branch whose CI had failed before anybody opened one had no way to hand the
  failure over. It is offered for the checks themselves now, ahead of the button
  that opens a pull request -- what CI says is broken is worth fixing before
  anybody is asked to look at it -- and the prompt names the commit and the
  branch when there is no pull request to name (`{ci}`).
- **CI is shown in the git column again, and for the branch rather than only for
  a pull request made from it.** Two things were in the way. The column tells a
  folder whose server is GitHub from one whose server is not by the repository the
  folder pushes to, and that was never sent to the screen -- so it asked GitHub
  nothing at all, and neither the pull requests nor CI ever appeared. And the
  checks were read off an open pull request's commit only, although they run when
  the commit is pushed: a red CI on a pushed branch, or on a protected branch
  where no pull request is ever made, was on GitHub's pages and nowhere in the
  app. The checks are now read for the commit the server has, whether a pull
  request exists or not, and a push whose runs GitHub has not made yet is asked
  for again a few times rather than once.
- **The git column says "Not pushed yet" only when there is nothing on the server
  to compare with.** It asked git what the branch follows and nothing else, so a
  branch sent from a terminal without `--set-upstream` -- which follows nothing --
  read as work that had never left this PC, and the column's button offered to
  publish it again. The count now falls back to the branch of this one's own name
  on the server it would push to, and the line's tooltip says when it is that one
  and that pushing from here sets the branch to follow it. A pull on such a branch
  says where to pull from rather than leaving git with nothing to read.
- **Pressing a working folder's name shows that folder.** It could bring up
  another folder's tab instead, and the card said one folder while the screen
  showed another. Two tabs were answering to one automation name: the name was
  worked out from the order the lines stood in and written down nowhere, so
  taking a folder out of the settings handed the name of a tab still running to
  a different line. Every tab's name is written into the settings the moment its
  line is made now, so two lines cannot come to share one.
- **The app comes up again: the window no longer spins on its splash forever.** The board
  takes its first state in one function, and a name declared partway down that function
  (`const holding`, the tab waiting for a folder) had the same spelling as the page's own
  guard against redrawing under a press, which the first line of that function reads. So
  the first line threw before anything was drawn, every time, on every state -- and it
  threw where only the app was listening, which is why the window sat on "almost there"
  with nothing in the log. The tab is now `holdingTab`, and a check of its own stands
  behind it: `node tools/check-board.mjs` opens the page as it is served, hands it the
  state the app hands it, and fails if anything throws or the splash stays up. It runs in
  CI, on the window's page and a phone's, in both languages.
- **Deleting a working folder no longer takes the conversations that happened in it.**
  A tab whose folder has gone is held: it shows a card saying so and starts nothing. It
  was still handed a new conversation id at that moment, for a CLI that never ran, and
  that empty id was remembered in place of the conversation the tab had been having. The
  next start looked for a record of it, found none, came up clean and minted another --
  so a folder removed after its work was merged quietly emptied its tab, although every
  one of those conversations was still sitting in the CLI's own records. A held tab now
  claims nothing, and what it was saying is still there when the folder is.
- **A log line about a conversation says it is a mark, not the id.** What a log calls a
  conversation is a hash of its id, and it looked exactly like one -- eight hex
  characters, which is how the CLI's own record files begin. A line saying a tab carried
  `Minted:758c051b` was read as an id, looked for among those files, not found, and
  written up as a real fault; the tab was carrying precisely the conversation it should
  have been. The mark now wears a `#`, and `resume_probe` prints the id and the mark
  beside each other.
- **A desk's choice of AI for automatic names is kept.** It was written into the screen's
  own copy of the settings and never into the file, so the next save dropped it and the
  card came up showing the assistant AI again.
- **A folder made for a branch records the branch, not its label.** What a person typed
  into the dialog went into the settings as the branch the folder holds, so a folder named
  in Japanese was written down as a branch git could not be asked for -- and the machine
  that read those settings could not make the folder again.
- **"Automatic names" in a desk's settings draws again, and so does an AI tab set to a
  model connection.** Both cards offer a Candidates button that asks a connection which
  models it really has, and the code behind that button went out with a feature it had
  been shared with. The button's absence was silent: the browser stopped in the middle of
  drawing the card and left the pane empty, with no message anywhere a person could see.
  Every page this app serves is now read before it ships, and a name called with nothing
  to call it fails the build.
- **A tab restarted during the day is remembered as it is now, not as it was this
  morning.** What is written down was only rewritten when the screen looked different --
  the panes moved, or a tab took a new conversation. Which conversation is worth keeping
  also turns on whether the CLI has written that one down yet, and it does that quietly,
  minutes later, when somebody first speaks in the tab. So the file was written in the
  one moment the answer was still "no" and never again: a tab restarted at noon stayed
  remembered under the conversation it had at eleven, and that dead id is what the next
  start handed the CLI, which came up on nothing. It is worked out every few seconds now,
  and written only when it says something different from the file already there.
- **A tab is named when it is written down, not when it is read.** The settings screen
  has always drawn a new tab a name of its own -- `otter`, `heron` -- but the roads that
  add a tab without it did not: a working folder cut from another, a conversation
  reopened from the Vault, a shell opened in a folder, a desk brought in from somewhere
  else. A tab with no name written down is given one while the settings are read, out of
  its title and its place in the list, so closing one tab renamed the ones behind it and
  everything that addresses a tab by name -- automation, the key it calls home with, the
  conversation it comes back to -- was suddenly addressing somebody else. Every road
  that adds a tab now draws it a name and writes it in the file, unique on that desk.
  Tabs already in a settings file are left exactly as they are.
- **Closing one tab no longer takes the other tabs' conversations with it.** A tab
  without an automation name of its own is given one -- the second `claude` on a desk
  is `claude-2`, the third `claude-3` -- so closing the first renamed the ones behind
  it. What the app had written down still called them by their old names, matched
  nothing at the next start, and every AI tab on that desk came up on a new
  conversation at once, without a word. A tab is now recognised by what it is, its CLI
  and its folder, which is what a person chose and what does not move; the names are
  kept for the one thing they can settle, two tabs of one CLI in one folder, and when
  they cannot settle that either, nothing is resumed rather than the wrong thing.

## [0.17.0] - 2026-09-18

A branch goes all the way in from the git column, an AI client is handed this
app's own commands as its tools, a working folder names itself from what its
AIs are asked, and a project on another machine's share is worked in like any
other.

### Added
- **A tab that comes up on a conversation of nobody's offers the way back.** When an AI
  tab starts clean although its folder has been worked in before, its caption and its row
  in the list carry "Earlier conversation". Pressing it lists what was said in that folder,
  newest first, each line being what was asked first in it and how long ago; picking one
  relaunches that tab resuming it. The list is read from the CLI's own records, which say
  which folder each conversation belongs to, so it is there whatever the app remembers --
  and nothing is resumed without being asked, because two tabs of one CLI in one folder
  leave two conversations that look alike. Claude Code and Codex CLI both, from the window
  and from a phone.
- **A git typed in a terminal tab signs in as the account its project chose.** Fetching,
  pulling and pushing from a tab's own command line no longer ask who you are, and a
  commit made there carries the account's name and email. The tab is started with the
  settings for it, so an AI working in that tab signs in as the account too. It is
  added, never taken away: a repository on another server goes on signing in the way
  git on this PC already does, and a tab with no account chosen is left exactly as it
  was. A tab picks a change of account up the next time it opens.
- **A git account can be added from the picker that wants one.** The last line of
  Account to use, on a project's page and on a git tab's, is "+ Add a PAT (git
  account)": it opens the desk's git accounts over the page, and closing it comes back
  with the account that was made already chosen.
- **An AI client is handed this app's own commands as its tools.** A client that
  speaks the Model Context Protocol -- Claude Code, and the others -- started as
  `SHIKISHA-TERM.exe --mcp` is offered every command the automation API has, each
  with `shikisha_` in front of it so that this app's `send` cannot be mistaken for
  another server's. Started by a CLI sitting in a tab it needs nothing else: that
  tab's own key is already in its environment, so its calls arrive as the tab they
  came from, counted against that tab's chain and allowed only what Settings >
  Automation permissions allows an AI. The list of tools is the running app's own
  answer, asked every time, so what a client is offered and what the app will
  actually do cannot drift apart. `--pid` with `--token-file` points a client at
  another running copy -- the one being tested rather than the one being worked in.
- **A file that is not UTF-8 reads as its own words.** A CSV saved by a spreadsheet
  on a Japanese machine is Shift_JIS, and read as UTF-8 every character in it is a
  replacement mark. A git diff, the file panel's comparison of a file here with the
  server's, and the editor now all read the bytes as what they are: UTF-8 whenever
  they are valid UTF-8, and otherwise the likeliest reading for the language this
  machine is set up for. An Encoding menu says which was used and sets it when the
  guess is wrong -- UTF-8, Shift_JIS, EUC-JP, GBK, Big5, EUC-KR, windows-1252. A
  piece of a diff added or discarded goes back byte for byte, and one that cannot be
  written back exactly is refused rather than writing the marks into the file.
- **A file is saved in the encoding it was read in**, and a character that encoding
  cannot hold stops the save: it names the characters, and offers `?` in their place
  or the file as UTF-8. A file that could not be read exactly says so over the text,
  and saving it says what would be lost first.
- **A project on another machine's share is worked in like any other.** A branch can
  be cut from one (Windows answers about a folder across the network with a name of
  its own, and what git was handed was not a name git would take). A project git
  refuses because its files belong to another account now says so in one line,
  instead of several lines of English in a row, and offers the press that writes the
  one line of configuration settling it -- for a branch this app made, once, for
  every branch after it. And a folder every branch is to share -- `vendor`, `dic`,
  `.claude` -- arrives by the one kind of second name that can point off this
  machine; where nobody turned that right on, the row says which folders and asks
  whether to copy them in, rather than deciding on your behalf.
- **Working folders are named and described from what their AIs are asked.** With
  Auto on, an AI writes a folder's name and a summary of a few sentences from the
  requests sent to the AIs in it -- sent from the input bar, or typed straight into
  Claude Code or Codex -- at once after the first request, then again when an AI
  there finishes its work, at most once every 10 minutes. Only the requests are sent,
  cut down first: short replies such as "yes" are skipped, and code pasted into them
  (fenced, or a log or stack trace) is replaced by a mark saying how many lines there
  were. The worktree dialog opens on a new Auto tab, so a worktree made from it is on
  by default; typing a name of one's own keeps that name. An automatic name is drawn a
  shade quieter until somebody renames the folder, which turns Auto off, as does
  editing the summary. Resting the pointer on a folder shows its name and summary
  instead of its path; on a phone, the card carries one line of the summary, and
  holding a card down opens its menu with the whole summary at the top. The folder's
  settings page has Summary and Auto under Name, and says why the last try failed if
  it did. Which AI writes them is chosen per desk under Automatic names: the assistant
  AI, asked the lightest way it can be (measured at about 1,400 tokens a time for
  Claude Code, 4,500 for Codex CLI and 2,800 for Gemini CLI, against 9,500 and more
  started plainly), or one of the desk's model connections.
- **`shikisha.ai_ask` takes `{light=true}` and `{ai=...}`.** Light asks for a short
  answer the cheapest way the assistant AI can give one: Claude Code on its smallest
  model with no tools, MCP servers, skills, hooks or thinking; Codex CLI at low
  reasoning, read-only, with its optional features off; Gemini CLI read-only with no
  extensions -- each in an empty folder of its own, with its instructions replaced
  and its conversation not kept. An older CLI that does not know an option is asked
  again the ordinary way. `ai` names another assistant AI, or `model
  <connection>/<model>` for one of the desk's model connections.
- **`shikisha.report_prompt(text)`**: a tab says what it was just asked. Claude Code's
  and Codex's own hooks report through it.
- **What a new worktree brings along can be chosen a .gitignore line at a time.**
  The list in the worktree dialog has a second tab, Together (by .gitignore
  line), with each line once and how many things it matches. Lines chosen there
  reach the list when Apply to the list is pressed on the first tab: every row of
  a changed line takes its choice, rows changed one by one on other lines keep
  theirs, and the choice becomes the project's default for the worktrees after it.
- **CI is shown in the git column, and a failure is handed to an AI.** Under a
  branch's pull requests, one line counts its checks as passed, failed and
  running -- once for the branch, since they run on the commit the server has,
  whether a pull request was made from it or not -- and opens to list each with a
  link to its page. While one is still running the column asks again every 30
  seconds. A project with no CI shows nothing. When a check has failed, the button
  becomes Have the AI fix the failed CI, ahead of opening a pull request: the
  failed checks and the end of each GitHub Actions log are read, and an AI tab
  opens in the middle in the branch's folder, told to fix only what the branch
  broke, ask about the rest, commit, and say to press Push. What it is told is in
  Settings > desk > git, with `{ci}` for what CI ran on -- the pull request, or
  the commit on a branch that has none -- and `{pr}`, `{title}`, `{url}`,
  `{branch}`, `{folder}`, `{checks}` and `{language}`.
- **A branch goes all the way in from the git column: commit, push, pull request,
  merge.** A row of steps at the top of the column says which one the branch is
  on. Once it is pushed and has no pull request, the column is the new one's form:
  the base it goes into (a base it has not been sent to yet comes first), the
  description with its ✨, the title, and -- for a folder made for an issue -- the
  tick that closes it; the button makes it, and the arrow beside it makes it as a
  draft. Its pull requests are listed a line for each base, with what GitHub says
  of each; a number opens it in the middle. A conflict makes the button Resolve
  conflicts with that base, which brings the base in and opens an AI tab in the
  middle, told to say in your language to press Push when it is done. After the
  push the column asks GitHub again until it has worked out whether it merges.
  One it can merge makes the button Merge into that base, pressed twice; how it
  merges is chosen under the arrow. Send to another base too opens the form again.
  Once every one is merged, the button is Clean up this worktree.
- **The merge prompt has `{language}`**, the language the screen is in, and the
  default asks the AI to answer in it and end by saying to press Push.
- **Production can be told from staging at a glance.** A server is given a name
  and a colour in the settings of a connection that reaches it, and every tab
  that reaches the same server wears them: the row in the list, the tab over the
  panes, a pane's caption, a put-away set of tabs, the file panel, and the
  question before something there cannot be undone. The name belongs to the
  server, not to the tab it was typed on, so a terminal and a file panel on
  production are both marked from one setting. Whoever signs in, it is the same
  server; behind two bastions, one private address is two servers. A colour is
  never shown without its name.
- **A server can ask for its name to be typed** before a file there is deleted,
  renamed or replaced. Pressed before, the button says why and points at the box.
- **Server names** in the settings lists every named server, including one no
  tab reaches any more.

### Changed
- **The bar across the top of a narrow screen says the same things in fewer
  letters.** Under 700px wide -- a phone, or a window dragged that small -- AUTO
  and REMOTE are drawn as one letter each, in the same green for on and grey for
  off; Claude's name becomes the mark its own tabs wear; and how much of the
  subscription is gone reads "5h(5%) 7d(51%)". The whole word is still in the
  page for anything that reads it aloud, and in the tooltip. A screen with room
  for the words is unchanged, a tall one included: what decides is width alone.
- **The master password is asked for before the first tab starts**, so that everything
  a tab is handed as it is born -- its git account's token, a model connection's key --
  comes from a store that is open.
- **The token field says what becomes of the token.** With no master password set it
  says, in red, that the token is stored as it stands and where to set one. It used to
  promise encryption that only a master password provides.
- **A worktree's branch and folder are named in letters every machine can hold.**
  What is typed into the worktree dialog is kept as far as it goes -- `ログイン画面 login`
  makes `login` -- and a name with too little left of it, such as one written
  entirely in Japanese, is given a drawn one (`polite-marmot`) instead. What was
  typed is not lost: it stays as the folder's name in the list, which is this app's
  own and goes nowhere near git or the disk. The name that will be made is said
  under the box while it is typed, and only when it differs from what is in it.
  Renaming a branch from the settings follows the same rule, with the line that
  will run under the box as before.
- **The branches and the history open as a Git tab in the middle**, from the arrow
  in the git column, rather than being a pane of the column. The column keeps what
  is done every day. A Git tab with no account of its own uses its project's.
- **A folder and its tabs stand in one box** in the list at the side, and the
  folder in front wears the brand colour on its edge.
- **A new desk starts empty, or comes in from a file.** The three AI templates are
  gone: each promised something the desk it made did not do. The browser one handed
  its AI nothing to start on, so it sat there until somebody aimed it by hand; the
  review one's "everybody said LGTM" finish reached no code, so a review only ever
  ended on the round limit; and the discussion's own default asked for more
  hand-offs than the automatic chain allows, so it stopped before the judge ruled.
  The dialog also no longer writes the word "null" where a desk has nothing to copy
  from.
- **The Issue tab is called Issues & PRs.**

### Fixed
- **A working folder written the other way round keeps its conversations.** Windows opens
  `C:\x`, `C:/x` and `c:\x\` as one folder, and the settings keep whatever was typed.
  What the app remembers was looked up by the spelling alone, so one rewriting of a
  folder's path turned every conversation on that desk into a stranger at once: every AI
  tab there came up clean, with nothing said. It is now asked the same question every
  other place-comparison in the app asks.
- **Saving the settings no longer costs an AI tab the conversation it was having.**
  Two roads start tabs -- a desk being opened, and the settings being read again --
  and only the first was told what each tab was having. So a tab the settings started
  came up on a conversation of nobody's, and what the app went on remembering for that
  tab was the empty one it had just been handed: it names no record anywhere, so the
  next time the app opened, the tab came up clean and what it had been saying was no
  longer written down anywhere the app looks. Both roads now start a tab the same way.
  A conversation that exists also outranks one that does not, so an id nobody has
  spoken in cannot take a real conversation's place in what is remembered. And the one
  case where a tab starts clean although it was having a conversation -- the record of
  it is no longer on this computer -- is written into `logs\hooks.log` instead of
  passing in silence.
- **The bar across the top of a phone no longer runs out of room.** What it carries
  grows with the day -- the desk's name, AUTO, REMOTE, and how much of the
  subscription's five-hour and seven-day windows is gone -- and past a point it ran
  under the buttons at the right. The drawer, RESTART and STOP now keep their places
  at the two ends, and everything between them is one row that is pulled sideways
  with a finger, the same way the rows over the input bar are. What has been pulled
  into view stays there while the screen goes on updating. The window's own bar is
  unchanged: with a pointer to hover and room to spare, it still cuts the readings
  short rather than hiding them.
- **A folder that names itself now hears what is typed straight into its AI.** It
  heard two kinds of request before: the ones sent from the app's own input bar, and
  the ones a CLI was given a hook to report. Typing into the terminal of a CLI whose
  settings have not been touched was neither, so a folder worked in that way stayed
  unnamed for as long as it existed, with nothing on screen to say why. Requests are
  now read out of the record each CLI already keeps of its own conversation -- this
  app already knows which file that is, because it hands Claude Code the id it will
  use and finds Codex's out of Codex's own records -- so nothing has to be installed
  into anyone's settings. A person's words are told apart from what tools returned
  and what the CLI told itself, and everything found goes through the same funnel as
  before: requests too light to say anything dropped, code cut out, the newest few
  kept, the whole thing asked for at most once in ten minutes.
- **Pressing a folder that has not been looked at yet shows it on its own.** With
  the screen split, it went into the pane in front only, and the other pane went
  on showing a folder of another project beside it.
- **A folder whose contents a .gitignore line ignores is no longer offered to a
  new worktree beside them.** For `www/tmp/*` the dialog listed `www/tmp/` as
  well as each folder inside it, although git does not ignore `www/tmp` itself.
- **The worktree dialog opened again starts from the project's choices** of what
  comes along, not from the rows changed by hand the last time it was open.
- **An AI at work keeps working while other worktrees and desks are changed.**
  Deleting one worktree stopped the AI tab of the same name in another worktree
  of that project, and started it again there as a new conversation: after a
  settings change, running tabs were matched to the settings by name alone. They
  are now matched by name and folder. Deleting the desk on screen, or renaming a
  desk, also stopped the tabs of a desk still in the settings: desks were matched
  by name, so a renamed one was taken for a deleted one. They are now matched by
  their id. The id is also what the app remembers when it closes, so a desk
  renamed since then still opens with its conversations.
- **A project's + opens the worktree dialog again after a worktree was made
  without a name.** The answer about that worktree stayed with the app, and the
  dialog took it for one just made and closed as it opened, so the + seemed dead.
- **The Issue tab's button to the settings lands on the card that chooses the
  account** for a project reached through a mapped drive. Such a project is one
  place with two names: the disk answers with the machine the drive points at,
  while the settings hold what the person typed. The button looked the second up by
  the first, found nothing, and dropped you on the desk's own page; the branch
  dialog could not tell which project it was standing in either. A project now
  carries both -- the checkout to run git in, and the folder of the desk it was
  found through.
- **Testing a connection through a bastion on a port other than 22** tested it
  on 22. The test built the connection with a copy of the launch code that did
  not read a port typed into the box; it now uses the launch code itself.
- **Deleting a worktree left most of its folder on disk and said it was gone.**
  A path longer than 260 characters (a build or a browser profile under
  `target`) stopped git halfway, after it had already forgotten the worktree,
  and the next try took what was left for somebody else's folder. The whole
  folder now goes, links unhooked first and never entered. Its row says it is
  being deleted until it is. A folder that still will not go names the file that
  stayed and why, and asks whether to remove it from the list anyway; the row
  also offers to try again or put it back in the list, tabs and all.

## [0.16.0] - 2026-09-17

Pull requests are made from the git column and written by the AI, a conflict is
handed to an AI tab, and ideas are jotted on cards per project and sent on to
an Issue.

### Added
- **A pull request GitHub cannot merge for its conflicts is settled from its page.**
  A pull request whose branch conflicts with the one it goes into says so under
  its facts, and -- when a merge was refused -- is read again so it does. When its
  branch is checked out in a folder on this PC (the checkout or any worktree), it
  names that folder, quotes the three commands it runs (fetch the branch as
  pushed, fetch the base, merge the base) and offers Resolve in an AI tab: the
  base is brought in there, and a conflict opens the same AI tab the git column
  does, with the same prompt. A folder behind what was pushed, or with
  uncommitted changes, is refused before anything is merged; a base already in
  says to push. With no folder on that branch, it points to Start from this pull
  request. The page's own Open goes to that folder rather than making another.
  `shikisha.git_catch_up` takes the pushed branch as a third argument to do the
  same from a script.
- **Bring in the latest of a branch's base, from the git column.** Under the arrow,
  Bring in the latest says how far the branch is behind the branch it was cut
  from, as of the last fetch, and quotes the two commands it runs: a fetch of that
  one branch from its server, then a merge of what was fetched -- never the local
  copy of the base, which can be days old. With uncommitted changes it stays grey
  and says so. When the base is not written down it asks for it once, from the
  server's branches, and remembers the answer. It says how many commits came in,
  or that there was nothing new. On a conflict it names the base and the files,
  leaves the merge where it stopped, and the button becomes Resolve in an AI tab:
  a new tab of the default AI, in the same folder, told what the prompt in
  Settings > desk > git says (read both sides, finish the merge, run the checks,
  push nothing, report per file). A second press brings that tab forward rather
  than setting another AI on the same merge. A page opened after the merge stopped
  shows the same, and the column reads the folder again when work in it ends.
- **`shikisha.git_catch_up`, `shikisha.git_set_base` and
  `shikisha.git_remote_branches`** do the same from a script; `git_branch` also
  says `base`, `base_behind`, `catch_up` and `catching_up`.
- **A new pull request lists the files it changes.** Under the branch it goes
  into, each file with its added and removed lines, the total at the top; pressed,
  a file opens its change in place, to be read. Ten are shown, and the rest one
  press away.
- **A pull request is made from the git column.** Once a branch is pushed and
  has nothing waiting either way, the git column's button becomes Create pull
  request (not on a protected branch, and not while the branch already has one
  open); it is also under the arrow, greyed with the reason when it cannot be made
  yet. It opens a New pull request page in the Issue tab: the description with its
  ✨, the title, the branch it goes into (the server's default first), Create as a
  draft, and -- for a folder made for an issue -- a tick that ends the description
  with `Fixes #123`. The ✨ has the AI write the title and description from the
  branch's commits and change, with the prompt in Settings > desk > git, the same
  way a new issue is written. Once made, the pull request opens.
- **`shikisha.github_pr_create`** opens a pull request from a script.
- **A new issue can be written by the AI from what is in its description.** The
  description now comes first, with a ✨ at the right of its name. Pressed, the AI
  writes the title, the description, the labels and the assignee from what was
  written, and what was written is kept at the top with a button that puts it
  back. What the AI is told is Settings > desk > git > New issue from notes, shown
  whole and changeable like the commit message prompt; after it, the shape of the
  answer is always added (JSON, with the repository's labels and assignable
  people), and an answer that cannot be read is asked for again, up to three
  times. Right-clicking the ✨ opens that prompt.
- **Labels and the assignee of a new issue are chosen, not typed.** The labels
  the repository has are offered under the field and a chosen one has a ✕; the
  assignee is a list of the people GitHub lets be assigned, with Nobody first.
- **`shikisha.json_decode` and `shikisha.json_encode`** read JSON text into a
  value and write a value back out.
- **Ideas: write down what comes to mind, per project.** The 💡 at the foot of
  the side column, left of the tools, opens a box of cards over the screen with
  the caret already in the line to write in. Enter moves to the next card and
  Shift+Enter starts a new line inside one; there is no Save, what is typed is
  kept as it is typed. The list at the top chooses a project, or "No project",
  and opens on the project of the folder in front. A project is a git
  repository: its checkout and every worktree of it share one set of cards,
  wherever those folders are, and a folder that is no repository is not offered. Ticking a card marks it done
  and takes it out of the list until "Show done ideas" is pressed; its grip
  carries it to another place; its copy button puts it on the clipboard. Cards
  are kept in `config/ideas.json`, and a card whose project is taken out of
  every desk goes to "No project". The same cards open from a phone. A
  right-click on a card, or holding its grip on a phone, opens a menu to copy
  it, send it to an Issue, mark it done or not, or delete it: done keeps it for
  "Show done ideas", deleted takes it out of the file for good. Sending to an
  Issue brings the Issue tab to the front on a new issue whose description is
  the idea, in the idea's project; its ✨ writes the title and labels from it.
  Once the issue is made the idea is done, and wears the issue's number (`#12`),
  which opens it; a form put away without making one leaves the idea as it was.
- **The quick commands and the ideas open with a combination of their own,
  and any action can be given one.** `Ctrl+Shift+K` opens the quick commands and
  `Ctrl+Shift+M` the ideas, with no prefix, and even while the caret is in the
  input bar or another text box. Under Settings > Keys, choosing the box beside
  an action and pressing a combination writes it there; Shift held with Ctrl now
  makes a key of its own, so Ctrl+Shift+M is not taken for Ctrl+M.

### Changed
- **Waiting in the Issue tab is shown plainly.** While GitHub or the AI is being
  waited for, a line at the top of the page has the working dot, what is being
  done ("The AI is writing the pull request…") and how many seconds it has been.
- **The right-hand column's git panel is called Git.** "Changes" did not say what
  it was the changes of.
- **The commit message prompt is written out whole in the settings, and can be
  changed or emptied.** The AI used to be given a prompt nobody could see, with
  the settings only adding a line to it. Settings > desk > git now shows the whole
  prompt: a summary line, a short body on why, and a last line naming the AI that
  wrote the message (`Assisted-by: {ai}`, which can be taken out). `{diff}` is
  where the change goes and `{ai}` becomes the AI's name; both can be put in with
  a press. Not written, the default is used and said to be; written empty, the
  AI is given the change alone; "Back to the default" returns to it. An
  instruction written in an earlier version is shown on the end of the default.
  A prompt for a pull request's title and description is there in the same form,
  for when the git panel makes pull requests. Right-clicking the AI button in the
  git panel offers Edit, which opens that prompt.
- **The commit message is written in the git panel, and one button does the next
  thing.** The message used to be the line in the input bar under the terminal,
  and the Commit button in the Changes column took whatever was typed there --
  beside Claude, a line meant for Claude. The panel now has a message box of its
  own, with a button in its corner that has the AI write one, and under it a
  single button that follows the work: settle a conflict, add everything, commit,
  publish the branch, push, pull, fetch. Commit and push, amending the last commit,
  a new branch and merge are under the arrow beside it, and what cannot be done
  yet stays in that list with what it is waiting for. The branch line says how
  far it is from the branch it follows ("2 to push"). The input bar no longer has
  a commit row, and Send on a git tab no longer commits.
- **`shikisha.git_branch` also says what the branch follows.** `upstream`,
  `ahead` and `behind`, as of the last fetch, and absent when it follows nothing.
- **Backspace in the empty input bar deletes in the tab it sends to.** In a
  terminal or a browser page, a Backspace with nothing typed goes on to the
  prompt or the page, so a character sent a moment ago can be taken back without
  leaving the bar. Holding Backspace to clear what was typed stops at the empty
  bar. A chat with a model, a 🎯 goal and ▶ Lua keep Backspace to themselves.
- **A folder's tabs start put away in the side column, one tab or several.** Each
  folder is one line of pills until its box is pressed, and what somebody opened
  or shut stays that way.

### Fixed
- **A pull request's Close pull request button says that again.** The tick on a
  new pull request that closes its issue had been given the same word, so the
  button read "Close issue {ref} when it is merged". A test now refuses a word
  written twice in a dictionary.
- **An AI tab opened with a first message no longer quits on Claude Code's folder
  trust question.** The question was not taken for one, so the message and Enter
  went in and chose No, exit -- in every new worktree. The tab now waits until the
  question is answered.
- **Esc puts away the quick commands before any are made.** The note saying
  none exist yet did not take the keyboard, so opened from a text box the
  launcher stayed up whatever was pressed.
- **The Issue tab keeps showing issues after a pull request page is opened from the
  git column.** Opening it turned the list behind it to pull requests without
  asking for them again, so the list was headed Pull requests over issues and the
  New issue button was gone. The list turns to pull requests once one is made.
- **A worktree made in the app pushes under its own name.** A branch cut from
  `origin/main` (a worktree made from an issue, for one) was set to follow
  `origin/main`, so Push in the git panel stopped and said the branch follows one
  of another name. A new branch now follows nothing until its first push, which
  sends it to the remote under its own name and follows that. The same holds for
  a branch made again where its folder had gone, and on an SSH host. Branches
  already made this way still say how to send them (`git push -u origin HEAD`).
- **A push git will not make because the branch follows one of another name says
  so.** A worktree's branch that follows `origin/main` could not be pushed, and the
  panel showed git's paragraph about `push.default`. It now says which branch
  follows which, and the command for each way out: sending to `main`, or sending
  under the branch's own name.
- **Pressing a folder with the Issue tab in front goes to the folder.** The Issue
  tab belongs to no folder, so the folder looked at just before still counted as
  the one in front: pressing it did nothing, and the view kept for it became the
  Issue tab, so pressing it later from another folder brought the Issue tab back.
  A folder's view is now kept only while one of its own tabs is in front.
- **The lists of changes use the whole height of the right-hand column.** A width
  set for the git tab's middle column (38%) was applied to it standing in the
  column, where it became 38% of the height, and the two lists split what was
  left evenly however many files each held. The lists now reach the bottom; when
  they do not both fit, the shorter keeps its files in view (up to half the room)
  and the longer scrolls. On a phone or in a browser, a git tab also no longer
  stops a bar's height above the bottom after the input bar is put away.
- **A change is read in an editor tab, and the list of changes stays where it
  is.** In the right-hand column, pressing a file replaced the list with that
  file's change, so after picking files the "Add picked" button was no longer on
  screen. The change now opens in the editor tab beside the terminals, one piece
  at a time with the same Add, Remove and Discard buttons, and follows the file
  when it moves between the two lists; "Open the file" switches it to the file
  itself. Ctrl-click only picks. The column no longer has a Diff pane.
- **A pull that would write over uncommitted work says so, and shows the files.**
  git refuses such a pull, and the panel showed its whole answer: a dozen lines
  about line endings with the reason at the bottom. It now says the pull could not
  go ahead because those files have uncommitted changes, names them, and picks
  them in the list, asking for them to be committed first. Line-ending notes are
  left out of every git error.
- **A long worktree name no longer breaks the top of the right-hand column.** The
  Files and Changes buttons were allowed to shrink, so a name like
  `issue-3-feature-request-tell-product` folded them onto two lines and the strip
  grew under them. The buttons stay whole and the name is cut with an ellipsis. In
  the same narrow column the account label and the list headings stay on one line,
  and a cut heading keeps its count.

## [0.15.0] - 2026-09-16

The file panel sends and brings back whole folders, says what a send would
replace before it does, and holds a file up against its copy on the server. A
worktree is deleted from its right-click menu.

### Added
- **A question about the far end says which machine it is about.** Deleting,
  renaming and making a folder quoted a path and nothing else, so the one thing
  that decides whether the answer is safe was left to memory.
- **A send says what it would do before it does it.** Every file going over is
  listed: what is standing there now beside what is arriving, both sizes and
  both times, and which rows replace something. Nothing is asked when nothing
  would be replaced.
- **Compare.** A row whose name is on the other side too can be held up against
  it. Both copies are read where they are, nothing is written here to do it, and
  the server's lines are marked `-` against this machine's `+`. A file past a
  megabyte, or one that is not text, says so instead.
- **`shikisha.diff(before, after, opts)`** for automation: what changed between
  two texts, written the way git writes a diff.
- **`shikisha.sftp_read(tab, path)`**: a file on the far end, as a string,
  without a copy of it being left here.
- **`shikisha.list_files(name, rel)`** and **`shikisha.list_path(p)`**: what is
  in a folder on this machine, in the shape `sftp_ls` answers in. The manual has
  always said to send a folder by writing `ls` and `put` in a loop; going out,
  there was nothing to walk this side with.
- **A folder can be sent, and brought back.** Tick it and press the same button
  a file uses. What is asked first is about the folders rather than the files
  inside them -- nothing shows what is in one until somebody walks it, and
  itemising here would walk the tree twice. The walk itself is a template, so
  "deepest first" or "skip what matches" is an edit rather than a feature
  request, and the panel says which file it is on as it goes.
- **`shikisha.sftp_ls_here(tab, rel)`**: the same listing on this machine's side
  of a transfer, told the same tab and stopping at the same folder -- so a walk
  written for one side reads the same written for the other.

- **A worktree is deleted from its right-click menu in the left bar.** The last
  entry, in red, is "Delete completely": the whole folder goes, links are
  unhooked first so what they point to stays, and files copied in that git does
  not track go too. It still refuses while there are uncommitted changes. The
  question it asks has "Don't show this again", and Settings > Basic > "Ask
  before deleting a worktree" is where that answer is kept and turned back on.

### Fixed
- **A folder with an editor tab opens the editor.** It tried to run a program
  called "editor" instead, and said to install it.
- **The account list in the changes panel stays open when it is pressed.** In
  the column on the right it shut again the moment it dropped open.
- **A folder sent from the file panel never started on a desk with no
  automation of its own** -- which is nearly every desk. The walk runs as Lua,
  and nothing had made the engine that runs it; it said the panel was no longer
  in the settings, which it was.
- **A send said it had finished for a few milliseconds and then said nothing.**
  Every transfer reads both lists again the moment it ends, and a list that read
  cleared the line whatever was on it. It now clears only a complaint that the
  list could not be read.
- **Stopping automation also stopped a folder a person was sending.** The stop
  holds hooks and quick commands; a transfer started from the panel goes on,
  the way sending a single file always has.
- **A file that was not on the server yet could not be sent, and a shorter file
  sent over a longer one kept the longer one's tail.** Sending opened the file
  for writing and nothing else. A real server takes that literally: a file that
  is not there cannot be opened, and one that is there is written over from the
  start without being cut short. It now opens to make the file if it is missing
  and empty it if it is not. Neither showed against the test server this was
  first checked with, which made and emptied a file whenever it was opened for
  writing; that server now does only what it is asked, the way OpenSSH does.
- **A file command no longer stops the app while it runs.** `sftp_put` and the
  rest waited where they stood, and the engine runs on the main loop -- so one
  transfer froze every tab on screen, the keyboard and the phone relay for as
  long as the far end took, up to two minutes. They now hand the work to a
  thread and wait the way asking the AI already waited.
- **Commands that wait can be called from the outside door too.** `sleep`,
  `ai_ask` and the file commands are on the list the API hands out and used to
  fail there at once, because Lua cannot stop outside a coroutine. That door
  drives one now.

- **A file command from a script is fenced the way the panel's always was.** The
  panel kept a transfer inside the folder its tab works in; a script naming the
  same tab could name any path on either machine, so `sftp_put` followed by
  `sftp_read` handed back a file that `read_path` exists to keep an AI away
  from. What a file command means -- how far it reaches and who may ask for it
  -- now lives in one place that both come through. A tab that was given no
  folder on the far end is reached as before: there is nothing there to be
  outside of.
- **A folder's tabs in the left bar can be shut again after being opened, and
  one tab can be put away too.** Opened, the box that brought the tabs out
  turned into a line of small grey words, which did not read as the way to shut
  them, and a folder running a single tab had no box at all. The box now stays
  where it is either way, with the count and a ▾ while the tabs are out, and
  every folder with tabs has one. A single tab starts out; several start put away.
- **The input bar no longer covers the bottom of a terminal.** An AI keeps its
  prompt on the last rows of the screen, with the line saying which mode it is
  in (`bypass permissions on`) under it, and the input bar was laid over both.
  Typing straight into the terminal still reached the AI, but nothing could be
  seen arriving, so it looked as if only the input bar could be typed into. The
  terminal now stops above the bar and the program is given the rows that are
  left, so both ways of typing work side by side. The git and file panels stop
  above it the same way.
- **A folder renamed in the left bar keeps its new name.** While its tabs were
  running, the new name showed for a few seconds and then went back to the old
  one. The name is saved, and the tabs already running now take it too.
- **The worktree dialog keeps its button in the window however much a project
  brings along.** Opening "More" on a project with many ignored files pushed the
  list and the create button out past the bottom of the dialog. The middle now
  scrolls between the title and the button, what comes along is one boxed list
  with its choices in a single column, and the command that runs sits in its
  own well.
- **Comments in a .gitignore name the lines under them in the project
  settings.** Each comment used to be a faint row of its own in the list, which
  read as gaps. A comment is now the heading of its group, further comment lines
  the description under it, rulers like `####` are left out, and every line's
  choice stands in one column. What Link does is said once above the lists
  instead of under every line set to it.
- **A worktree with a folder carried in as a link can be thrown away on Linux
  and macOS.** There the link is a symbolic link, and an ignore line written
  for folders (`node_modules/`) does not match one, so git counted it as a new
  file and the folder was refused as holding uncommitted work, every time. A
  link nobody committed is not counted as work: it holds nothing, and removing
  the folder unhooks it and leaves what it points at alone.
- **This PC's git can be told which of its GitHub accounts to use.** With two
  accounts in the credential manager, git wants to ask which one, and with
  nobody there to answer, the Issue tab said no sign-in was stored at all while
  pull, push and fetch failed on a prompt that could not be shown. Each account
  is now a choice of its own -- "This PC's git (GitHub: name)" -- in the git
  column's menu, on the project's and the git tab's settings pages, and in the
  worktree dialog, and the refusal names the accounts it found. Its "Open
  settings" button lands on the project's git account card and marks it,
  rather than at the top of the page.
- **A link deeper than the top of a worktree is made, and unhooked before the
  folder goes.** `web/node_modules` was asked of `mklink` with the `/` still in
  it, which cmd read as a switch, so every nested link quietly came out as "not
  brought". And the unhooking before a folder was removed looked only at the
  top of it: a junction any deeper was walked into by the removal, which takes
  the original's contents rather than the second name for them. Both the
  discarding of a folder and the taking back of a half-made one now walk the
  whole folder first, asking what is really there rather than what the settings
  say today -- a line set to Link when the folder was made can say Copy by the
  time it goes.

### Changed
- **`shikisha.sftp_get` no longer replaces a file on this machine without being
  asked.** It takes `{ overwrite = true }`, the same word in the same place as
  `shikisha.sftp_put` already took. A script that fetched the same name twice
  now has to say so.

## [0.14.0] - 2026-09-15

Projects get a heading of their own in the left bar, a worktree is made from
one dialog, a first start asks which AI to lead with, and your own buttons
float over everything.

### Added
- **A first start sets you up.** It asks which AI to lead with, each shown with
  the same mark its tab wears, points at the ones this PC does not have yet and
  looks again once one is installed. A second page asks after GitHub CLI and
  says so when it is already here. Done makes a desk to work in, and a git
  account can sign in the way GitHub CLI does, given to that desk when gh is
  here. Yolo mode starts ticked and says right beside it that it skips the AI's
  permission checks.
- **A PROJECT heading in the left bar**, under INDEX and Issue, with the one +
  that adds a project; a first start blinks it and says so. The + offers every
  way to add one: pick a folder (a repository goes on to its first worktree,
  any other folder is asked about first), clone from a URL, make a new one, or
  do any of these on an SSH host by walking its folders or cloning over there.
  A host not yet known is added in place, filled in from your ssh config. A
  project is added with its first tab already open, running the default
  command chosen under Settings › Basic from PowerShell, Command Prompt or Git
  Bash.
- **A worktree is made from one dialog**: a project, a name and an AI, and one
  button that Ctrl+Enter presses from anywhere. The name can come from a GitHub
  issue or pull request searched right in the dialog, or the worktree can grow
  from a branch picked from a list. It is made in the background under a row
  that says how far along it is; a ✕ stops it and takes it back, and a failure
  offers another go.
- **Worktrees a project has that the desk does not list** are found and named
  under the project's heading, to show on the desk or keep hidden.
- **Rename a folder or a tab right where it stands**, and edit either from its
  right-click menu on the board.
- **A path typed into the folder picker's search box** is gone to on Enter, and
  a pasted one at once.
- **Quick commands.** A grid of buttons you make yourself, opened over the whole
  window with the button beside the scissors or Ctrl+B k (the key can be changed
  under Keys). Every press opens a new tab in the folder of the tab you are
  looking at, and runs a command in a shell there or gives a prompt to an AI
  started there. With no folder in front, a command opens in
  the home folder, so a button can also start a program. The line under the
  buttons says where the one under the pointer will go before it is pressed.
  Buttons can wear a line icon, be put on pages and into folders, and be
  dragged into place under Quick commands in the settings; the same screen
  works on a phone. A secret named in a button's text is put in when it is
  sent, from the desk on screen, and never written into the settings.

## [0.13.0] - 2026-09-15

A desk's issues and pull requests have a tab of their own, a tab closes and
comes back with its conversation, and a new tab asks only what it runs.

### Added
- **An Issue tab.** The Issue row under INDEX opens a tab listing every
  project's issues or pull requests (open, mine, waiting for review, merged,
  closed, or a search), each read and changed as the git account its project
  chose. One opens in full with its activity and checks, drawn as Markdown the
  way GitHub draws it; its links open in this PC's browser. From there a new
  issue can be written, comments added, an issue closed with a reason, and a
  pull request merged. "Start" makes a worktree named after the issue and puts
  only its address in the AI's input bar, unsent.
- **A ✕ on each tab along the top.** Closing keeps the tab's place and the
  conversation it was having. The ▾ at the end of the row, or Ctrl+B T, brings
  a closed tab back and resumes that conversation, and Ctrl+B & closes the tab
  in view. A question is asked only while an AI is working or waiting for an
  answer.
- **Keys that open the screen tools from any program**, even with another
  program in front. They are set under Settings › Keys, which says when a key
  is already taken and when it was last pressed, and each is shown beside the
  tool it opens.

### Changed
- **The + on the tab bar, a folder's + and an empty pane ask only what the new
  tab runs**, in a dialog over the board, instead of opening the whole settings
  page. A new tab is named after what it runs until you name it yourself.
- **A branch already open in another folder is a yes-or-no question** when a
  worktree is made: yes takes that folder into the desk, no makes a new one
  beside it under a free name.
- **A tab that cannot start stays on screen saying why**, with a link to
  install what is missing, and a git tab on a PC without git says so.
- **Settings, the manual and the tools are three separate buttons** at the foot
  of the left bar.
- **A folder heading in the list stays on one line** however narrow the column,
  its + at the end; the labels give way first, the name last.

### Fixed
- **The Store build said it was the newest version while an update was
  waiting**, and "could not look" when none was.
- **A desk's git accounts disappeared from the settings page after a reload**,
  and the next save erased them.
- **A pane showed the wrong tab after a tab before it was closed.**
- **A settings file that could not be read was written over** when a folder or
  a tab was changed.

## [0.12.0] - 2026-09-14

A desk keeps its accounts to itself, the screen can be framed, read and marked
up without leaving the program, and the window opens on the work.

### Added
- **Tools for part of the screen.** A scissors at the foot of the left bar,
  beside settings and help, offers how long to wait and then a tool. The part
  of the screen framed with it can be:
  - **read for colours.** It is grown to fill the window in whole pixels, and
    every colour clicked joins a list as hex, `rgb()` and `hsl()`, to copy one
    at a time or all at once, or to save to a file.
  - **read for text, or named with nouns, by an AI.** The picture goes to the
    assistant AI chosen in the settings (Claude Code, Codex CLI or Gemini CLI).
    Nothing is sent until the desk on screen has agreed to it, and the
    agreement is asked for again if the assistant AI changes. The picture is
    deleted once it has been read.
  - **edited.** Arrows, boxes, text, a pen, and parts hidden by mosaic, blur or
    fill; crop and resize; undo and redo. The result is copied, saved or
    printed.

  The picture never leaves this machine except for the AI reading above. A
  phone opens the same tools over a picture chosen on the phone.
- **Git accounts, chosen and never guessed.** A desk registers the accounts it
  signs in to git servers with --- an HTTPS token or an SSH key, with the name
  and email its commits carry. Each project chooses the account its git column
  uses, and each git tab chooses its own. Until one is chosen, fetch, pull and
  push do not run; "This PC's git settings" is one of the choices. The settings
  say whether a token still works and how many days it has left.
- **Projects.** A project belongs to a desk, and the settings list a desk's
  working folders under the project they belong to, with the checkout its
  worktrees are cut from.
- **What a new worktree brings with it.** On a project's page, each line of the
  repository's `.gitignore` says whether the files it covers are copied, copied
  with some text replaced (a port in `.env`, say), linked, or left behind, and a
  file from anywhere can be put at a place inside the worktree. The project's
  setup command runs after all of it.

### Changed
- **A desk's notification destinations, model connections, automation doors,
  permissions and git settings are its own, with nothing of the app's
  underneath.** Values written at the top of the settings file no longer reach
  any desk. If you set these for the whole app in 0.11.0, set them again in
  each desk's settings.
- **The GitHub token a desk kept as the secret `github` is no longer read.**
  Add it under Desk settings › Git accounts and choose that account for the
  project.
- **The settings are two places.** The program's settings sit on top, in two
  halves: what only the app has, and the starting values each desk can change.
  A desk's settings are a place of their own, opened from their button, with an
  entry per card. Choosing a desk switches the tree and nothing else.
- **The window opens on the terminal, with the tab bar put away.** Its switch
  is in the title bar, and the width it was dragged to is kept. A folder
  running two or more things starts as one line with a pill per state, opened
  by pressing it.
- **Every + means one thing.** The bar's + adds a tab and sits right after the
  last tab, the way a browser's does. A folder's + adds a worktree, and a folder
  in no repository has none. The foot of the list adds a working folder. An
  empty folder says underneath how to open its first tab.
- **The working-folder picker is a dialog** with quick access, dates and a
  new-folder button.
- **A folder's name goes to the tab last looked at there**, in the split it was
  in.
- **A finger on a phone's terminal scrolls it row by row and coasts**, instead
  of one swipe turning a page.
- **The example settings, secrets, desk and scripts handed out with the program
  are in English**, and the example that hands dangerous questions to a person
  now also matches an English CLI's "Delete".

### Fixed
- **The tray icon and the taskbar button were blank** in 0.11.0.
- **Send on a phone committed the typed words** in any folder that was a
  repository, instead of reaching Claude or the shell in front.
- **Eight messages would have shown Japanese on an English screen** if their
  translation had gone missing.

## [0.11.0] - 2026-09-13

Parallel work got a home of its own, the runtime with no window grew a
browser, and the devices looking at it stopped being spectators.

### Added
- **A worktree in two presses.** "Parallel work (git worktree)" on a project
  opens a dialog that already has a name in it, says which project it is cut
  from, where it will run and where the folder will be, and shows the line that
  will actually run before anything does. A name that is taken, or a branch
  already open in another folder, is said while you type rather than by git
  after you press. Worktrees are kept together under your home folder instead
  of beside the project, and a branch can be renamed later from its folder's
  page in the settings.
- **A worktree on another machine.** Machines are registered once in the
  settings ("Where it runs") --- an SSH server, or a sandbox made on demand ---
  with their password or key kept in the secret store. A worktree made there
  is written down as being there: its tabs are terminals on that machine,
  standing in that folder, and the file panel reads that machine's files.
- **A project can say how it gets ready.** A `devcontainer.json` in the
  repository is read, and its setup commands can run in every new worktree. A
  project without one is offered one worked out from what it already carries,
  and nothing is written until you say so. A project that cannot have one
  (built for Windows, for a phone, against hardware) can keep a plain setup
  command in the settings instead.
- **How a turn ended, not only that it did.** A tab shows whether its turn
  finished, failed, stopped at a usage limit, or ended with work still running
  in the background, and automation can answer each one separately
  (`on_failed`, `on_limit`, `on_background`) or all of them with `on_done` as
  before. A tab nobody has spoken to yet shows as waiting.
- **A board that can be sorted the way you look for things.** The list of tabs
  can be left as it is, grouped by state, or grouped by project; a folder's tabs
  fold away as one and the folded row still shows what they are doing. Each AI
  has a mark of its own.
- **Settings a desk answers for itself.** Where notifications go, which model
  connections its tabs may use, what doors its automation has, who may run
  what, which GitHub account it speaks as and which branches it protects can
  each be set per desk. What a desk does not say, the app's settings answer.
- **Gemini CLI reports what it is doing** through its hooks, the same way the
  other AI CLIs do.
- **Deleting something in the settings asks first**, in the app's own dialog,
  with Cancel as the choice already in front of you.
- **A laptop's browser shows the panes and can arrange them.** A board opened
  in a browser wide enough for it, or in a window opened with `--connect`,
  draws the same panes as the window, with each pane's terminal, and splitting,
  closing, focusing and dragging a divider all work from there. A phone still
  shows one thing at a time.
- **A file opens where you can read it, and you can change it there.** Pressing
  a file in that list divides the screen and opens it beside what is running.
  It is a place to read and to fix a line --- colour, brackets and indentation,
  and no type checking, because the real tools are in the terminal next to it.
  Nothing has to be set up first: with no editor open, a throwaway one appears
  and every file after that replaces its contents, so pressing ten files leaves
  one editor rather than ten. Somebody who wants one pinned to a folder can add
  it in the settings ("What to run: kind → Editor"), and that one keeps its
  place. **Ctrl+S saves; nothing saves itself.**
- **What the editor is really for: an AI is editing the same file.** A file
  changed on disk while nothing is unsaved is simply followed --- when the
  agent next door is the one writing, that is what you want to see. A file
  changed under an unsaved draft is **not** reloaded: it says so, and you pick.
  A save that would land on top of somebody else's newer bytes is refused
  rather than won, and says which. Pressing "Tell the AI" puts
  `path:line` --- or `path:from-to` for a selection --- in the box below.
- **The window wears its own bar.** The system's title bar is gone and the
  program draws that strip itself, because that is where the two panels are
  opened from. It reads left to right the way a window's bar does: whose
  window this is, what it is called, the switch for the list of tabs; then
  empty room to take hold of; then the switch for the panel on the right, and
  the three buttons the system used to draw. Taking hold of the bar moves the window, a
  double-click maximises it, and ✕ does exactly what the system's ✕ did.
  Resizing from the edges and the drop shadow are still the system's. One
  thing is lost and worth saying: the Snap Layouts flyout that appears when
  the pointer rests on a *system* maximise button, which ours is not. Dragging
  to an edge, Win+arrow and the double-click all still snap. A screen that
  covers the window --- the settings --- stops at the bar, so closing and
  minimising are there on every page.
- **A column of your own on the right, with the changed files in it.** The
  window is three columns now: what is running on the left, the work in the
  middle, and a panel beside it. Two things stand in it, picked from the strip
  along its top: the files in the folder, and what has changed in them. The
  changes are the same git panel as before, moved out of a tab it had to be
  switched to and put where it can be read while an AI works. Both follow the
  tab being looked at --- the folder that tab is in is the one they are about,
  named along the top. Drag its
  edge to resize, drag it shut or press `Ctrl+B g` to put it away, and it opens
  the way you left it next time. It starts put away, because the column costs
  the terminal its width. On a phone it covers the page instead of squeezing
  it, with the top bar left where it is. A git panel opened as a tab of its own
  still works and takes the panel back while it is the one being looked at ---
  there is one panel, and only where it stands changes.
- **The files in the folder, beside the work.** The first thing in that column
  is the working folder as a tree, opened a folder at a time. The search over
  it goes by name or by what is inside, and a search by what is inside comes
  back with the line it found and the number it is on. What counts as "the
  files here" is git's own answer where there is one --- so a search does not
  return ten thousand build artefacts --- while the tree shows everything that
  is actually there, ignored or not. It works in any working folder, repository
  or not.
- **A browser on the machine the agents are on.** A runtime with no window can
  open pages, click them, read them, take their picture and carry their logins
  --- everything `browser_*` has always done at the window, from the same code.
  It drives whatever browser that machine has (`apt install chromium` and it
  uses that one), and if it has none it fetches one at the moment a page is
  first asked for: a version this program names, from Google's own build
  service, checked against a measured SHA256. Nothing is bundled, so anybody
  who never opens a page pays nothing for it.
- **A page can be drawn on the device that is looking, instead.** Settings,
  "where pages are drawn". Drawn here it can be watched from a phone, works
  with nobody connected, and is one signed-in session for every device; drawn
  on the connected device it is native and immediate, but that device has to be
  there and only it can see the page. Either way the page reaches the network
  from the machine the agents are on, so `localhost:3000` means that machine's
  port 3000 from both sides --- names are resolved there too, so a page can
  reach a private network only that machine can see.
- **Every device gets its own key.** Pairing writes a device into a book and
  hands it a key of its own, so one phone can be shut out without touching the
  others. The settings page lists them, with what each is called and when it
  was last seen.
- **The master password can be given to a runtime with no window.** From the
  service manager's credential store, or typed at the terminal with the echo
  off. Nothing is invented in between, and it is never read from an environment
  variable.
- **A window can be the screen of a runtime somewhere else.** `--connect <url>`
  opens the board of a server in a window on this desk.
- **A board served over HTTPS can carry all of this.** The line a device holds
  is plain or encrypted as the board's address says, which is what
  `tailscale serve` puts in front of one.

### Changed
- **Workspaces are now called desks.** Settings from earlier versions are
  carried forward on the first start, with a backup taken first.

### Fixed
- **A runtime with no window threw away every keystroke.** Everything done from
  afar that is not a queue of its own --- typing, picking a tab, the board's
  menu, stopping a run, restarting a tab --- arrives as the keystroke it stands
  for, and that is where it was dropped. A server could be watched and not
  driven, and nothing said so.
- **A board in a browser could not arrange the screen.** Splitting a pane,
  closing one, dragging a divider, adding a tab, naming or closing a working
  folder, the text size and the tab bar's width were all drawn, all sent, and
  all refused on arrival. A phone has no room to arrange panes, which is why
  nobody noticed; a laptop or a Chromebook has.
- **Three things were let through and had nowhere to go**: a pane's own restart
  pressed from a phone, putting away a usage-limit notice, and copying a
  selection. The last of those should never have been sent to the server at all
  --- somebody reading a screen from elsewhere wants what they selected in
  *their* clipboard --- and it is now done where the selection is.
- **A page's HTML was too big to be an answer.** The line carrying answers from
  a device reused the phone's frame limit, which is right for a tap and wrong
  for a page.
- **An evaluation's answer could be taken by whoever read the queue first**,
  leaving the asker to time out for no visible reason.
- **Running the tests wrote rows into a real device book**, because only one of
  them took a book of its own.
- **A page restored from the back/forward cache announced nothing**, so the
  runtime never learned it had arrived somewhere new.
- **A device whose key was taken away went on receiving the screen** through
  the page it already had open. It is now told it was disconnected, at once.
- **Saving the settings erased what a folder knew about itself** --- the
  machine it is on, the project it belongs to, its own protected branches ---
  so a folder on a server became a folder on this PC.
- **A desk's list of model connections was not in force for the tabs started
  at launch**, only after switching desks.
- **Closing the window while it was minimised** brought back an empty frame
  from the notification area.
- **Opening another file in the editor threw away unsaved typing** in the one
  before it.
- **A sign-in window opened by a page could not be driven**, and did not close
  when it asked to; a page opened in the background was drawn over the
  terminal in front; a page out of sight could not be clicked or filled by
  selector.
- **A divider beside an empty pane could not be grabbed**; the empty pane's
  "+ Add tab" was on top of it.
- **Tabs after the ninth could not be picked** from the list, the title bar's
  double-click did not maximise, and the window forgot its layout on every
  start.
- **A `devcontainer.json` or profile saved with a byte-order mark** (as Notepad
  saves it) was ignored.
- **A wrong master password was reported as a missing one.**
- **On a phone, the editor's bar lay over the tabs** and a terminal's first
  lines were hidden under them.

## [0.10.0] - 2026-09-11

SHIKISHA runs on a machine with no screen.

The part that opens terminals, reads what the agents in them are doing, fires
the automation and serves the board is now a runtime of its own, and a window is
one of the things that can drive it. The other is nothing at all: on a server or
a cloud VM, `shikisha-serve` runs the same loop with nothing to draw on and
hands the board to a browser or a phone. It is one static file that needs
nothing installed, it installs without asking for root, and `apt install
shikisha` works. The Windows program is unchanged in every way you can see --
this is the same code, told to run somewhere else as well.

The board on a phone also stopped stuttering: the screen was being sent five
times a second because the push sat inside a check that runs every 200ms.

### Added
- **A runtime with no window, for a machine nobody is sitting at.**
  `shikisha-serve` opens the tabs in your settings, watches them, runs your
  automation and serves the board over the network -- the same board, from the
  same code, with nobody in front of it. It is one statically linked file that
  depends on nothing, so the same binary runs on any distribution, and it keeps
  what you give it under `~/.local/share/shikisha` (or `$SHIKISHA_HOME`, or
  beside itself if you unpacked it somewhere and put settings there).
- **Three ways to install it, and all three check who signed it.**
  `apt install shikisha` and `dnf install shikisha` from
  [pkg.shikisha-term.com](https://pkg.shikisha-term.com), or a one-line
  installer that needs no root at all and puts everything under your own home
  folder. The installer checks the SHA256 *and* an Ed25519 signature before it
  places anything; the package repositories are signed with an OpenPGP key both
  package managers are told to verify, and every `.rpm` is signed itself as
  well as the index. Nothing installed starts anything: `systemctl --user
  enable --now shikisha` is yours to type.
- **A service file, a man page, and a program that can say what it is.**
  `shikisha-serve --version` and `--help` answer instead of trying to run their
  own arguments, `man shikisha-serve` says where the settings live, and the
  systemd unit is a *user* unit -- this program opens your terminals and pushes
  with your git credentials, so it runs as you rather than as a daemon under an
  account that could do none of that.

### Changed
- **The runtime and the window are separate crates, and the compiler keeps them
  that way.** Everything that is not drawing moved into `shikisha-core`, which
  cannot refer to a window, a web view, a tray icon or a file dialog -- what it
  needs from a shell is written down as traits, and a shell fills a mailbox with
  what it saw. `main.rs` went from 12,137 lines to 1,934, and the two loops
  became one: a window and a headless runtime run the same function, given
  different shells. Nothing about the Windows program changed.
- **Where an installed copy keeps your things, on Linux only.** A copy in
  `/usr/bin` cannot write beside itself, so it uses the folder a person's things
  go in on that system. Windows keeps the portable layout it always had: unzip
  it anywhere, copy the folder whole, delete it and nothing is left behind.

### Fixed
- **The board on a phone was being sent five frames a second.** The push that
  sends the screen sat inside a block that only runs every 200ms, so however
  fast anything changed, that was the ceiling. Moved to where the drawing
  happens: measured at 25.6 frames a second afterwards, against 4.8 before.
- **Only the rows that moved are sent,** at the pace the connection can take,
  and a whole grid patches the rows already on screen instead of replacing all
  of them.
- **Two subscriptions the browser held were never let go.** The arms for basic
  auth and for automatic dialog handling said they released on drop and had no
  `Drop` at all, which left request interception enabled with nothing answering.
- **A model tab on Linux tried to start `cmd.exe`.** The idle process a model
  tab holds its display with was written for Windows and named there only; on
  every other system it is a shell waiting on a line that never comes.
- **A tab's open ports could be read off the wrong column** of the system's
  table of listeners, naming a port that was not this tab's. Found by rewriting
  the test to open a port of its own rather than trust the same misreading.

## [0.9.0] - 2026-09-10

The window reaches another machine: its terminal, and its files.

Write `ssh://user@host:port` as a tab and the program makes the connection
itself, so a saved password is handed over in the sign-in rather than typed at
a prompt. Write `sftp://user@host:port` and the same connection becomes two
lists of files, side by side with your own folder. Automation reaches the same
files by naming the tab. A password or a token now belongs to a workspace and
says which sites it may be typed into and whether an AI may use it -- and the
settings page it is registered on was rebuilt, along with the rest of that
page, to one set of sizes.

### Added
- **A tab can be a terminal on another machine, opened by the program itself.**
  Write `ssh://user@host:port` as a tab's command and it connects, signs in,
  checks the server is the one it met last time, and gives you a terminal --
  with the password taken from that workspace's Secrets rather than typed at a
  prompt. `user@host's password:` is `ssh.exe` asking on its own screen, which
  is why a saved password could never answer it. Everything else about the tab
  is unchanged: the screen, the state light, the automation, the recording and
  the session log all read it the same way. **`ssh …` as a command still runs
  `ssh.exe`** exactly as before, agent forwarding and X11 included; this is a
  second way, not a replacement. A server whose key has changed since last time
  is refused rather than asked about, and told plainly.
- **Files on that machine, on a screen.** A tab whose command is
  `sftp://user@host:port` is two lists of files: that tab's working folder on
  the left, that server on the right. Walk either side by pressing a step in
  the path, tick what you want and press **Send** or **Bring here**; the `...`
  at the end of a row makes a folder, renames one or deletes one, and a right
  click or a drag between the sides does the same. Anything that cannot be
  undone -- replacing a file, renaming, deleting -- is asked about first, with
  the path quoted. Neither side goes above the folder it opened on. On a phone
  a switch at the top shows one side at a time. It moves files only with the
  seven commands below and asks the same permission table, so what you can do
  by hand and what a script may do cannot come apart -- and the panel is itself
  a tab those commands can be told.
- **A connection is set up on the tab that uses it.** Address, user, a private
  key or a password, and where the far side opens are all on that tab's
  settings, whether it is a terminal (`ssh://`) or a file panel (`sftp://`) --
  one form, so the two cannot come to disagree about what a server is. Folded
  under it: reaching a server through another one (ProxyJump), a command to
  run when the files that matter belong to somebody else, and keepalives for a
  network that cuts a quiet line. **Test the connection** proves the whole road
  -- address, credential, and that the far end will serve files -- before
  anything is saved, and says the server's own words when it will not.
- **Files on that machine, from automation.** `sftp_ls`, `sftp_stat`,
  `sftp_get`, `sftp_put`, `sftp_mkdir`, `sftp_rename` and `sftp_rm` work over
  the connection a tab already has, and are told which machine by naming that
  tab -- the way the git commands are told a tab. A file already there is not
  replaced unless you say `{overwrite = true}`, deleting takes a file or an
  empty folder and never a full one, and rearranging and deleting are for
  people by default while reading and sending can be opened to an AI.
- **The program can update itself, when asked.** It looks once at start and
  once a day whether a newer version is published (one request for the
  version number; a setting turns it off). If one is, a small card in the
  sidebar says so, once; its two buttons install nothing — one opens
  Settings › Update, the other puts the card away for that version. Settings
  › Update is the one place a version is installed, whichever way you came:
  **Fetch and install** downloads the zip, checks it against its published
  SHA256 *and* a signature made with a key only the release workflow holds,
  unpacks it beside the program's data, and — after the same question quitting
  asks while an AI is at work — swaps the files and starts the new copy. What
  you wrote (`config/`, `data/`, `logs/`, `workspaces/`, `scripts/`) is never
  overwritten; an interrupted swap is put back on the next start; the version
  replaced is kept, and **Go back** puts it back. The Store copy asks the
  Store instead, and its button lets the Store install and then restarts the
  program — which a copy living in the notification area otherwise never
  gives the Store the chance to do.
- **Your settings are copied before a new version first touches them,** to
  `data/backup/`, five copies deep. A version that changes the shape of the
  settings file now adds one step to a list the program carries, and a start
  over a file from several versions back runs every step between in order —
  the program is replaced in one go, the files are carried forward one version
  at a time. Nothing has changed shape yet; the list is empty.

### Changed
- **A password or a token now belongs to a workspace, and says what it is for.**
  Secrets used to be one pool with a list, per workspace, of which of them a
  script was allowed to borrow — a shape nobody could follow, and one that made
  every secret reachable from every rally that had been ticked. Each is now
  registered on the workspace it belongs to (Secrets, on that workspace's
  settings page), and a script names it in one word that means nothing outside
  that workspace. Two more things are asked when you register one: **which
  sites it may be typed into**, and whether **AI may use it** (off to begin
  with). The credentials the program keeps for itself — an SSH password, a
  provider's key — stand behind a name no script can spell. Settings › Secrets
  is now the list of everything this machine holds rather than the way in, and
  Settings › Update many secrets changes the ones that share a name together.
  A secrets file from an earlier version is carried forward on the first start:
  nothing is lost, and what each workspace could use it turns up under that
  workspace's name.
- **Automation addresses a tab by its automation name, and no longer by the
  name on screen.** The name on screen is a heading: you may write anything
  there, and two tabs may carry the same words. Sending work to one of those
  went to whichever came first in the list — quietly, and to the other one
  after a reorder. Every tab now has an automation name whether or not you
  chose it (it is made from the tab's name, and the settings screen shows it),
  no two in a workspace may share one, and that is what `send_to_tab`,
  `show`, the git commands and 🎯 take. Scripts that named a tab by its
  heading need the automation name instead; the manual's "how to point at a
  tab" says where to find it.
- **A workspace has an automation name of its own,** filled in from its
  display name and shown beside it in the settings. It is what the coming
  secret store files a workspace's passwords under, so renaming a workspace
  on screen costs nothing. Bringing in a workspace whose name is already
  taken gives the newcomer a number, the way its scripts folder already got
  one.
- **The settings page was rebuilt to one set of sizes.** Every gap on it is
  now one of seven steps, every corner one of three, and every field the same
  shape: its name above it, the box itself 36px tall, and what it means
  underneath. A button that cannot be pressed yet is grey rather than faint
  blue, and pressing it says what is in the way and points at it instead of
  doing nothing. The left column follows the workspace it is editing: that
  workspace at the top, the app's own settings as one row, and under it a tree
  drawn with elbows, a folder shape and each tab's own colour. Notifications
  split into the three things they actually were, model providers were redrawn,
  and the second list of secrets -- the one that showed every secret on the
  machine as a way in -- is gone.
- The one-line "a new version is available" notice on the board is gone; the
  card and the settings card replace it. The privacy policy says what the
  daily look asks, and that fetching happens only when the button is pressed.
- The phone sends its password for the board in the body of the request, not
  in the address, where proxies and browser histories keep addresses.

### Fixed
- **A script turned away from a secret now says so on screen.** The refusal
  reached the script and the log, and neither is in front of a person: an
  automation stopped and the reason was somewhere you had to know to look. It
  is said on the board, in the same words the script fails with, for all four
  refusals -- a name nothing is registered under, one not open to the AI, one
  not open to a person, and one asked for on a page it does not belong to.
- **A folder whose only tab was a panel was drawn as an empty folder,** and
  every row under it went undrawn -- so the panel had no line to press. The git
  panel had the same silence.
- **A panel opened on a phone never answered.** The window is handed a panel's
  answers directly; from a phone they come down the same socket as everything
  else, and nothing was reading them off it. The git panel had been quiet there
  for as long as it has existed.
- **The bar along the bottom covered a panel's last line.** It floats over the
  pane, which is right for a terminal because its contents scroll back into
  view; a panel's last line does not scroll, so the panel now stops above it.
- **A tab aimed with 🎯 forgot what it was aimed at on the next start.** The
  aim is written back into the settings, and the walk that looked for the tab
  knew where tabs were kept two shapes ago — not the working folder every tab
  made today lands in, so it found nothing and wrote nothing.

### Security
- **A stored password could be typed into any page that happened to be open.**
  `browser_fill_secret` put the value into whatever page the script named, and
  a script an AI's turn set going can open a page of its own choosing — so a
  password meant for one site could be put into a field on another, where that
  page's own code could read it back out. (Masking does not help: it hides
  secrets in text on its way *to* an AI, and this is the value on its way *out*
  to a page.) Each secret now carries the sites it may be typed into, and the
  address is read from the page at the moment of typing, so a page that
  navigates somewhere else stops qualifying. Only `https` pages count: without
  a certificate the name in the address proves nothing, and pointing that name
  elsewhere is a line in a file. A plain `http` server inside your own network
  can still be named, by writing `http://` in front of it: the screen warns
  what that means and asks you to tick a box before it will save. Secrets
  carried forward from an earlier version arrive with no site listed, and the
  message says which setting to fill in.
- **A web page open in a browser tab could type into your terminals.** Every
  page placed in the window talks to the program over the same channel the
  board itself uses, and until now what a page said was taken at face value:
  a page could post the message the board posts when you finish a line in
  the composer, and it went into the tab it named as if you had typed it.
  Now a page that is not the program's own — judged by the address it speaks
  from, not by anything it claims — is heard only for what it may *report*
  (a step it recorded, that it has loaded, the answer to something the
  program asked it) and never for anything that types, runs, changes or
  opens. The answer to a question is taken only from the page it was put to,
  so a tab beside cannot fill in what an automation read from the tab you
  meant. Nothing about ordinary browsing or the automations changes; the
  settings page keeps its full voice. Found in a code review on 2026-09-09;
  no report of it being used.
- **The bar that asks you something about a page is now the program's own.**
  `shikisha.browser_ask` used to draw its words and button inside the page,
  where the page's own script could have pressed the button for you and let
  an automation carry on as if you had. The bar is now drawn under the page
  by the board — the page is held back by its height and never sees it — so
  a press is always a person's. It looks the same, stays up across
  navigations until the script takes it down, and can be pressed from the
  phone. Scripts and `on_press.lua` need no change.
- **Guessing the phone's password is turned away at both doors.** A phone
  holding the link but not the password could try passwords as fast as it
  liked at the board's door, and the reply page's door slowed a guesser by
  sleeping the one thread that serves every phone. Now the two doors share one
  score: two slips cost nothing, the third shuts both for a second, and the
  wait doubles to a minute and no further. A turned-away phone is told how
  long to wait (HTTP 429 with Retry-After) instead of being made to wait, so
  the phone that is already in keeps its screen. Ten quiet minutes forget the
  score.
- The website's build tools were brought up to date (Astro 7, Starlight 0.42,
  Sharp 0.35), which clears every finding of `npm audit` for the site,
  including one about image processing. The site itself is unchanged.

## [0.8.0] - 2026-09-09

The window learns to run several AIs on one project at once.

A project and the branches cut from it are one household in the tab bar; the
dialog that cuts a branch can start an AI in it, or cut one folder per AI so the
same task goes to several at once. The first run points at what to press, a
manual says what everything is, and while a Claude tab is in view the status
line says how much of Claude's allowance is used and when it comes back. The
window also stays alive when closed, and a second start brings it back.

### Added
- **A project and the branches cut from it are one household in the tab
  bar.** The project's own folder heads it, wearing the branch it is on and a
  count of its branches; the branches stand a step in under it, in one box,
  and the count puts them all away or brings them all back. The depth is
  git's own: a folder with no branch open, or a branch whose project is not
  open, is drawn flat as before. A folder nothing runs in yet is placed by
  its path alone, so the list never touches a disk while it draws.
- **The "Parallel work" dialog says what the new folder runs, and can cut one
  folder per AI.** "Start here" chooses between the same tabs as the project,
  one of the AIs installed on this machine, or nothing. "One folder per AI"
  makes a folder for each AI ticked, its branch named for that AI, so the
  same task can be handed to several at once; every `git worktree add` line
  is shown before any of them runs. A machine with no AI installed sees the
  dialog it always had.
- **The first run points at the next thing to press.** A bubble beside "Add
  a working folder" while there is none, then beside that folder's + while
  nothing has been started in it. Each is closed by its ✕ or by doing the
  thing, and never comes back.
- **A manual.** `docs/MANUAL.md` (and Japanese) says what each part of the
  screen is, what every key does as it ships, how a project and its branches
  are made, and what to do when something is wrong. The `?` beside the gear
  opens it on the site; the zip carries it beside the exe.
- **After the first answer an AI finishes here, a small card asks once for a
  star** (a Store review, for the Store copy) and then goes for good.
- **How much of Claude's allowance is used, while a Claude tab is in view.**
  The status line shows the 5-hour and the 7-day window each as a bar with
  words beside it — "20% used · resets in 3h 45m" — asked of Claude's own
  service with the sign-in Claude Code keeps on this PC, once a minute while
  a Claude tab exists, on a thread of its own. Anything that fails — no
  sign-in, an expired one, no answer, a body of another shape — is no bar,
  never an error. A setting under AI providers turns it off. When Claude Code
  itself prints that a limit is near or reached, that line is shown there too
  until it is read.
- **Closing the window no longer ends what the AIs are doing.** The ✕ puts
  the program away in the notification area instead: every tab goes on
  working, automation goes on running, and a phone stays connected and can
  still be notified. The icon there brings the window back with a click, and
  its menu has the one real Quit. The first time the window is put away a
  banner says it is still running in the background and how to get it back.
  A setting under Basic ("The ✕ button") makes ✕
  quit instead, for those who want the old way. Quitting — from the icon,
  from Ctrl+B q, or from ✕ with that setting — asks first while a tab is
  still working, because the conversation comes back next time and the work
  in progress does not. A Windows notification clicked while the window is
  put away brings it back to the tab it was about.
- **Starting it again brings the running one back.** With the program living
  on after its window is closed, a second click on the shortcut would have
  started a second copy over the same settings, session file and phone port.
  Now the second one asks the first to show its window and leaves, the way a
  chat app does. Only a copy on the same folders counts: a demo copy or a
  portable copy elsewhere runs beside it as before.
- **A window put away gives its memory back.** The board is a Chromium page,
  and Chromium keeps a browser process and a renderer for it — some two
  hundred megabytes for an empty board, and hiding the window released none
  of it. Put away, the board's page is dropped altogether and built again
  when the window comes back, which takes about a third of a second; measured
  on an empty board, the program went from 216 MB to 13 MB while away. The
  pages placed inside the window — a browser a rally is driving, the settings
  — are kept, because those hold state a person would lose, so with one of
  those open what is given back is the board's share.

### Fixed
- **Exporting a workspace exports the workspace.** Since tabs moved inside
  working folders, the file "Export this workspace" wrote had the name and
  nothing else: no folders, no tabs, and no scripts, because they were only
  looked for where tabs used to be. Scripts were also looked for one folder too
  deep — inside `config\` rather than beside it, where a tab runs them from —
  so even a workspace written the old way went out without them. The file now
  carries the folders with their tabs, the tabs nested under tabs, and every
  script they point at; a file written by the older version still imports, its
  tabs landing in the first folder as the program has read them all along. A
  file from before this fix would have opened as an empty workspace on a
  version that only knew the old shape, so the file's version number went up:
  such a version now says it cannot read it instead.
- **The Store copy runs the scripts a person writes.** An installed copy keeps
  its settings under `%LOCALAPPDATA%\SHIKISHA-TERM`, and its `scripts\` folder
  belongs there with them — but automation was looked for only beside the exe
  (the read-only package folder, where the shipped examples are) and in the
  working folder, which for a program started from the Start menu is
  `C:\Windows\System32`. So a script written there never ran, and a folder the
  settings screen made for one went to System32. Automation is now looked for
  under the layout root first, then beside the exe, and made under the root
  when it does not exist yet. Nothing changes for the download, where the two
  are the same folder. A script that could not be read is also written to
  `logs\hooks.log` now, not only flashed on the board for a few seconds.
- **An imported workspace does not grant itself this machine's secrets.** The
  allow-list travels out with the workspace, as a note of what it needs, but
  is dropped on the way in; the person grants it again in the settings,
  knowing what is being handed over.

## [0.7.0] - 2026-09-08

The phone stops needing the page open.

A tab that finishes can now reach three places it could not before: this PC's
own notification area, where a banner arrives over whatever is on top and a
click puts the window back at the tab it came from; a phone, by Web Push, with
nothing in the middle that can read it; and the home screen, as something that
opens like an app rather than as one browser tab among thirty.

All three sit behind the same gate, which is that a browser will only do this
for a page it considers secure. `tailscale serve` settles that in one command,
and the program now notices when somebody has run it and hands out the HTTPS
address instead — for the QR code, for the reply pages a notification links to,
and for the board's own address as automation sees it.

### Added
- **A phone offers to be notified, by itself.** Naming "a phone" as where a
  tab's answers go used to leave the last step — pressing "Register this
  device" on the phone, under its settings — to be found. Now the phone's own
  board says it at the top, in one press, whenever the settings ask for a phone
  and that phone is not one yet. On the PC the settings show the QR code and
  the two steps instead of a button that could only ever have registered the
  PC, and change by themselves the moment the phone presses; a tab's list of
  destinations ends with "Add a destination…", the way its list of AIs ends
  with "Add an AI…"; and a notification that could not be sent is said on the
  board, not only in the log.
- **This PC's own notification area, as a notification destination.** Slack,
  Telegram and Discord all reach a phone. None of them reaches the person
  sitting at this PC with the window behind a browser, which is the one place a
  chat app is the wrong answer. "This PC" joins the list by name, so a tab's
  notify setting and `shikisha.notify()` reach it the same way as the rest, and
  there is nothing to fill in — no webhook, no token, no account. Clicking the
  banner brings the window forward showing the tab the notification came from.
  The portable copy writes itself a Start Menu shortcut the first time one is
  actually asked for, because Windows will not accept a notification from a
  program the shell has never seen; never at startup, since a program told to
  notify nobody has no business putting itself in anyone's Start Menu.
- **A phone, with nobody in the middle.** The other destinations reach a phone
  by way of an account somebody else runs, which means the answer an AI gave on
  this machine travels through a company's servers to get back to the person
  who asked for it. "Phone" does the same job without that: the phone's own
  browser keeps a subscription, each message is encrypted **for that phone**
  before it leaves this machine, and the browser vendor's push service carries
  a sealed envelope it cannot open. No account is created and nothing is signed
  up for. A phone registers itself from the settings screen; the reply link,
  where there is one, becomes where a tap goes rather than a line of text
  nobody can tap.
- **HTTPS, when Tailscale is already in front.** The phone link is an
  `http://100.x.y.z` address — encrypted and reachable only by your own devices,
  and still not a *secure context* as a browser counts them, which is the gate
  in front of home screens and notifications alike. `tailscale serve --bg 8787`
  puts a real certificate there, and the program adopts that address only after
  two things hold: a serve rule names our own port, and a request through it
  comes back. A link handed out from a train that does not work is worse than a
  plain one. A publicly funnelled address is refused outright — it is
  indistinguishable from a private one by looking at it, and adopting it would
  mean the badge under the QR code lying about who can reach this.
- **The board can live on a phone's home screen.** A manifest, the icons a
  launcher asks for, and a service worker, all served without the access token
  because a browser fetches them on its own account, days later, with none of
  the page's credentials. The token is never put in the manifest — the page
  goes to some trouble to keep it out of anything that persists — so the offer
  only appears when the pairing is the fixed kind that outlives a browser tab.
  An icon that opens and asks to be paired, and cannot be, is worse than no
  icon.
- **A page about all of it**, at
  [shikisha-term.com/phone](https://shikisha-term.com/phone/): what works on
  your own Wi-Fi with nothing installed, what reaching the machine from a café
  costs, and what the one command is for.
- **Browse…, on a phone.** The settings' folder and file fields used to lose
  their Browse button on a phone, with a note to type the path in instead —
  the button opens the PC's own file dialog, and there is nobody at that screen
  to answer it. The phone now gets the list the sidebar already walks: the
  PC's drives and folders, one level at a time, and a file where a file is
  wanted (an SSH key, the secrets file). What is chosen is written the way the
  settings write it, relative to the config folder when it is under it. On the
  PC the operating system's dialog stays, since it knows about quick access,
  search and network places and the list does not.

### Changed
- **A correction to 0.6.0's terminal-engine claims.** That release said the
  bundled console was faster than the one in Windows and that the older one
  drops or rewrites some sequences, with figures. Measured again, this time
  through the program itself rather than at the pipe's mouth — a stand-in
  program that draws the way a terminal application does, run through a real
  tab in three shapes, on both engines, with and without the passthrough flag
  the newer engine offers — the two are indistinguishable on this machine:
  byte-identical output, timings that overlap completely, and the older engine
  carrying the image blocks it is documented to drop. The figures could not be
  supported by anything this program can measure, so they are withdrawn: the
  settings hint, the log line and the landing page now say only what is
  checkable, which is which engine is in use and that the shipped one is a
  fixed version we have checked, so the answer does not depend on how up to
  date the machine happens to be. The bundled engine still ships, for that
  reason alone. The measuring instrument stays in the tree as ignored tests.

### Fixed
- **A new tab starts as an AI.** Adding a tab landed on "Command (PowerShell /
  cmd)" with "e.g. claude" under it, which is an example from the wrong
  category and the one route that skips the AI panel where the auto-approve
  switch and the conversation switch live. A tab now arrives as the AI CLI this
  machine actually has, and the command field's example is a shell, as its
  category says.
- **The "pick up where this tab left off" switch says when it cannot.** It sat
  there lit whether or not it had anything to act on. A command that names its
  own conversation is obeyed as written, and a CLI that cannot be told which
  conversation to open starts a new one either way; both now grey the switch
  and say which of the two it is.
- **On a phone, the 🎯 row's sentence has a line of its own.** The row's fixed
  parts already filled the width, so the reason a tab could not be driven was
  squeezed to nothing and ran on under the Settings button and off the edge.
  The sentence now wraps on a full-width line under the row, the way to
  Settings is the bar's fixed ⚙ at the right like every other panel's, and the
  📼 panel's status line gets the same treatment.
- **The gear opens the settings on the tab in view -- even a tab with no
  name.** Pressed while on tab 2, it used to land on the workspace's page and
  leave the tab to be found in the list. The tab now rides along by its place
  (which folder, and which tab within it), from the window and from a phone
  alike, so a tab that was never named -- no display name, no automation id --
  lands just the same. And a tab that reaches its settings with no automation
  id is given a unique one there and then, shown in the field and free to
  change, so nothing that has to be pointed at stays nameless.
- **A folder just added is on screen.** The sidebar's folder headings were
  worked out from the tabs, so a folder with no tab in it -- which is what a
  folder just added is -- was nowhere at all; the settings had it, the window
  did not, and whether adding it had worked was anyone's guess. An empty
  folder now has its heading, its + blinks, and that + is the same one every
  folder has: the next thing to press, not another way to press it. On a
  machine with nothing set up yet, "add a working folder" blinks the same way.
  The three names one act had -- add a folder, open another folder, work
  here -- are now one.
- **Adding a folder no longer takes the tabs a workspace already had.** A
  workspace written the old way, with its tabs beside the folders rather than
  inside one, read those tabs as the first folder's. Adding a folder made the
  new one the first, so every tab moved into it and asked for a restart. The
  old tabs are now put into a folder of their own before anything is added.
- **"Add a working folder" works from a phone now.** The sidebar's folder list
  was built so a phone could walk it, and then the request that asks for it
  was refused at the phone's gate — and, behind that, had no route to the list
  — so the dialog opened, and stayed empty. The list reads folder names;
  choosing one writes a folder into the settings, which is no more than adding
  a tab from the phone already does.
- **On a machine without the WebView2 runtime, the program now says so instead
  of disappearing.** Every window here is drawn with WebView2, so a machine
  without it cannot show one — including the message explaining that. What
  happened until now was twenty seconds of nothing followed by a program that
  closed without a word, which is the second half of a Store review that
  reported the app "loads indefinitely on a clean test device"; the first half,
  an undeclared Visual C++ dependency, was answered a while ago by linking the
  C runtime into the binary. The runtime is now asked for before the first
  window rather than discovered through its failure, and the dialog offers to
  open the page it comes from — or hands over the address, on a machine with
  nothing registered to open a web page with. Windows 11 carries the runtime in
  the box; Windows 10 does not.
- The board now also answers on `127.0.0.1`, through the same handler and the
  same token. `tailscale serve` will not proxy to this machine's own tailnet
  address — every request comes back 502 — so without this the HTTPS front door
  could not reach it at all.
- On a phone, the top bar and the tab drawer now start below the strip the
  screen keeps for its clock and camera. In a browser tab that strip is zero;
  it is only real once the page runs full-screen, which it now can.
- A reply link now works when the board has a password. It used to refuse the
  link outright, which protected nothing that asking does not and took the
  feature away from everybody who had set a second factor. The page asks for
  the password once, on that device, and remembers it afterwards; nothing about
  the tab -- not its name, not what it said -- is on the page until it has been
  given. Wrong answers are made to wait, a little longer each time: a reply link
  is meant to be posted into a chat, so it is the one door somebody could reach
  without a full-machine credential in their hand.
- The "add a reply link" switch is no longer offered for a notification to this
  PC. Clicking that notification already opens the tab, which is a shorter way
  to the same place, and the link would never have appeared anyway.


## [0.6.0] - 2026-09-06

The terminal underneath got faster and more honest, and the phone in your
pocket got a way to answer.

Windows hands every terminal a pseudo console, and the one it hands out is the
older design: it parses what a program writes into a text buffer and re-renders
a picture of that buffer down the pipe. Measured here, it drops whole sequences,
rewrites others, and spends 286ms and 2.93MB where Microsoft's newer one spends
119ms and 2.17MB on the same ten thousand lines of Japanese. That newer one now
travels with the program, hash-pinned and never re-signed.

And the notification a tab sends when it finishes can carry a link to a page
holding one tab, what it said, and a box to answer in -- so "yes, go ahead" no
longer means walking back to the PC. The link is not the key to anything: it is
a ticket for that one tab, it expires, and disconnecting tears it up.

### Added
- **Answering from the notification, without opening the board.** A message
  saying a tab has finished can carry a link to one small page: that tab's
  name, what it said, and a box to answer in. Nothing else — no tab list, no
  settings — because nothing else is being decided. When the answer was a
  question with numbered choices, they become buttons. Off unless asked for,
  per tab, with the reason in plain words beside the switch: whoever can open
  that link can type into that tab, and if that is more than one person they
  are sharing one AI account, which most subscriptions forbid.
  Hand-written automation can build the same link with
  `shikisha.reply_url(tab)`.
- **Discord, beside Slack and Telegram.** Same shape as a Slack webhook — a URL
  that takes a JSON body — so it is one more entry in the notification list,
  with the webhook saved encrypted like the others. Messages are now cut to fit
  each service's ceiling rather than being refused whole: a notification that
  fails is worse than one that is short, because nobody is waiting for the log
  line that says so. And a send that fails now names the destination it was for.
- **The newer ConPTY travels with the program.** Windows carries two pseudo
  consoles. The one in the box parses what a program writes into a text buffer
  and re-renders a picture of that buffer into our pipe; the newer one, which
  Microsoft distributes signed and under MIT, copies the bytes through
  untouched. Measured here, on Windows 10.0.26200: the older one drops kitty
  graphics and Sixel entirely, rewrites the parameters and terminator of an
  OSC 8 hyperlink, reorders escape sequences against the text around them, and
  spends 286ms and 2.93MB where the newer one spends 119ms and 2.17MB on the
  same ten thousand lines of Japanese. Its output is not even the same twice.
  `conpty.dll` and `OpenConsole.exe` now ship beside the executable, pinned by
  hash and never re-signed by us, and the terminal picks them up with no code
  of ours involved. The settings screen says which one is in use, because both
  ways of ending up on the older one — a download that arrived without the
  files, and one file arriving without the other — are otherwise silent.
- **The settings screen offers what this machine already has.** A WSL tab asked
  for a distribution name typed into a box whose placeholder said "Ubuntu", and
  an SSH tab asked for a host name the same way; one wrong letter made a tab
  that fails to start with a command line that looks right. Both lists are
  already written down on the machine — `wsl.exe` knows what is installed and
  `~/.ssh/config` knows what has been connected to — so both are now offered as
  suggestions. Suggestions, not a menu: a distribution installed a minute ago is
  not in the list, and typing still works.

### Fixed
- **Tabs written by an older version are not silently lost.** Tabs used to be
  written beside the working folders rather than inside one. When that shape
  stopped being read, every tab in a settings file from the older version
  stopped existing — no error, no warning, a workspace that simply opened
  empty and no way to tell why. They are read again, into the folder they
  would have been put in, by the program and by the settings screen alike;
  saving from that screen writes the file back in one shape rather than two.
- **A progress bar is no longer read as a message.** A program reporting how far
  along it is sends the same escape sequence as one sending a notification, with
  a number in front. That number was being read as the message: a tab would say
  "4;1;50" on screen, hand it to the automation, and send it to whatever phone
  the notification settings pointed at — once per percent, for the length of the
  job. Progress is now told apart from a sentence.
- **Closing a tab closes what the tab started.** Killing the program a tab
  launched has never reached what that program launched: a `.cmd` shim is a
  `cmd.exe` holding a `node`, and killing the shim left the node running, with
  the folder still open, visible only in Task Manager. Every tab now owns a job
  object, so its whole tree ends together — when the tab closes, when it is
  restarted, and if this program dies without getting the chance to tidy up.
- **The app wears its own icon, whole.** The window never said which icon it
  wanted, so the title bar and Alt+Tab drew Windows' default grey window shape
  while the taskbar went and found the one in the exe — two pictures for one
  program, and the one in the corner of our own window was not even ours. And
  the picture the taskbar found was a fragment: the small drawings inside
  `icon.ico` were a crop of the logo, cut off at the canvas edge, so what showed
  up was a piece of a hand. Every size is now its own drawing of the whole mark
  — bolder as it gets smaller, because a hairline that survives at 256 pixels is
  gone at 16.

### Changed
- **"Tell me when this tab answers" now says enough to act on.** It said "X
  finished responding", which really means "come back to the PC and look". The
  message now carries the opening of the answer — most of the time that is the
  answer, and the walk can be skipped — and the address of the board, so a
  phone can go straight there. That address never carries the access token: a
  phone that has been paired opens it and is already signed in from its own
  storage, while the same line sitting in a team channel hands over nothing.
- **A tab that is not sending UTF-8 says so.** The characters came out wrong and
  nothing else happened: the program was fine, the terminal was fine, and the
  one setting that fixes it is the one nobody knows to look for. A tab now says
  what happened once, and names the encoding this machine most likely meant.
  It is a sentence, not a switch — re-decoding on a guess would be wrong the
  moment a program really did send something that is not text.
- **A tab with no folder of its own follows its shell.** A shell that announces
  where it is working (`OSC 7`, or ConEmu's spelling of it) is now understood,
  including from inside WSL, where `/mnt/d/work` is this machine's `D:\work` and
  `/home/me` is reachable only through `\\wsl.localhost\`. A folder somebody set
  still wins, and a `cd` typed inside a tab does not move the tab; what changes
  is where a file dropped from a phone lands when nobody set one — which used to
  be whatever folder this program happened to be running from. A directory
  announced from the far end of an ssh session is not treated as a place here.
- **The phone QR hands the link over instead of printing it.** Under the code
  there used to be the address with its token stripped off — safe to look at,
  and useless: nothing opens with it. In its place are the two things worth
  pressing. 📋 puts the real link, token and all, on the clipboard, which is how
  you reach a phone that cannot photograph the screen it is on. Beside it a
  badge says which network that link leads to: green for Tailscale, amber with a
  warning mark for the home LAN, because "who else can use this" is the one
  thing about an address that a person cannot read off the digits. Both the
  board's overlay (`Ctrl+B 0` → `i`) and the settings screen.

## [0.5.1] - 2026-09-03

The program stopped needing the Visual C++ Redistributable. It was never
mentioned anywhere, because nobody had noticed it was there: Rust links that
runtime from outside the binary by default, so an unzipped copy quietly
depended on the machine having had Visual Studio near it at some point. The
Microsoft Store found it before a person did, and refused the first submission
twice over -- once for the undisclosed dependency, and once for an app that
"loads indefinitely" on a test device that did not have it.

### Fixed
- **A machine that has never seen Visual Studio can run this.** The C runtime is
  linked into the executable now, so `VCRUNTIME140.dll` is not something the
  download asks the world for. "Unzip it anywhere and run it" is true again.


## [0.5.0] - 2026-09-01

A tab used to know only what to run. Now it knows *where* — every tab sits in a
working folder, folders sit in the sidebar, and a branch can be given a folder
of its own without leaving the window. On top of that sits a git panel: staging,
committing, branching and merging, drawn where a terminal would be, and an AI
that untangles a merge while a person decides it.

### Added
- **Working folders.** Tabs are grouped by the folder they run in, shown in the
  sidebar, and named the same word everywhere -- screen, settings and
  `config.json`. A project can be given a colour, or left to pick its own.
- **A git panel, launched like a tab.** Nine primitives underneath it: the
  history and the working tree are the same panel seen from two sides, a piece
  of a file can be staged without staging the file, and the panel folds onto a
  phone.
- **The commit message can be written for you**, and the button that does it can
  be edited. `ai_ask` exposes the same assistant to Lua.
- **A branch can have a folder of its own** (a git worktree), made from the
  sidebar, thrown away once there is nothing left to lose, and carrying along
  the files git leaves behind.
- **The project decides which branches refuse a commit**, and says which
  branches are shared where anyone can read it.
- **Shift+Enter** is a key of its own, for the programs that ask for it.

### Changed
- **Settings became four visible levels**, told apart by where a row starts. A
  workspace's row *is* the workspace, folders sit under it, and what you fold
  stays folded.
- **One table decides who may call what** -- human or AI -- and a test keeps the
  screen honest about it. A command's name is the way into the manual.
- **A tab's state comes from where the CLI says it is working**, which holds
  still, rather than from a guess that moved.

### Fixed
- **A folder that is not on this PC stops its tabs instead of moving them**, says
  which project it held, and offers to fetch it. When it turns up, the tabs go
  back to work.
- **What a full-screen tool copies, the terminal finishes.**
- **"git did not answer" stopped being read as "nothing is ignored".**

## [0.4.0] - 2026-08-31

The dot beside a tab used to be a guess, read off the screen the way a person
reads it. The AI itself will simply say — so now it does, and the dot is right
the moment a turn starts, the moment your answer is wanted, and the moment it
is over. The built-in browser also stopped swallowing the windows pages ask it
to open, which is what a sign-in button usually needs.

### Added
- **The AI tells the app what it is doing, instead of being watched.** Turn it
  on per CLI in Settings, under carrying conversations. The dot beside the tab
  then goes yellow the instant you press Enter, blue the instant a permission
  dialog wants your answer, and green the instant the reply is finished —
  instead of a second or two later, and instead of turning green because the
  AI happened to pause mid-thought. It works whatever language the CLI is in,
  under any colour scheme, and whether or not it draws a word the app knows.
  Claude Code and Codex both support it; Codex asks you to approve it once, the
  next time it starts.
- **Read the whole conversation on your phone, as a document you can scroll.**
  A full-screen AI keeps no history the app can page through, so the reply you
  wanted to re-read was gone the moment it scrolled by. The words now come from
  the record the CLI keeps for itself: it opens on the newest answer with the
  message that prompted it above, and older turns arrive six at a time when you
  ask for them. Text you can flick through and select, not a grid of characters
  turned page by page. Available for the CLIs that keep such a record (Claude
  Code, Codex).
- **A second reload button, the one that ignores what is stored.** Next to Reload
  is Hard reload — the page and everything it is built from is fetched again.
  Shift-clicking the plain one does the same. Each has its own switch in the
  tab's settings, so a page can show one, the other, or both.
- **The browser can be told what name to give sites (UA).** Empty means it looks
  like Edge, which is what it has always looked like. Fill it in when a site
  answers "this browser may not be secure" and will not let you sign in. There
  is one for the whole app in Settings, and one per browser tab for the site
  that needs something different from the rest.

### Fixed
- **A sign-in button that opens its own window now opens it.** "Sign in with
  Google", and any link set to open in a new tab, did nothing at all: no
  window, no error, no sign that anything had been pressed. Windows a page asks
  for are now taken into the pane the page is in, with a small bar across the
  top carrying the site's address and a ✕ to close it. The page that opened it
  keeps hold of it, which is what lets a sign-in finish and hand you back.
- **The "waiting for your answer" dot is yellow.** It had been drawn in the same
  grey as a tab sitting idle — the one dot whose whole purpose is to be noticed.
- **A tab restarted into the conversation it was having.** In a workspace with
  no automation of its own, the first thing a CLI reported at startup — which
  is the id of the conversation to come back to, and it is said exactly once —
  was credited to no tab at all and thrown away. Restarting then started a new
  conversation while the settings screen went on saying it would carry the old
  one over.
- **The dots down the tab list line up.** An AI tab carried a small coloured
  chip in front of its dot, so the column you scan for "which of these needs
  me" zig-zagged. The colour is still there, on the bar down the left of the
  row and on the name.
- **A terminal watched from a phone stays the phone's width, instead of
  snapping back to the window's the first time a tab is switched.** The phone
  measures its own screen and the terminal is cut to fit it -- that part has
  worked for a while -- but so does the window, and both of them re-report as
  they redraw. Switching tabs redraws the pane tree at the window, which
  re-reported there, so the size the phone had just been given was taken back a
  frame later, mid-session, with nothing on the phone having changed. What that
  looked like depended on the interface being watched: Codex draws down the
  left, so it went on looking about right, while Claude Code rules a line clean
  across the terminal and hung two thirds of itself off the right edge, to be
  read by scrolling sideways. Who decides is now settled in one place, from who
  is actually looking rather than from who spoke most recently: **a phone that
  is watching decides, and the window has its own shape back the moment none
  is** -- within a few seconds of the phone being closed or falling asleep,
  which a small heartbeat down the same line is what makes noticeable. A phone
  whose network won't hold a socket open, and which falls back to asking for
  the state instead, counts as watching just the same.

## [0.3.7] - 2026-08-29

Typing to an AI that is thinking is quick again. The window had been rebuilding
the whole terminal for every turn of a spinner, and the person at the keyboard
was the one paying for it.

### Added
- **How long to wait for a model's reply is now yours to set, per connection,
  and 0 waits as long as it takes.** A limit is worth having — it is the only
  thing that tells "still working" apart from "never coming back" — but one
  fixed number cannot serve both a cloud API that answers in seconds and a
  model on the machine next door. A 27B thinking model took **320 seconds** to
  answer "just say OK", nearly all of it thinking, so the old fixed 180 meant
  it could never once finish; and what it said when it gave up was
  `timeout: global`, which names neither what was waited for nor for how long.
  Each connection in Settings now carries its own number of seconds (blank
  keeps the old 180), and running out of it says so, with the number in it and
  where to change it.

### Fixed
- **Typing into the sub-input bar while an AI is thinking is quick again.**
  Keystrokes arrived a second late, on a machine with nothing else to do. Every
  time the screen changed by so much as one character — which is what a spinner
  turning over is — the window rebuilt the terminal's entire contents as HTML
  and handed the page the lot. The page then threw away every element on screen
  and built them again, and the browser has to finish that layout before it can
  answer the one question the input bar asks on every key: how tall is this box
  now. So the person typing paid for the AI's spinner, several times a second.
  Only the lines that actually moved are sent now (the whole grid still goes
  over when the screen changed shape, or when most of it moved anyway). Two
  more things were being done for nothing and have stopped: the grid was
  rendered every frame just to compare it against the last one, and the state
  the board shows was assembled twice a frame. Measured against Claude Code
  with a screenful of Japanese on it: the layout a keystroke waits for went
  from 5.7ms to 1.0ms, the page's own work from 177ms to 91ms per second, and
  the window's share of a processor core from 35% to 21%.

- **A tab at work no longer costs a fifth of a processor core to indicate.**
  The little dot beside it faded in and out on a curve, and a curve has to be
  redrawn on every frame the display puts up, for as long as the agent is at
  work — which is precisely the minutes when its owner is trying to type. With
  that one animation stopped the window went from 35% of a core to 11% while a
  tab churned away. It blinks between the two values now, the way the
  terminal's own cursor always has: two redraws a second, and it still reads as
  "this one is alive". The ball waiting for a human is the same animation and
  gets the same treatment, and the green ring on the "start the discussion"
  button breathes six times and then stops — that bar waits for a person, so
  "forever" really meant "until they come back".

- **A model connection edited while its tab is open now reaches that tab.** The
  providers were worked out again on every settings save, and then nobody was
  told: a tab keeps the connection it was launched with, so the new endpoint,
  the new key and the new wait all sat in the file being ignored while the tab
  went on failing exactly as before. Setting the wait to 0 and watching the tab
  give up at 180 seconds anyway is what it looked like from the outside — 180
  being what that tab had been holding since it opened. Tabs in workspaces that
  are off screen are handed the new connection too; they are just as open.

- **A Codex tab waiting to be trusted looks like one waiting for a person, not
  a working one.** On its first launch in a folder Codex stops and asks "Do you
  trust the contents of this directory? **Working** with untrusted contents
  comes with higher risk of prompt injection" — and `Working` was a busy
  pattern, so the tab spun as though it were hard at work while it was in fact
  blocked, unanswered, having started no conversation at all. The same bare
  word matched any line of Codex's own output containing it (a diff of a script
  that prints `Working tree is not clean` was enough), and unlike a spinner
  that line does not go away, so the tab stayed "busy" for good. Busy now looks
  for Codex's own indicator rather than the word, and the trust prompt is
  recognised as the question it is.
- **A tab that cannot find its conversation says so.** Claude Code is handed a
  conversation id at launch, so the app always knows which one a tab is having.
  Codex cannot be told, so the app has to recognise the conversation from
  Codex's own records — by the folder they say they belong to — and when that
  failed it failed in complete silence: the tab started fresh, and the settings
  screen went on showing its ticked `Pick up where this tab left off` with
  nothing anywhere to say the tick could not be honoured. Two folders are now
  the same folder whatever the spelling (`D:/Simic2`, `D:\Simic2` and
  `D:\simic2` are one folder to Windows and were three to the matching), and
  when the conversation still cannot be pinned down the log says what was
  looked for, in which folder, and which folders the records actually claim.
- **A long message typed into the sub-input bar is actually sent.** Paste a
  page's worth of text at a Codex or Claude tab and press Send, and nothing
  happened: the text sat in the CLI's input box, unsent, until the next thing
  typed carried the whole lot in with it. The recipient takes a paste in one
  character at a time and falls a long way behind; the Enter written next
  joined the same queue and was read as part of the paste, where it means a
  newline and not "send this". Waiting longer could never fix it — the wait was
  on our clock and the queue was on theirs, and a Codex CLI taking in 20,000
  characters drew nothing at all for two seconds, so "it has gone quiet" looked
  exactly like "it has finished". The paste now goes over a piece at a time,
  each piece handed on only once the recipient has drawn something, so by the
  last one it is caught up and the Enter lands where it belongs.

- **Reopening the app comes back to the conversation, not to an empty prompt.**
  Closing SHIKISHA-TERM in the middle of a job and starting it again put the
  workspace back, put the panes back, and quietly started every AI on a brand
  new conversation. The id of the one it had been running was written down and
  read back at startup, but it was only ever handed over by Ctrl+B r, on a tab,
  one at a time — and nothing on screen said so, which is why the way back was
  not findable by anyone who did not already know it was there. The settings
  screen even promised the opposite, in as many words. Each tab is now launched
  back into the conversation it was having, so its history is on screen again;
  `Pick up where this tab left off`, in that tab's settings, turns it off for a
  tab that is better off clean. A conversation that has been deleted since, a
  tab that is new, and a CLI that cannot be told which conversation to resume
  all still start fresh, silently, because starting fresh is what a tab
  normally does.

### Changed
- **Restarting belongs to the pane it restarts.** The ↻ next to the emergency
  stop could only ever reach whichever pane had focus, so with the screen
  divided the other half could not be restarted without first going and
  standing in it. Each pane's caption now carries the pair itself: ⟳ carries
  the conversation on, ⟲ starts a new one — the two keys Ctrl+B r and Ctrl+B R
  already stood for, on the pane they are drawn on. A pane whose thing has
  already exited restarts on the first press; a live one asks twice. A phone
  keeps the button in its status bar, where it is not ambiguous: there are no
  panes to point at, and a phone watching an SSH tab that dropped is exactly
  who needs it.

## [0.3.6] - 2026-08-27

Looking at INDEX no longer wrecks what the AI had drawn, and the executable
finally says who wrote it.

### Fixed
- **A screen covering the panes no longer resizes the terminals underneath.**
  Opening INDEX, or the settings form, told every running AI that its window
  had shrunk to 20 columns by 5 rows — then told it to grow back the moment the
  cover lifted. Anything that redraws on a resize, which is every AI CLI built
  on Ink (Qwen Code, Gemini CLI, Claude Code), reflowed its whole interface into
  that and could not put it back: what returned was blank rows and a frame cut
  off mid-line, repairing only where the next keystroke made the program draw
  again. That is why typing appeared to fix it a piece at a time. The cause was
  the same one behind the misplaced toast in 0.3.5 — a hidden element reports a
  rectangle of zeros rather than no rectangle at all — caught that time where
  things are *placed* and missed where they are *measured*. Measured on a
  running window, opening INDEX went 118x47 → 20x5 → 118x47; it now stays
  118x47 throughout. A covered pane has not changed size; it is only not being
  shown.

### Changed
- **The executable says who wrote it.** `LegalCopyright` read "MIT License",
  which is the name of a license and not a copyright notice — no holder, no
  year, which is the one thing that field exists to state. It now reads
  `Copyright (c) 2026 styleio. MIT License.`, `CompanyName` names the author
  rather than repeating the product, and `OriginalFilename` and `InternalName`,
  both of which were empty, are filled in.

### Added
- **The download says what it is made of.** MIT, BSD, ISC and Apache all grant
  what they grant on one condition — that their copyright notice travels with
  the code — and the zip carried none of them, which is a download handed out
  outside the grant and the first thing an OSS compliance review looks at.
  `THIRD-PARTY-NOTICES.txt` now ships beside `LICENSE` with the full terms of
  every component the Windows binary is built from, 209 of them: not a
  general list of what the project has used, but what this build links.
  `tools/notices.ps1` writes it, `dist.list` carries it, and CI fails a pull
  request that adds a dependency without rerunning it. The file is written in
  a fixed order, with the crate itself left out, and reading only each crate's
  own root for its terms — a crate that repeats its licence header atop every
  source file was otherwise credited with the text of one of them, picked in
  whatever order the filesystem happened to hand them over. All three are what
  let that check compare the same text on two machines.
- **A copyleft dependency can no longer arrive in silence.** `about.toml` names
  the licenses that may travel inside the download; one that is not on that
  list stops generation rather than reaching a user by way of some transitive
  version bump. Nothing in the tree is copyleft today.

## [0.3.5] - 2026-08-27

The dashboard answers again. Every menu item on it that replies with a
message had its reply drawn off the screen, which on a new install is the
first thing anyone meets.

### Fixed
- **The dashboard's menu answers again.** On a brand-new install, five of its
  items did nothing at all: *Connect from your phone*, *Restart stopped tabs*,
  *Switch workspace*, *Send a test notification*, *Master password* — no action,
  no explanation, nothing to tell a first-time user whether the app was broken
  or they were. Each of those answers with a message, and the message was being
  drawn off the screen: the dashboard and the settings form cover the panes, a
  hidden pane reports a rectangle of zeros rather than no rectangle at all, and
  the toast — which is seated over the pane it is about — was placed by those
  zeros at `left:-290px, bottom:998px` in a 900px-tall window. With the panes
  covered, the thing being talked about is the whole content area, so that is
  what it is seated on now.
- **Nothing is left sitting on a pane that isn't there.** The same zeros placed
  the composer and its ✏️ pen, which is why they were invisible on the dashboard
  rather than wrong. They now come and go with there being a pane to type into,
  on both the window and a phone — a Send on the dashboard was addressed to a
  pane that is not in front, and reached nobody.
- **"Switch workspace" says when there is nowhere to switch to.** With a single
  workspace it opened nothing and said nothing, which is indistinguishable from
  a broken button.

## [0.3.4] - 2026-08-27

A discussion that starts when you ask it to and says so when it cannot, one
place to type whatever pane you are in front of, and a line that goes to the tab
it was addressed to.

### Added
- **`shikisha.note(tab, "text")`** writes a line **on** a tab's screen for the
  person watching. Nothing reaches what runs there and no answer is expected —
  the counterpart of `send_to_tab` for a pane that has to be told something
  without being asked anything.

### Changed
- **One sub-input bar, for every pane.** A model pane used to carry a composer
  of its own — its own field, its own Send, its own Enter — pinned to its floor,
  while every other pane used the shared bar. Two composers meant two answers to
  every question asked of one, and they had already drifted: the quick actions
  and the phone's key row existed on only one of them. There is one field now.
  On a model pane it offers the quick actions and nothing more (there is no
  command line there to aim a target at or to suggest a command into), plus the
  key row on a phone, and the empty field names the pane it will speak to.

### Fixed
- **A discussion actually starts, finishes, or says why it did not.** Opening a
  workspace left the opening speaker's briefing sitting in its input box as an
  unsent draft, showed nothing at all in the panes driven by a model, and — once
  someone was finally nudged — went quiet for good. Four separate holes behind
  the one symptom:
  - Automation spoke before the AI could listen. Every tab spent its first
    800ms looking freshly resized, so its startup output was discarded as
    redraw noise and the readiness gate mistook a launching CLI for a settled
    one. The gate now asks the screen itself to hold still, and waits out a CLI
    standing at its own trust prompt.
  - A model bridge cannot be briefed — it is stateless and would speak before a
    topic exists — so its pane was left blank and a participant looked like a
    tab that had failed to start. Its stance and role are written on its screen
    instead (see `shikisha.note`).
  - A model pane reported "done" while its reply was still in flight, because
    only its screen was being watched and nothing moves during an HTTP round
    trip. An opening speaker that starts itself was therefore re-asked forever.
  - A participant that ends its turn without saying anything is asked once
    more; if it still says nothing the run ends with the reason on its screen
    and in the transcript, instead of every seat waiting on a hand-off that
    will never come.
- **A finished line goes to the tab it was meant for.** The topic box floats
  over whichever pane you are looking at, and it sends two things: "look at the
  opening speaker" and "here is a line". The line carried no address, so it was
  handed to whatever pane was in front when it arrived — and nothing promises
  those two land in that order. Typed while watching another AI, the topic
  reached that AI, or vanished without a trace. Lines name their recipient now,
  and how one is delivered (told to a model, typed at a prompt) is decided in
  one place rather than at each edge — which also mends sending to a model pane
  from a phone, which had been typing at a keyboard that does not exist.
- **A dialog no longer vanishes when a selection is dragged out of it.** Select
  text in the new-workspace wizard, overshoot the field, and let go anywhere
  outside — the form closed, taking everything typed into it. A click belongs to
  the nearest ancestor of where the button went down and where it came up, and
  the backdrop covers the whole screen, so a hurried drag to the end of a line
  arrived as "a click on the backdrop". Dialogs close on the press that starts
  outside them now, which is what the vault and the command palette already did.

## [0.3.3] - 2026-08-26

One message bar for the whole app, the target you pick is the one that is
remembered, and a handful of things that were true in one place and quietly not
true in another.

### Upgrading
- **A tab that had "browser-control mode" set keeps its target** — the same
  setting is now the 🎯 aim, and the picker on screen shows it. What changed is
  when it starts: the tab is briefed once you give it a goal, rather than at
  launch. Nothing needs editing.

### Changed
- **Messages are one toast, and it goes away.** The window, the settings screen
  and the transcript view each carried their own message bar with their own
  timing, and the window's — the one the app itself writes to — faded never: it
  waited for a keystroke, so a notice shown at startup could still be sitting
  there an hour later. There is now one toast (`src/toast.rs`) for all of them.
  It fades on its own after a few seconds (longer for a warning, longer again
  for a long message), and a click or tap takes it away at once.

- **A message can be taken with you.** Every toast carries a 📋 button that
  copies its text and then leaves. Only that button touches the clipboard —
  clicking the message itself just dismisses it, so getting a notice out of the
  way never overwrites what you were about to paste.

- **What you aim at is remembered, and there is no second place to set it.** The
  settings screen had a "browser-control mode" chosen per tab, from before the
  🎯 picker existed. Two places said the same thing and the settings one could
  not see the other: it read "off" while a browser was being driven, and it
  offered only browsers although 🎯 can aim at an AI tab too. That card is gone.
  Picking a target on screen IS the setting now — it is written down against
  that tab and it comes back on the next start.

- **An aim no longer takes a tab's automation away.** A tab given a target used
  to be handed the built-in agent at launch *instead of* the Lua written for it,
  silently. The aim now borrows the pane's script while it is attached and hands
  it back when it is let go, so a tab keeps its own automation either way.

- **A tab is briefed when there is work, not at launch.** Being aimed at
  something is not yet doing it: the operator hears about its target when a goal
  is given, so opening a workspace no longer fires a turn at an AI nobody has
  asked for anything.

### Fixed
- **A division stays where you put it.** Showing a tab that is already on screen
  now moves the aim to it, and not one pane changes what it holds. The two panes
  used to trade contents, so an automation handing work back and forth — the AI
  on the left, the browser it drives on the right — made the halves swap sides on
  every turn. Nothing was ever hidden by that, but the arrangement was yours, and
  a view that jumps is harder to read than one that sits still. A tab that is
  nowhere on screen still lands in the pane you are looking at.

- **The pen comes back when you walk to another tab.** Closing the composer over
  a browser tab left no way to open it again: the pen was hidden there on
  purpose — the placed page draws its own, ours would be underneath it — but
  that answer was frozen at the moment of closing, so the next tab had no pen
  either, and no way back into the composer. Where you are is half of what
  decides the pen, and it changes without the bar being touched, so it is
  settled from the state on every update now. One place decides it, for both the
  window and the phone.

- **A message is no longer cut in half by a page beside it.** The toast sat at
  the bottom of the window; with the window divided and a browser in one half,
  half the message was behind it — a page is a window of its own, and no
  z-index puts anything above it. The window now seats its toast over the pane
  in front, which is what the message is about, and when that pane holds a page,
  the page draws the message itself (as it already draws the pen).

- **An operation started from the screen obeys the workspace's referee.** The
  🎯 path handed the built-in commander an empty set of stop conditions, so the
  "Stop conditions" written for that workspace applied when the same browser was
  driven from the settings file and quietly did not when it was driven from the
  picker.

- **A model brain knows it is driving.** Whether a model tab steers a browser
  (its system prompt, and whether its turn reaches the orchestrator) was read
  from the settings file once, at launch. Aimed from the screen it went on
  answering as a plain chat, its fenced Lua arriving mangled by the terminal's
  line wrapping. It now follows what the tab is actually aimed at.

## [0.3.2] - 2026-08-26

A patch for the phone: the control that says it has disconnected a phone now
disconnects it, and the tab a phone is watching is drawn at the size of the
phone.

### Upgrading
- **A phone that was already paired has to open its link once more.** The new
  admission is a session handed out when the pairing link is opened, and a phone
  running from before the update holds none — so it shows its "disconnected"
  screen the first time. Tap **Reconnect** (a fixed token), or scan the QR code
  again (the default), and it is back. Nothing needs to be changed in the
  settings.

### Fixed
- **"Disconnect" now actually disconnects the phone.** Ending a remote session
  from the window used to drop the sockets and nothing else. A second and a half
  later the phone reconnected on its own — so a person who had just cut a phone
  watched it go on watching, and go on driving a browser, from a screen that
  said it had been disconnected. Admission is now a session handed out when the
  pairing link is opened, and the disconnect revokes it: the phone's screen goes
  dark at once, its next request is refused, and its touches reach nothing, even
  on the input socket it still holds open. With a fixed token (which cannot be
  rotated) that phone can pair again by opening the link — the veil offers it as
  a button, and the window's control says so instead of promising otherwise.

- **The tab a phone is watching is sized for the phone, panes or no panes.** The
  pane in front now keeps the size last reported by whoever is looking at it. At
  the window that is the pane's own rectangle, so nothing there changes; a phone
  reports the one screen it has — it is never sent the division — and the tab in
  front is finally drawn to it. Before, the tab being watched was handed the
  window's shape: too wide, so its right-hand side hung off the screen with no
  way to reach it, and too short, leaving a dead band along the bottom.

- **The relayed picture is the size of the pane it sits in, not of the frame
  that arrives.** A canvas left to its own devices keeps the incoming frame's
  pixel size — on a phone, the PC's page at twice the width of the screen. And
  since the phone reports its screen shape from that same box, it reported the
  frame's shape straight back, so the PC never re-shaped the page to suit the
  phone and the black band under the picture could never close.

## [0.3.1] - 2026-08-25

A follow-up to the split panes of 0.3.0: the window is now divided with the
mouse as readily as with the keyboard, everything drawn over a pane knows which
pane it belongs to, and a tab whose command already says how to resume is left
alone.

### Added
- **The tab bar's edge can be taken hold of.** Drag it and the bar follows; drag
  it shut and the window is all terminal. `Ctrl+B s` does the same from the
  keyboard and brings the bar back the width it was, double-click for the width
  it ships with. Every one of those writes the one width in the settings file,
  so the next start opens the way you left it — and the config field that
  claimed to set that width, unread for as long as the window has drawn the bar,
  finally means something.

- **Every pane is captioned, the only one included.** The two divide controls
  (▥ and ▤) live in the caption, so the first division no longer needs the
  keyboard — you could not use the pane captions to divide until you had
  divided. The last pane cannot be closed, so its caption offers no ✕: a control
  that refuses is worse than one that was never there.

- **An empty half invites the tab that will fill it.** A division no longer
  refuses for want of a free tab. "+ Add a tab" opens the settings form on its
  add-a-tab page, and the new tab lands in *that* pane — the one that was
  pressed — with the form closing behind it. Cancel and the pane waits, as it
  was.

- **The settings screen shows the line a tab will really be launched with.**
  Under the command field is the command itself, with the arguments the app adds
  picked out in the accent colour and a sentence saying why they are there. The
  app answers the question rather than imitating it, so the promise and the
  launch cannot drift apart.

### Changed
- **INDEX and the settings form are screens, not panes.** Both are about the app
  rather than about one of the things running in it. They cover the window now,
  and the layout waits underneath, whole, returning the moment a running tab is
  picked. Surface 0 no longer means the board; it means nothing is in this pane
  yet.
- **A blue rule means the focus is here, and nothing else.** Full-strength brand
  colour is for state — the focused pane's underline, a bar that is loading, a
  mode that is armed; structure inside a panel is drawn with the plain line
  colour. The composer's inner seam was reading as the start of another pane.
- **The divider between panes is visible.** A hairline down the middle of the
  9px grab handle: 9px takes the pointer, 1px is what the eye sees, and under
  the hand the hairline gives way to the handle lighting up. Two dark terminals
  side by side used to read as one region.

### Fixed
- **A command that already says how to resume keeps its own word.** A tab
  written as `claude --dangerously-skip-permissions --resume` had our
  `--session-id <uuid>` pushed in beside it, which Claude Code refuses outright
  — the tab died on launch and every restart rebuilt the same dead line. The
  words we look for come from the profile's own resume templates, so a CLI that
  spells it as a subcommand is recognised by the same rule as one that spells it
  as a flag.
- **A page placed in a pane stays inside that pane.** The room held back for the
  composer was written over the focused pane's offset, so a placed browser
  painted down the whole column — over the pane beneath it and over the very pen
  it was making room for.
- **Clicking into a placed page is clicking on its pane.** A browser pane could
  only be entered by its caption, and the pen that summons the composer never
  appeared over one. What the page reports is taking the keyboard, not being
  clicked, so a rally clicking through a form cannot pull the keyboard out from
  under someone typing in another pane.
- **The pen is drawn by the page it has to float over.** No element can be
  stacked above a placed page — it is a window of its own — so the page draws the
  pen itself and nothing is reserved any more. There is no longer a band of
  nothing under every browser.
- **The composer opens at the foot of the pane you summoned it from**, rather
  than at the window's floor — or, with a browser placed down there, nowhere at
  all.
- **The pane you just left keeps showing what was on it**, instead of sitting
  empty until its terminal happened to print something.
- **The focused pane is measured whenever the geometry moves.** The rectangle
  every layer above a pane draws with is in pixels while panes are laid out in
  percentages, so resizing the window left a browser landing in the old
  rectangle until some other pane was focused.

## [0.3.0] - 2026-08-25

### Added
- **An external control API.** A program outside the app can call the same
  commands automations are written with, over a named pipe
  (`\\.\pipe\shikisha-<pid>`, one JSON object per line). The method name is the
  Lua command with the `shikisha.` taken off — there is no second vocabulary,
  and `list` answers with the app's own table of commands, so it cannot fall
  behind what the app can really do. `lua` hands over a whole chunk, for a loop
  or a branch in one round trip.

  Every tab's process is launched knowing `SHIKISHA_PIPE`, its own
  `SHIKISHA_TOKEN`, and `SHIKISHA_TAB` — so an agent in a tab can drive the app
  with no setup, and because the key is the tab's own, what it sends counts
  against the same chain limit as work handed over on screen. The pipe carries
  an access list naming your account alone. The **External control** card in
  the settings screen chooses between `children` (the default), `user`, and
  `off`, and takes effect the moment it is saved — the pipe opens or closes
  without a restart, while the keys already handed to running tabs stay valid
  across the switch.

- **Split panes.** The content area divides into a tree of panes, and each pane
  shows one tab: `Ctrl+B %` beside, `Ctrl+B "` below, arrows or `Ctrl+B o` to
  move between them, `<` `>` to move the divider, `Ctrl+B X` to close the view
  (the tab behind it keeps running). Clicking a pane focuses it; its caption
  carries the tab's name and state dot.

  A pane is sized for what is in it — a terminal is told the rows and columns
  its own pane actually has, not the whole window's, and a browser placed in a
  pane is placed at that pane's rectangle. So an agent can sit beside the
  browser it is driving, or two agents beside each other, and both stay
  correctly laid out.

  A surface is only ever in one pane: picking a tab that is already showing
  elsewhere swaps the two panes rather than running the same terminal at two
  different widths. Undivided, everything looks and behaves exactly as before.

  **The mouse can do all of it too.** A pane's caption carries ▥ and ▤ beside
  its ✕, so a pane can be divided where it stands without knowing a key. The
  divider between panes is draggable — the thing anyone tries first, and until
  now the one thing that answered nothing — and double-clicking it puts the
  halves back to even. A divider is addressed by its place in the tree rather
  than by the panes either side of it, so dragging the boundary of a nested
  layout moves that boundary and not another one elsewhere on the screen. A
  browser placed in a pane is held back from the divider by a few pixels: it is
  a native layer over the page, and flush against the line it would swallow the
  half of the grab handle that overhangs it.

  **Automation can divide the screen too**, in the same words the keys use:
  `split_pane("right")`, `close_pane()`, `focus_pane("left")`,
  `equalize_panes()` — and, since the external API is the same table of
  commands, from outside the app as well. Putting a browser beside the agent
  driving it is `split_pane("right")` then `show("br")`: two commands that each
  do one thing, rather than one that only ever makes the arrangement whoever
  wrote it had in mind. `Ctrl+B =` does the equalizing from the keyboard.

- **A restart no longer throws the conversation away.** `Ctrl+B r` was the only
  way out of a CLI that had died, hung, or updated itself — and it started the
  agent again with nothing, losing everything that had been said. It now carries
  the conversation over, and `Ctrl+B R` is there for when a clean slate is what
  you wanted. Automation and auto-restart follow the same rule, so a tab that
  comes back on its own comes back as itself.

  Which conversation belongs to which tab is not guessed at. Where a CLI accepts
  a session id at launch, this app hands it one, so two agents of the same kind
  in the same folder are told apart with certainty rather than by whichever
  record happens to be newest. Where it does not, the conversation it started is
  read back from the CLI's own records — but only for a tab that could not have
  been any other, since those records name a folder and never a tab. A CLI that
  can report its own conversation as it starts is asked to; the settings screen
  shows what would be written into its config file before writing anything, and
  keeps the previous file beside it.

  When none of that can settle it, the restart says why it started a new
  conversation instead. Coming back holding somebody else's is worse than coming
  back empty. The settings screen's **Carrying conversations** card says, per
  CLI, which of these applies.

- **What was on screen last time comes back.** The division into panes is put
  back as it was, and each tab remembers the conversation it was having — so
  `Ctrl+B r`, on a tab nobody has spoken to yet, picks up where the last run of
  the app left off. No new key and no new gesture: that is what the key already
  meant, now reaching across a restart of the whole app.

  Conversations are **offered, never restored on their own**. Someone who quit
  to be rid of one should not find it waiting for them, and a tab that has been
  used carries its own conversation rather than yesterday's. Before resuming,
  the conversation is checked to be still on this machine — a deleted one gets
  a plain sentence instead of whatever the CLI says when handed an id it has
  never heard of.

  What is **not** restored: anything that was not this app's to keep. A
  terminal's contents, a shell's history, a half-typed command. Restoring the
  photograph of a live thing invites people to trust it.

- **An agent can say what it is doing.** The state dot beside a tab is read off
  its screen, so it can only ever say "busy" or "waiting". Now the thing in the
  tab can say the rest — `shikisha.set_status("build", "running tests 3/5")` and
  `shikisha.set_progress(0.6)` put that under its name in the tab bar, and on
  the phone, which draws the same list. Detection stays for the CLIs that will
  not tell us; this is for the ones that will.

  Entries are keyed, so a build script and the agent it is watching can both
  speak without overwriting each other, and an empty value takes one away —
  finishing needs no second verb. A caller that is not a tab (a script you ran
  yourself) may name the tab it means; anything running in a tab means itself.

- **A CLI that has never heard of this app can speak up too.** The notification
  escapes every terminal understands — `\e]777;notify;Title;Body\a`, `\e]9;…`,
  and the richer `\e]99;…` — are picked up out of the terminal stream and shown
  under that tab's name, with a toast if you are looking somewhere else. Nothing
  to install and no profile to write, which is the point: it works over ssh and
  inside containers, where nothing of ours is present.

- **A browser page can be photographed.** `browser_snapshot` captures the page
  as a PNG through the browser's own devtools — what a person would see, not a
  re-render — so a rally can keep a visual record of what it did, and you can
  glance at where an agent got to without switching to the tab. The pictures
  are saved beside the browser data and shown under Settings → Snapshots, each
  removable. This is the `--snapshot-after` a rally needs.

- **The board says what the app itself costs.** Beside the build stamp, the
  window now shows its own footprint — processor and memory across everything
  it is running: the terminal, the agents it launched, the browser it embeds.
  The weight is stated plainly rather than left for a task manager to reveal,
  the same honest figure the per-agent COST column is built from.

- **A notification can now be caught by automation.** When a program rings the
  terminal — a bell, an OSC notification, even one from a CLI running over ssh
  where nothing of ours is installed — a new `on_notify(tab, text)` hook fires.
  Until now those only became an in-app toast; the hook lets you do what the
  toast cannot — forward it to your phone with `shikisha.notify(...)`, route it
  by which tab it came from, log it — while the toast still shows. Without a
  hook nothing changes.

- **"Find" now searches the present as well as the past.** The same box that
  searches recorded conversations also searches the live output of every open
  tab, so "which of my agents mentioned that error" is one search across all of
  them at once. Matches in an open tab come first — a live one is likelier the
  thing being looked for — and selecting one switches to that tab; matches in a
  past conversation follow, and selecting one reopens it. Only the recent
  stretch of each tab's history is scanned, so it stays quick with several
  agents running.

- **A command palette.** `Ctrl+B :` (or "Command palette" on the board) opens one
  box that finds and runs anything: go to a tab, open settings or the Vault, run
  any of the rebindable actions, fire one of your own quick actions — filtered
  as you type, run on Enter. The action list is the one keys table the rest of
  the app already uses, so the palette shows exactly what the app can do and
  nothing it cannot, and running one is the very keystroke pressing it would
  send — a rebound key and a moved prefix are already accounted for. Works from
  the phone too.

- **Past conversations can be searched and reopened.** The board's menu has
  "Find past work": a search box over every conversation the AI CLIs have
  recorded — claude under `~/.claude/projects`, codex under `~/.codex/sessions`
  — matched by what was actually said in them. Reopening one adds a tab that
  resumes it, in the folder it happened in, the same way a restart carries a
  conversation over. Nothing is indexed ahead of time: the records are read
  when asked, newest first, and the search says so when it stops before the end
  rather than implying the list is the whole of the past. What makes a record
  findable is format-blind — the text is searched as text and the id and folder
  taken from where every one of these tools keeps them — so it survives the
  formats changing between releases. Works from the phone too.

- **The dashboard says what each agent is costing.** The SESSIONS table on the
  board now has a COST column: processor use and memory for each tab, summed
  over the agent and everything it started — because a tab's cost is the dev
  server and the language server three processes down, not the shell we
  launched. With several agents running, "which one is pinning a core or eating
  a gigabyte" was a question that needed a task manager and a hunt through
  processes that all show the same program's name; now it is a column. Read
  from the same process-tree walk the ports come from, on a two-second beat.
  Processor use is a real rate (two readings and the gap between them), so the
  first look shows memory but never a made-up percentage. A tab costing nothing
  — a browser, an idle shell — shows nothing.

- **A saved browser login now includes localStorage, not only cookies.** Many
  modern web apps keep the token that says you are signed in in localStorage,
  which a cookie-only save would miss; `browser_state_save` now captures both
  and `browser_state_load` restores both, read and written in the page's own
  origin through the devtools protocol.

- **A browser login can be saved once and reused.** Sign in on a browser tab,
  and `browser_state_save` keeps that login under a name; a later rally loads it
  with `browser_state_load` instead of signing in from scratch — the real cost
  of a rally is arriving logged out. It saves the login of *our own* browser
  profile, read through the same devtools the browser uses, so httpOnly cookies
  (which is where a login actually lives) come too. It does not reach into
  Chrome or Firefox: current Chrome encrypts its cookies so only Chrome can
  read them, on purpose, and impersonating it to lift them would be fragile and
  the wrong side of a line the browser's authors drew deliberately. Saved
  logins live beside the browser data, never leave the machine, and are listed
  and removable under Settings → Saved logins.

- **Each tab says where it is.** Under its name: the git branch it sits on, the
  pull request that branch is on, and any ports it is listening on —
  `main #12 :3000`. Both are cheap to know and
  expensive to ask for; with six agents running, "which one is serving on 3000"
  otherwise costs six tab switches. The branch is read from the file git keeps
  it in rather than by running git, so a huge repository costs the same as a
  small one and one mid-rebase answers anyway; a worktree reports its own
  branch, which is the case that matters when several agents share a
  repository. The ports are matched against everything the tab started, since
  what listens is almost never the shell — it is the dev server three
  processes down. All of it goes away when it stops being true.

  Pull request numbers use the GitHub sign-in already on the PC — what `gh`
  stored when you logged in, or `GITHUB_TOKEN` if you keep one. Nothing to set
  up and nothing stored by this app; asking someone to paste a token into a
  second place so a terminal can show them a number they can already see on a
  website is not a trade worth offering. Where there is no sign-in there is no
  number, and the settings say so rather than leaving it a silence to guess at.
  An open one shows only `#12` — the word would be on every row and tell nobody
  anything; `merged`, `closed` and `draft` each get one, because each means
  "stop waiting for this".

- **Which key does what can be changed**, and it is changed by naming the
  action rather than the key: you say what you want *split the screen* to be,
  not what `Ctrl+B %` should become. The settings screen lists every action
  with the key it answers to right now. The prefix key moves too, which is the
  first thing anyone arriving from tmux wants. A key can also be given back, if
  you would rather your shell had it. The help screen is built from the same
  table the window dispatches on, so it shows the keys you actually have —
  including the ones you moved — and an action you switched off is not listed
  as though it still worked.

- **The colours can be changed, by the name you already call them.** The list in
  the settings is every scheme this PC already has — the ones Windows Terminal
  is carrying, plus any scheme file dropped into `config/themes`, in the format
  colour schemes are published in — so a theme you already use is picked by its
  own name rather than rebuilt by hand. What ships with the app is the app's
  own colours and nothing else: other people's schemes are other people's, and
  they arrive by being pointed at rather than copied in. The scheme reaches the
  terminal's sixteen colours *and* the window around them, so choosing a light
  one turns the whole app light, settings screen included, and the change lands
  on the window that is open rather than the next one.

- **An overlay is no longer hidden behind a browser tab.** The help, the
  workspace list and the pairing QR are drawn by the page; a browser tab is a
  window of its own living inside ours, and no amount of stacking puts a drawn
  thing over it. Browsers now step aside while something is being shown over
  the screen, and keep their pages while they do.

- **The terminal's font can be changed.** Ctrl+wheel over the terminal makes it
  bigger or smaller — the gesture people already try in a terminal, a browser
  and an editor, so it costs no key and needs no telling. The size is kept in
  the settings, where the font itself can also be named. Changing the size
  re-measures the cell grid, so the program in the tab is told the rows and
  columns it really has rather than being left drawing at the old shape.

- **The history can be searched.** In copy mode (`Ctrl+B [`), `/` opens a line
  to type into and jumps to the match, `n` and `N` walk through the rest. The
  search wraps rather than stopping at the end — copy mode opens at the newest
  line, where a search that only looked one way would answer "not found" about
  something sitting plainly above. The match is put near the middle of the
  screen, so what came before and after it are both visible.

### Fixed
- **Messages no longer hide behind the input bar.** The message line had no
  place in the stacking order, so anything it said while the sub-input bar was
  open was drawn underneath it and seen by nobody.
- **Lua that never returns no longer takes the window with it.** The engine runs
  on the main loop, so a `while true do end` typed into the composer — or sent
  from a phone, which could already be done — froze the app outright, with no
  keystroke and no redraw until it was killed from the task manager. An entry
  into Lua now has an instruction budget and comes back with an explanation
  instead. It counts instructions, not time, so a command that legitimately
  waits half a minute on a page is never mistaken for a runaway.
- **A `config.json` saved by a Windows editor is read again.** Notepad's "UTF-8"
  and PowerShell's `Set-Content -Encoding utf8` both write a byte-order mark;
  the parser rejected the file, loading moved on to the next candidate, and the
  app came up on someone else's settings while the edit appeared to do nothing.

## [0.2.0] - 2026-08-24

### Breaking
- **Handing work to a tab no longer moves the screen.** `send_to_tab` did two
  jobs — pass the work, and pull your eyes along with it — and the second one
  obeyed different rules from `shikisha.show`, which ignored both your setting
  and the quiet moment after you move the view yourself. During a rally, where
  the screen switches several times a round, "don't switch on me" was a promise
  the app did not keep. `show` is now the only thing that moves the view, and it
  asks first. **Automation that relied on the old behaviour needs a
  `shikisha.show(tab)` line before its `send_to_tab`** — the built-in
  orchestrators already have one.
- **The `follow_ball` setting is now `auto_switch`** ("Auto-switch"), because it
  no longer follows a ball: it decides whether automation may switch tabs at all.
  A `follow_ball` left in `config.json` is ignored; the default is on either way.
- **Browser data moved into the folder the config names.** Every page shares one
  cookie jar until you say otherwise, and each profile now gets its own — see
  below. Existing browser logins do not carry over; sign in again once.

### Added
- **A restart beside the emergency stop.** It relaunches the one tab you are
  looking at, rather than every exited tab at once. A tab that has already
  exited (the SSH that dropped) goes on the first press; a live one asks twice,
  because a stray tap next to the stop button must not take a running
  conversation with it. Browser panes are included: a page has no reload that
  can take it back to where it started, and some have no reload at all.
- **A rally digests the page for you.** Every round stages a numbered list of the
  operable elements, so an operator never spends a move asking what is on screen.
  Clicks are anchored to their text rather than to ids that change, waiting for
  the page to settle is automatic, and the whole run can be downloaded as a
  replay macro.
- **The rally can hand a login back to a person.** When a site needs a human —
  sign-in, CAPTCHA — the run notifies you (carrying the phone's URL when remote
  is on), waits up to half an hour, and picks up where it left off.
- **✨ Ask for a shell command in plain words**, and 🔍 an optional one-shot
  survey of the machine so those suggestions know what is installed. The command
  arrives as a draft in the composer; you still press Send.
- **A bookmarkable phone link.** Set a fixed access token and the phone keeps
  working across restarts without re-reading the QR. Cutting the phone off still
  cuts it off.
- **The complete command reference, in both manuals.** Half of what automation
  can call — 55 commands, `shikisha.show` among them — had never been written
  down, and those manuals are what the app hands an AI as the specification when
  it writes automation: a command that is not in them does not exist. Both
  languages now carry the full list, and a test fails if any command, or anything
  on the `tab` table, goes missing from either.
- **`tab.id`** — a hook can finally tell which tab it is on by the automation
  name that survives a rename, rather than by the display name a person edits or
  the number that shifts when tabs are reordered.

### Changed
- **Separate browser profiles are now actually separate.** Each page carried its
  own data folder and none of them were ever used, so "separate profile" and
  "private" were settings that did nothing — a private page came back to a site
  still logged in, and a throwaway one left nothing to throw away. Each gets its
  own store now, all under the one folder the config names, and a closed private
  page is erased the moment the browser lets go of it.
- **The phone shows the sub-input bar on a terminal tab by default**, and the ✏️
  pen is the way back once you close it.
- An attachment is saved beside its own tab even when a browser pane sits between
  them.

### Fixed
- **A browser no longer machine-translates the terminal.** Chrome on a phone read
  the terminal's English output, decided the page was English, and translated it
  — and since every run of cells is a box sized in columns, text of another
  length simply piled up on its neighbours. The page now says which language it
  is and refuses translation outright.
- **Phone: choosing a folder no longer freezes the app.** The button opened a
  file dialog on the PC and held the request until someone dismissed it there.
  Those buttons are left off the phone, and the endpoints behind them answer with
  a refusal rather than a window nobody can see.
- **Phone: the composer stays shut once you shut it.** Tapping the terminal
  summoned it back and erased your ✕ at the same time, so the ✕ meant nothing.
  The composer also stops the phone keyboard correcting what it is handed: a
  corrected password is a wrong password.
- **Phone: the tab bar's + works again.** It sent an intent that becomes a
  keystroke only the window can carry out, so the button did nothing at all. It
  now walks to the settings page and asks for the same thing. The hop that trades
  the URL token for a cookie was also throwing away which screen to open.
- **A broken `config.json` says so, instead of showing an empty screen.** The
  settings page now names the file, quotes the line, marks the character the
  parser stopped at, and holds Save until it's fixed and reloaded — previously
  the parse failure was swallowed, the form came up blank, and pressing Save
  would have written that blankness over the real configuration. A broken
  workspace file is handled the same way, for the same reason.
- **Opening the Quick actions card no longer counts as an edit.** Drawing it
  filled in `lua: false`, which lit up "unsaved" on arrival and wrote that
  default into `config.json` on the next save.
- **Phone: "Edit settings" on INDEX actually opens the settings.** The board was
  forwarding it as a keystroke, which only ever lands in the window, so from a
  phone the entry looked alive and did nothing. It now walks to the phone's own
  reverse-proxied settings page. An entry the window alone can carry out (the
  master password) is shown dimmed instead of silently doing nothing.
- **Phone: the settings screen fits the screen.** The sidebar became a drawer
  behind a ☰, the header keeps only what a thumb needs (where you are, Close,
  Save) with the rest moved into the drawer, and long labels, hints and paths
  wrap instead of running off the edge — the page no longer scrolls sideways at
  any width down to 320px. The desktop layout is unchanged.
- **The terminal survives being resized mid-draw.** Narrowing the window while a
  full-width character sat on the fold could take the whole app down (vt100
  0.16.2).
- **The build stamp follows the commit.** It watched only `.git/HEAD`, whose
  contents never change when you commit, so the label kept naming the previous
  commit — defeating the one thing it exists for.
- A phone access token too short to be a secret now refuses to start rather than
  quietly falling back to a generated one.
- The composer's hint fits on one line on a narrow phone, where it used to wrap
  and have its second line sliced in half.

## [0.1.2] - 2026-08-21

### Added
- **The composer** — the sub-input bar is no longer mobile-only. Summon it on
  the desktop window, attach a file by paste or drag (saved beside the tab, and
  handed over as a path the AI can read), and fire **quick actions** that insert
  canned text or run Lua. A starter set ships localized, and the actions are
  edited in Settings rather than by hand.
- **📼 Record a browser page as Lua** and play it back: clicks are anchored to
  their text, throwaway ids are refused, and the recording runs in the
  background so the input box is never taken hostage.
- **Drive another tab (`operate`)** — aim the active AI at a target tab ad hoc,
  wait for the target to settle, stage its state to a file so the first round
  trip isn't wasted, and hold a brake on runaway chains. What happens when the
  limit is hit is now the user's choice.
- **Browser tabs** get the composer instead of a bespoke bar; Send injects into
  the shown browser, shared with the phone. The address bar searches Google when
  the text isn't a URL.
- **Phone**: open Settings natively over a reverse proxy, fill a portrait
  screen, and pinch to zoom the relay.
- **Settings**: flat card-unit navigation with a shortcut straight into the
  quick actions, and a collapsible General group.
- Docs and site: a demo video and product screenshots on the landing page, and
  `DESIGN.md` is now English-first (Japanese as `DESIGN.ja.md`).

### Changed
- The remote access token is kept out of the phone's URL, off the QR screen, and
  out of the phone card in Settings.

### Fixed
- Remote access now actually releases its port on shutdown, so turning it off
  and back on works.
- `operate` addresses a target browser by its key rather than its display name.
- The composer keeps its panel dropdown open across state pushes, and rebuilds
  the panel on a tab switch so the switcher comes back.
- Settings opens onto the current workspace instead of auto-expanding
  workspace 1.
- A quick action whose Lua won't parse is refused at save time.

## [0.1.1] - 2026-08-19

### Added
- Phone access got much better: remote state is pushed over a WebSocket instead
  of polled, history can be paged back through, the phone sizes the terminal to
  its own screen, and typing goes through the sub-input bar.
- The window can honestly disconnect a remote session (the token is rotated on
  the spot), and the phone shows an overlay when the feed stops.
- Notifications: a Slack/Telegram editor in General settings, plus a per-tab
  "notify on answer" toggle that needs no Lua.
- A "Show flags" button that runs the selected AI CLI's `--help`.

### Fixed
- The terminal reflows on any resize, not just window resizes, and its width is
  no longer shrunk twice by the tab bar.
- Model tabs no longer send an empty key (401) when secrets are encrypted.
- The ~8s black screen after the master password is replaced by a splash.
- File capabilities are confined by the real (symlink-resolved) path, and the
  local HTTP servers are hardened (body limits, privacy headers).

## [0.1.0] - 2026-08-18

The first public release. It is pre-1.0 and evolving quickly. Highlights:

### Added
- Run multiple AI CLIs side by side in one window (Claude Code, Codex CLI,
  Gemini CLI, Aider), plus model-API bridges (DeepSeek, Ollama/Qwen, …).
- Per-tab status read from the screen — working / done / waiting — so it works
  with any CLI rather than one vendor's API.
- Workspaces: swap the whole tab layout per project; export one to a single file.
- Automation in Lua (or described in plain language and written by an AI), with a
  sandbox that has no file or network access by default, plus runaway limits, an
  emergency stop, and per-tab input locks.
- AI-vs-AI discussion and code review: several agents debate or review, a judge
  rules, and the whole exchange is rendered as a chat-style **Result** tab with a
  one-click Markdown download.
- Phone access over the local network (QR pairing), safest over Tailscale.
- Notifications to Slack / Telegram when a job finishes.
- A real terminal underneath: SSH, Docker, WSL, jump hosts, key files, port
  forwarding, session logs, legacy encodings, IME input, and the mouse.
- Interface localization (English base, Japanese complete; more welcome).

[Unreleased]: https://github.com/styleio/ShikishaTerm/compare/v0.32.1...HEAD
[0.32.1]: https://github.com/styleio/ShikishaTerm/compare/v0.32.0...v0.32.1
[0.32.0]: https://github.com/styleio/ShikishaTerm/compare/v0.31.0...v0.32.0
[0.31.0]: https://github.com/styleio/ShikishaTerm/compare/v0.30.1...v0.31.0
[0.30.1]: https://github.com/styleio/ShikishaTerm/compare/v0.30.0...v0.30.1
[0.30.0]: https://github.com/styleio/ShikishaTerm/compare/v0.29.0...v0.30.0
[0.29.0]: https://github.com/styleio/ShikishaTerm/compare/v0.28.1...v0.29.0
[0.28.1]: https://github.com/styleio/ShikishaTerm/compare/v0.28.0...v0.28.1
[0.28.0]: https://github.com/styleio/ShikishaTerm/compare/v0.27.0...v0.28.0
[0.27.0]: https://github.com/styleio/ShikishaTerm/compare/v0.26.0...v0.27.0
[0.26.0]: https://github.com/styleio/ShikishaTerm/compare/v0.25.0...v0.26.0
[0.25.0]: https://github.com/styleio/ShikishaTerm/compare/v0.24.1...v0.25.0
[0.24.1]: https://github.com/styleio/ShikishaTerm/compare/v0.24.0...v0.24.1
[0.24.0]: https://github.com/styleio/ShikishaTerm/compare/v0.23.1...v0.24.0
[0.23.1]: https://github.com/styleio/ShikishaTerm/compare/v0.23.0...v0.23.1
[0.23.0]: https://github.com/styleio/ShikishaTerm/compare/v0.22.1...v0.23.0
[0.22.1]: https://github.com/styleio/ShikishaTerm/compare/v0.22.0...v0.22.1
[0.22.0]: https://github.com/styleio/ShikishaTerm/compare/v0.21.0...v0.22.0
[0.21.0]: https://github.com/styleio/ShikishaTerm/compare/v0.20.0...v0.21.0
[0.20.0]: https://github.com/styleio/ShikishaTerm/compare/v0.19.0...v0.20.0
[0.19.0]: https://github.com/styleio/ShikishaTerm/compare/v0.18.0...v0.19.0
[0.18.0]: https://github.com/styleio/ShikishaTerm/compare/v0.17.0...v0.18.0
[0.17.0]: https://github.com/styleio/ShikishaTerm/compare/v0.16.0...v0.17.0
[0.16.0]: https://github.com/styleio/ShikishaTerm/compare/v0.15.0...v0.16.0
[0.15.0]: https://github.com/styleio/ShikishaTerm/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/styleio/ShikishaTerm/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/styleio/ShikishaTerm/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/styleio/ShikishaTerm/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/styleio/ShikishaTerm/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/styleio/ShikishaTerm/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/styleio/ShikishaTerm/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/styleio/ShikishaTerm/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/styleio/ShikishaTerm/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/styleio/ShikishaTerm/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/styleio/ShikishaTerm/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/styleio/ShikishaTerm/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/styleio/ShikishaTerm/compare/v0.3.7...v0.4.0
[0.3.7]: https://github.com/styleio/ShikishaTerm/compare/v0.3.6...v0.3.7
[0.3.6]: https://github.com/styleio/ShikishaTerm/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/styleio/ShikishaTerm/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/styleio/ShikishaTerm/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/styleio/ShikishaTerm/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/styleio/ShikishaTerm/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/styleio/ShikishaTerm/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/styleio/ShikishaTerm/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/styleio/ShikishaTerm/compare/v0.1.2...v0.2.0
[0.1.2]: https://github.com/styleio/ShikishaTerm/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/styleio/ShikishaTerm/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/styleio/ShikishaTerm/releases/tag/v0.1.0

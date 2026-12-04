# Obsession

A fast, native markdown notes app for game and animation production, written
in Rust.

Your notes stay plain `.md` files in a folder (a *vault*), readable in
Obsidian, VS Code, GitHub and git. On top of them, any folder can have a
**node graph**: notes are cards, and the wires between them can carry small
Blueprint-style **functions** that read and change those notes. A shot's
status can follow its animation, a task can wait for another, and you can
see every rule because it's drawn on a wire, not hidden in a database.

- **Plain markdown first.** Nothing important lives outside your files.
- **Never breaks a file.** The app rewrites only the characters it means to
  change; anything it doesn't understand stays byte for byte.
- **Works beside Obsidian.** Links resolve exactly the way Obsidian resolves
  them, and edits made in other apps (or by a `git pull`) show up at once.
- **Light.** One native binary, GPU-drawn with [iced](https://iced.rs), about
  90 MB of memory, and no CPU at all while you're not doing anything.

![A note in Live view: properties, a picture, tasks with custom statuses and crew mentions, the file tree and backlinks](docs/images/live.png)

> Windows 10 and 11 for now. iced runs on macOS and Linux too, but those
> builds aren't done yet.

## Contents

- [Features](#features)
- [Getting started](#getting-started)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Guide](#guide)
- [What the app keeps on disk](#what-the-app-keeps-on-disk)
- [Development](#development)
- [More docs](#more-docs)
- [License](#license)

## Features

- **Four views of a note:** Live (formatted, the line you click turns raw,
  like Obsidian's Live Preview), Source, Split (source with a live preview
  scrolled level) and Reading.
- **Tabs, splits and windows:** tabs with history; drag a tab to split the
  page any way you like, or out of the window to give it a window of its own.
  The layout comes back when you reopen the vault.
- **Tasks with your own statuses:** click a task to move it on, right-click
  to pick a status; teams define their own status format.
- **Obsidian-style links:** `[[note]]`, headings, block ids, aliases,
  backlinks, unlinked mentions, ⚠ for ambiguous links. Renaming or moving a
  note fixes every link to it.
- **Node graphs** (`_nodes.md`) with cards, wires and **functions** you build
  from nodes in a Blueprint-style editor. Functions run whenever a note they
  read changes, with a log and undo.
- **Crew:** one card per person, `@name` mentions, a hand of crew cards in
  the graph you drag onto tasks, and badges for anyone overloaded.
- **Pictures** in notes and crew portraits.
- **Vault-wide search**, a quick switcher, bookmarks, tags and a vault
  switcher.

## Getting started

You need [Rust](https://rustup.rs) (stable, edition 2024) and a GPU with
DirectX 12.

```bash
git clone https://github.com/adamvirtualspace-lab/Obsession.git
cd Obsession
cargo run --release
```

The first launch shows a start page: **Open folder…** and pick any folder of
markdown notes (an Obsidian vault works as is). To open a vault directly:

```bash
cargo run --release -- "C:\path\to\vault"
```

The built app is `target\release\obsession.exe`; copy it anywhere. It
reopens the last vault on its next start.

## Keyboard shortcuts

| Shortcut | Does |
|---|---|
| Ctrl+O | Open a vault folder |
| Ctrl+N | New note (starts in the open note's folder; `/` makes subfolders) |
| Ctrl+P | Quick switcher |
| Ctrl+Shift+F | Search every note |
| Ctrl+T / Ctrl+W | New tab / close tab (middle-click a tab closes it too) |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Alt+← / Alt+→ | Back / forward in the tab's history (or the mouse's back and forward buttons) |
| Ctrl+click | Open a link, a note in the file tree or a switcher result in a new tab |
| Ctrl+E | Cycle Live / Source / Split / Reading |
| Ctrl+S | Save now (autosave runs 1 s after you stop typing) |
| Ctrl+Z / Ctrl+Y | Undo / redo (Ctrl+Shift+Z also redoes) |
| F2 | Rename or move the open note (links to it are updated) |
| Esc | Close a popup, or stop editing a line in Live |

Every toolbar and sidebar icon names itself and its shortcut in a tooltip.

## Guide

### The window

- **Icon rail** (left edge): the file tree, search, backlinks, the graph, the
  crew, runs and, at the bottom, settings.
- **Toolbar** (top): the panel toggle, open folder, search, new note and
  settings; the open note as `folder › name`; the views (**Live / Source /
  Split / Reading**); then graph (in a graph note), runs and backlinks. A
  blue icon is a panel that's showing.

### Views

- **Live** (the default) shows the note formatted and turns the line you click
  into raw markdown. Arrow keys move between lines, Enter continues lists,
  Backspace at the start of a line joins it to the one above, Esc stops
  editing. Drag across lines to select them: when you let go, those lines turn
  raw with the text selected, so Ctrl+C, Ctrl+X, typing and Delete work. A
  code block, table or the frontmatter is edited as a whole.
- **Source** is the raw markdown, for big edits and selecting across many
  lines.
- **Split** is Source with a read-only Live view beside it that follows your
  typing. The two scroll together.
- **Reading** is Live with editing off: links and status chips still click,
  nothing else does.

All views centre the text in the same column. Each pane has its own view.

### Tabs, splits and windows

- A click opens a note in the current *preview* tab (its title in italics)
  until you edit it; Ctrl+click opens a new tab. Each tab has its own back and
  forward history. A graph or a function editor is a tab like a note.
- **Split:** drag a tab by its title. Over another pane's middle it joins that
  pane's tabs; near an edge it splits that pane there; on a tab strip it
  reorders. The place it would land is shaded while you drag. Splits nest any
  way you like, and every divider drags to resize. A pane closes when its
  last tab leaves.
- **Windows:** drag a tab out and let go outside every window to open it in
  a window of its own, which can hold its own splits and tabs. Drag tabs
  between windows in either direction. A tab's right-click menu has **Open in
  new window**, **Split right**, **Split down** and **Close**.
- A window of its own closes when its last tab leaves; its × closes its tabs
  (saving first). Closing the main window saves everything and quits.
- Tabs, splits and windows (with their places on screen) come back when you
  reopen the vault.

![Three panes: a note on the left, a graph and a shot note stacked on the right](docs/images/splits.png)

<img src="docs/images/window.png" width="450" alt="A tab dragged out into a window of its own, with just a header over its note">

### Sidebar and file tree

- **Vault menu:** the vault's name with its coloured initial at the
  sidebar's top. It lists the other vaults to switch to, *Rename vault…*
  (only the name shown; the folder keeps its own), *Close current vault*,
  *Add local vault…* and *Manage vaults…*.
- Under it: search (Ctrl+P), new note, new folder, sort (by name or newest
  first), keep the open note in view, and collapse all.
- **File tree:** folders show how many notes they hold. Drag a note or folder
  onto a folder to move it (onto the vault's name: to the root); links to it
  are updated. Right-click for rename, new note or folder here, bookmark,
  reveal in Explorer and delete (asked first; it goes to the Recycle Bin).
- **Bookmarks** and **Tags** (every `#tag` with its count; a click searches
  for it) fold open under the tree.
- Drag the sidebar's edge to resize it. Its width, sort and open sections are
  remembered on this computer.

### Search

Ctrl+Shift+F finds every line that has all the words you type, in every note,
ignoring case and accents (`équipe` finds `ÉQUIPE`). Up and Down move through
the matches, Enter or a click opens the note at that line. The first search
reads every note once (about a second for 10,000 notes); after that it's
instant and kept up to date.

![Vault search for "lantern": 14 lines in 6 notes, each match highlighted](docs/images/search.png)

### Links

Links resolve as in Obsidian: `[[sh040]]` finds the note by name wherever it
is, `[[anim/sh040]]` narrows it by folder, `./` and `../` are relative, and
`#Heading`, `#^block` and `|alias` work.

- **Blue:** the link is fine.
- **Dim:** the note doesn't exist yet. Clicking creates it.
- **Amber:** the link is ambiguous (several notes share the name; the click
  opens the one Obsidian would and says so), or its `#heading` or `^block`
  isn't there.

The **Backlinks** panel lists every line that links to the open note; under
them, **Find unlinked mentions** lists lines that name the note without
linking to it. Renaming a note or folder rewrites every link that no longer
leads where it did, keeping headings, aliases and embeds, in the shortest form
that stays unique. Links to other files (`[[ref.pdf]]`) open in the app
Windows uses for them.

### Tasks

Click a task's status (in any view) to move it to the next status; right-click
it to pick any status. With the default `[ ]` / `[x]`, a click checks and
unchecks; with a status format of your own, the last status stays put, so
nothing gets un-finished by accident.

Status formats come from `statuses:` in the note's frontmatter, then
`_settings.md` at the vault root (edited in **Settings → Status format**),
then the default. See [Syntax.md](Syntax.md), sections 1–3.

### Pictures

`![[shot.png]]`, `![[shot.png|300]]` (300 pixels wide) and
`![alt](refs/shot.png)` show the picture in Live, Split and Reading, found
from any folder like a link, fitted to the text column and turned the way the
camera's EXIF says. PNG, JPEG, GIF (first frame), WebP and BMP. A picture
that isn't in the vault shows a ⚠ box. At most 64 MB of pictures are kept in
memory.

### Graphs

Any note named `…_nodes.md` (`_nodes.md`, `lighting_nodes.md`; several per
folder are fine) opens as a graph; the **Graph** button switches between the
graph and its text.

![A shot graph: animation and rain feed lighting, lighting feeds comp through Wait For Done wires, with the crew's cards along the bottom](docs/images/graph.png)

- Each node is a card with the note's name, folder, tasks and progress. It's
  amber when several notes share the name, and dashed when the note doesn't
  exist yet.
- Drag the background (or hold the middle button) to pan, scroll to zoom,
  drag a card to move it, double-click a card to open its note. Each graph
  opens where you left it.
- Drag from the dot on a card's right edge to another card to add a wire.
  Select a card or wire and press Delete to remove it from the graph (the note
  itself stays). Deleting a link wire asks first, then turns the links back
  into plain words.
- `[[links]]` between cards show as fainter wires. A wire to a task or a
  heading ends at that row on the card.
- The bar in the graph's top-left corner: **Add a node**, **Add a function
  node**, **Crew**, **Link wires**, and **Run out-of-date functions** when
  there are any.

Everything is written back into `_nodes.md` as markdown
([Syntax.md](Syntax.md), section 7), and Ctrl+Z undoes it.

### Functions

Hover a wire and click its **ƒ** to put a function on it: pick one (the first
time, the app creates `_funct.md` with *Wait For Done* and *Copy Status*) or
type a name to create one. A wire turns solid once its function checks out,
and stays dashed with ⚠ and the reason when it doesn't.

Clicking a wire's ƒ (or double-clicking a `fn` card) opens the **function
editor**, Blueprint style:

- Drag from a pin on one node to a pin on another to connect them (pins of
  the wrong type refuse); drag a connection off a pin to remove it.
- **+ Node** (or double-click the canvas) adds a node from the library.
- Click a node to set its values in the panel; hover a pin to see its live
  value, read from the real notes the wire connects.
- **+ Function** adds a function with several inputs or outputs as a node.
- Click the function's name at the top of the panel to rename it: every wire,
  card and pin that uses it follows.

![The function editor: Wait For Done's nodes wired together, and the panel with the wire's values and a live value read from the notes](docs/images/function.png)

Every edit undoes with Ctrl+Z. The full node library is in
[Syntax.md](Syntax.md), section 8.

### Runs

A function runs when a note it reads changes, whether you edit it here or in
another app. If its changes touch a note another function reads, that one
runs too (each line changes at most once per run). Runs happen at most once a
second, and every changed note is saved once.

Opening a vault never changes anything: functions that would change something
show **⚠ out of date** on their wire, and the amber ▶ in the graph's bar runs
them. **Runs** (the clock with an arrow; a blue dot while functions run) opens
the log: every run with the lines it changed, notes changed in other apps, and
**Undo** for the newest run.

### Crew

- One note per person (or bot) in the crew folder: `_crew/ika.md` with
  `name`, `role` and `color` in its frontmatter, or one folder per person
  (`Members/Adam/Adam.md`). **Settings** picks the crew folder for the whole
  team. `portrait: ika.png` gives a card a face.
- Type `@` in a note for suggestions. A click on `@ika` opens Ika's card; an
  `@name` without a card shows in amber, and clicking it creates the card.
- In a graph, the crew is a hand of cards along the bottom. Hover a card to
  light up the nodes and tasks that mention them; drag it onto a task to add
  their `@name`.
- **OVERLOADED** and **POWERHOUSE** badges mark someone with 2× or 1.5× the
  open tasks of the rest of the crew.

See [Syntax.md](Syntax.md), section 4.

### Settings

The cog: the crew folder and status formats (saved in `_settings.md`, shared
with the team), and **compact layout** for this computer only.

## What the app keeps on disk

| Where | What | Shared through git? |
|---|---|---|
| Your notes | Only the lines you or a function changed | Yes |
| `_settings.md`, `_funct.md`, `…_nodes.md` | Team settings, saved functions, graphs, all markdown | Yes |
| `.obsessed/` at the vault root | Undo log, tabs and windows, bookmarks, caches | No (it has its own `.gitignore`) |
| `%APPDATA%\Obsession\` | The last vault, the list of vaults (`vaults.txt`), this computer's preferences (`prefs.txt`: compact layout, the sidebar) | No |

Deleting `.obsessed/` is safe: you only lose undo history, bookmarks and the
layout.

## Development

| Package | What |
|---|---|
| `core` (`obsession-core`) | Everything that isn't UI: parsing, links, graphs, functions, runs. `cargo test -p obsession-core` |
| `app` (`obsession`) | The iced app |
| `bench` (`obsession-bench`) | Test-vault generator and timings |

Generate a big test vault and time it:

```bash
cargo run --release -p obsession-bench -- gen C:\temp\big-vault 10000
```

```bash
cargo run --release -p obsession-bench -- scan C:\temp\big-vault
```

```bash
cargo run --release -p obsession-bench -- read C:\temp\big-vault
```

For memory and frame checks, `cargo build -p obsession --profile measure`
builds a release-speed binary that keeps the debug-only hooks in
`app/src/dev.rs` (open a note, set the view, drag tabs, take a screenshot,
quit), driven by `OBSESSION_DEV_*` environment variables. Results are in
[PLAN.md](PLAN.md#performance).

## More docs

- [Syntax.md](Syntax.md): everything the app reads and writes in your notes.
- [PLAN.md](PLAN.md): how the app is built, milestones and performance
  budgets.
- [CODEMAP.md](CODEMAP.md): every source file, its main types and functions,
  and how they connect.

## License

[Apache 2.0](LICENSE).

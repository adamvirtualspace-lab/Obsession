# Code map

A one-page guide to the code: what each file holds, its main types and
functions, and how a click, a save or a graph change travels through them.
Read this first; open only the files a change needs.

- **What the app does and how files look:** [README.md](README.md),
  [Syntax.md](Syntax.md).
- **Why it's built this way, measurements, milestones:** [PLAN.md](PLAN.md).
  What comes next (milestones 9 and 10) is in its "Next" section.
- **Keep this file current:** when a file, a main type or a flow changes,
  update its line here in the same commit.

Line counts are approximate (November 2026).

## Packages

| Package | Folder | What |
|---|---|---|
| `obsession-core` | `core/` | Everything that isn't UI. No iced. Fully unit-tested (`cargo test -p obsession-core`). |
| `obsession` | `app/` | The iced 0.14 app (wgpu, canvas). |
| `obsession-bench` | `bench/` | Test vault generator and timings (`obsession-bench gen <dir> <count>`; `graphs <dir> <wires>` adds function graphs; `runs` and `search` time the function index, the out-of-date check and search, with a counting allocator for search's memory). `bench/scripts/`: `idle-threads.ps1` (each thread's CPU cycles over a window: idle should show none) and `ui-load.ps1` (the UI thread's load every 100 ms during a burst). |

Build and run: `cargo run --release`. Measure: `cargo build -p obsession
--profile measure` (release speed, debug hooks kept). Cargo's home and target
live in `C:\dev\cargo` and `C:\dev\target`.

## core/src

| File | Lines | Holds |
|---|---|---|
| `lib.rs` | 30 | Module list. |
| `vault.rs` | 663 | `Vault` (flat sorted `Vec<Entry>`; `scan`, `note(rel)`, `path(rel)`, `notes()`; attachments apart in `files` with their own lookups, `with_files`), Obsidian link resolution `resolve` / `resolve_from` (steps shared by notes and attachments in `find`) → `Resolved::{One, Ambiguous, NotFound, Attachment(Option<rel>)}` (`.entry()`), `attachment(target, from)`, `is_attachment`, `note_rel_from_input`, `folder_rel_from_input`, `create_note`. `modified(index)` (each note's modified time from the scan, for sorting newest first). Moves: `moved(rel, from, to)` (where a path is after a note or folder moves), `folder`, `notes_in`, `files_in`, `count_files_named`. |
| `store.rs` | 629 | `Store`: one RAM copy per file. `get(rel)` reads once, `pin`/`unpin`, `set(rel, text)` (only for files already loaded), `take_save(rel)` → `SaveJob` (`run()` off-thread) → `finish_save`. `check_outside(rel)` → `Outside::{Same, Changed, Conflict, Deleted, NotLoaded}` (own writes recognised by hash). `rename(old, new)` after a move keeps text and pins. Notes read on another thread: `load(root, rel)` → `Loaded` → `insert` (never over what it holds); `loaded()`, `unpin_all`. `Stats` for the status bar. |
| `write.rs` | 75 | `atomic_write`: temp file, then swap; retries locked files. |
| `doc.rs` | 150 | `Doc`: a note as lines, each with its own ending; byte-exact round trip. |
| `history.rs` | 316 | `History`: undo/redo snapshots, grouped, capped at 8 MB. `Elsewhere` + `Step { files: Vec<Change>, open, what, joined }` + `fingerprint`: undo for changes made from the open note's view to other notes (one step can hold several files), taken only while the open note's text matches its fingerprint from then; capped at 500 steps and 8 MB (`Step::bytes`). A `joined` step goes with the open note's own edit in one press (`undo_joined` after its undo; redone just before its redo). |
| `syntax.rs` | 380 | Line tokenizer for highlighting: `scan_line(LineState, line)`, `LineState::{Start, Normal, Frontmatter, Fence, Comment}`, `can_hold_task`. Used by everything that must skip code and frontmatter. |
| `status.rs` | 558 | Tasks and status formats: `task_box(line)`, `tasks(text)` → `(line, byte of [, char)`, `Format` (`builtin`, `index_of`, `get`, `next`, `click(ch, source)` (what a click does: the built-in format toggles), `is_finished`), `from_frontmatter`, `resolve(note, team)`, `set_statuses(text, statuses)` + `entry_text` (the Settings page writes `statuses:`). |
| `live.rs` | 1023 | Live Preview model: `blocks(lines)`, `line(raw, format)` → drawn `Line` of `Seg`s (and `pictures`: `Picture { seg, target, width }`, `is_picture`) with raw-byte mapping, `table_cells`, `trailing_block_id`. |
| `links.rs` | 1361 | `links(text)`, `outline(text)` (headings, `^ids`), `LinkIndex` (outgoing links and task `@mentions` per note; `build`, `build_cached` + `to_cache` + `save_cache` (`.obsessed/cache/links.txt`), `stamp`, `update`, `remove`, `targets`, `backlinks`, `mention_counts`), `linking_names`, `has_links`, `rename`), `link_states`, `tags(text)` + `LinkIndex::tag_counts` (`#tags` in body and frontmatter, cached as `T` lines; `CACHE_HEADER` version 2), `rewrite_moved` (fixes links after a note or folder moves, checked against the vault before and after; `relative_path`), `unlinked_mentions(text, lower, name)`, `remove_links(text, pick)` + `link_words` (unlinking keeps the words), `task_at(text, sub, task_lines)` (which task a `#^block` / `#heading` link points at, for wires that end at a row). |
| `preview.rs` | 430 | Obsidian → plain markdown (unused by the app now; kept for export). |
| `fuzzy.rs` | 70 | `score(query, candidate)` for the quick switcher. |
| `search.rs` | 380 | Vault search: `SearchIndex::build(root, notes)`, `update`, `remove`, `rename`, `query(words, limit)` → `Results { hits: Vec<Hit { rel, line, text, ranges }>, total, notes }`; `unlinked(rel, limit)` (a note's unlinked mentions). Each note keeps a folded copy: `fold` (case beyond ASCII, same byte offsets). |
| `nodes.rs` | 727 | Graph files (any `…_nodes.md`, `is_graph(rel)`): `parse(text)` → `Graph { nodes, wires, layout }`, `Node`/`NodeKind::{File, Function}`, `Wire { from, to, function, line }`, `End::{Note{target, sub}, Pin{function, pin}}`. Edits: `set_layout`, `add_item`, `remove_lines`, `add_block`, `set_wire_function`, `section_lines`, `rename_function(text, old, new)` (`- fn Old`, wire calls, `Old.pin` ends, the layout line; `pin_function`). |
| `func/mod.rs` | 727 | Function text format: `parse`, `blocks(text)` / `local_blocks(graph)` → `Block { open, close, function }`, `Function { name, entry (the inputs node's `@x,y` on the `fn` line), inputs, outputs, params, steps, errors }`, `split_pos`, `Step { id, op, args, pos, line }`, `Value::{Ref, Lit}`, `Literal`, `parse_call`, `parse_value`, `write_step`. `Library { local, saved }` (`find`, `all`), `SAVED` = `_funct.md`, `SAVED_DEFAULT`. |
| `func/types.rs` | 140 | `Type` (File, Section, Task, Text, Number, Bool, TextList, TaskList) and `Want` (what an argument accepts; `accepts`, `describe`). |
| `func/library.rs` | 210 | `NODES`: every node (`Spec { name, category, inputs, output, help }`), `find(name)`. Add a node here *and* in `eval.rs`'s `apply`. |
| `func/check.rs` | 380 | `check(f)` → `Checked { types, bound, order, problems }` (`ok()`, `first_problem`, `source(name)`), `bind(spec, args)`, `check_call` (a wire's param values), `port_end`. |
| `func/eval.rs` | 820 | `eval(f, checked, binds, params, team)` → `Run { values, patches }`. `Bind { rel, text, sub }` per port, `Val`, `Patch { port, rel, line, old, new }`, `apply_patches`, `section_range`, `Val::show` (hover text). |
| `runner.rs` | 560 | `Index::build(vault, graphs, saved)` → `jobs: Vec<Job>` (`Job { graph, line, function, checked, params, ports }`), `affected(changed)`, `files()`, `reads(rel)`, `find(graph, line)`. `run(index, files, start, team)` → `Outcome { texts, changes, ran, blocked, warnings }` (chains, loop guard), `pending` (out of date), `apply` / `revert` (`Change { rel, line, old, new, by }`), `params_from`, `end_kind`. |
| `crew.rs` | 510 | `Member { key, rel, name, role, portrait, color, skills, bot, exists }`, `card(rel, text)`, `is_card(rel, folder)`, `seats(folder, entries)` (notes and people's folders), `new_card_rel`, `key_of`, `folder_setting` / `frontmatter_value` / `set_frontmatter` (`crew:` in `_settings.md`), `template`, `mentions(line)`, `task_mentions(text)`, `add_mention(line, name)`, `badges(counts)` → `Badge::{Overloaded, Powerhouse}`, `initials`. |
| `log.rs` | 250 | `.obsessed/log/`: `Record { id, time, kind: Kind::{Run, Outside}, summary, changes, undone }`, `append` (keeps 500), `load`, `mark_undone`, `ensure` (folder + `.gitignore`). |
| `bookmarks.rs` | 179 | `.obsessed/bookmarks.txt`: `Bookmarks` (`parse`, `to_text`, `toggle`, `remove`, `contains`, `rename` (follows moves), `load`, `save` only if dirty). |
| `vaults.rs` | 223 | The recent vault list: `VaultList` (`parse`, `to_text`, `opened`, `rename`, `remove`, `find`, `MAX`), `Known { path, name }` (`shown_name`, `initial`, `color` (FNV of the folder, `COLORS`)). |
| `workspace.rs` | 586 | `.obsessed/workspace.txt`: `Layout { root: Tree, windows: Vec<WindowEntry { position, size, root }>, focus }`, `Tree::{Pane(PaneEntry { tabs: Vec<TabEntry { rel, back, forward, preview }>, front, mode }), Split { side_by_side, ratio, a, b }}` written split-first, each other window after a `window x y w h` line (`parse`, `to_text`, `panes` (all windows, what `focus` counts), `retain_existing`, `load`, `save` (only if the text changes)). A file without `pane` lines is one pane (its `focus` counted tabs); a tree that doesn't close up becomes one pane; a window without tabs is dropped; unknown lines are skipped. |
| `views.rs` | 263 | `.obsessed/views.txt`: `Views` (`parse`, `to_text`, `get`, `set` (marks dirty only on a real change), `prune`, `rename`, `move_view` (a renamed function's view), `load`, `save` (only if dirty)), `View { x, y, zoom }` (the graph point in the middle of the canvas), `graph_key(rel)`, `function_key(file, name)`. |
| `func/edit.rs` | 507 | Editor changes as one-line edits: `set_pos`, `set_arg`, `args_for`, `add_step`, `remove_step`, `add_header`, `remove_line`, `fresh_id`, `wire_call`, `rename(text, block, new, heading)` (the `fn` line, and the `## Name` heading in `_funct.md`), `rename_step` + `check_step_rename` (a step's id and the inputs that read it), `set_entry_pos` (the inputs node's place). |

## app/src

| File | Lines | Holds |
|---|---|---|
| `main.rs` | 5711 | `App` (state), `Message`, `Workspace { vault: Arc<Vault>, store, tree, tabs, team, links, … }`. `update` → `handle`; `view`, `view_toolbar` (the same for notes and graphs, after ZenNotes: `icons::tool_icon` buttons, the open note as a breadcrumb, the views as `icons::segments` of words), `view_graph_bar` (the graph's own icon tools, an `opaque` bar over the canvas), `view_status`; `subscription` (keys, window); `shortcut_from_event` → `Shortcut` (Escape always arrives, even from a focused text box; Tab only when no widget used it). `view` always returns a `stack!` (one layer when no popup is open) and the page is always a `stack!` too, so widgets keep their focus and scroll when a popup or the `@name` suggestions appear. See the flows below for which methods do what. `view_body` (one pane's page: graph / function editor, or the note in a mode) and `view_completion` serve every pane. `behind_live` / `behind_scroll` / `mirror_behind`: scrolling another pane's page without moving the focus. An `iced::daemon`: `boot` opens the main window (`App::main_window`); `view(id)` / `title(id)` per window (a window of its own: `view_window`; popups only in the window with the focused pane); `App::geometry` (each window's corner and size, from `Message::Window` / `Placed`); `CloseRequested` of the main window saves and exits, of another closes it (`close_window`). |
| `note.rs` | 1263 | `Note`: the open note in a `Mode` (Live, Source, Split, Reading), its format, history and autosave `Timer`s. `text()`, `apply_text(text)` (undoable replace; returns timers), `perform`, `jump_to`, `set_mode` (a new `Live` or Split mirror gets the note's link states, so unknown `@names` stay amber). `@` autocomplete: `mention_prefix`, `set_completing`, `complete_mention`; the Source editor sends `SourceEvent::{Action, Complete}`. Selecting in the Live view on screen (the note's or Split's mirror): `live_dragging` (the app then subscribes to the pointer), `selection_text` (Reading's Ctrl+C, `Shortcut::Copy`), `clear_selection` (Escape); `LiveOutcome::edge_step` asks for the next `live::Message::EdgeScroll`. |
| `live.rs` | 1895 | Live Preview widget state: drawn blocks plus the active block's small editor; caret, selection by dragging, keys (`goal`: the column Up/Down aim for). Selecting: `press` → `drag_to` / `drag_head` → `release` (editable: `select` opens the covered blocks; read-only: `kept`, `selection_text`, `clear_selection`); at the page's edges `pointer` → `edge_scroll` (`EDGE`, `EDGE_STEP`). Heights: measured (`heights`) or estimated (`estimates`, `estimate` → `wrapped_rows` with `advance`, at `text_column`; table rows measured by their tallest cell), cleared on a width change in `scrolled`. Pictures: `picture_column` (a `PictureColumn` under the line, or alone for a line of only pictures), `picture_heights` in `line_height`, `pictures_near` (what `view` builds), `Message::PicturesShown`. |
| `pictures.rs` | 575 | Pictures in notes: `Pictures` (decoded by `Key { rel, width }`, 64 MB `BUDGET`, `want` / `loaded` / `trim` / `forget`, the open note's targets, `decode_width`, scale factor), `decode` (off-thread, two at a time, EXIF, shrunk to the width drawn), `PictureColumn` widget. |
| `live_text.rs` | 447 | One drawn line widget that reports which byte a press hit; `measure` (its height into a cell) or `measure_tallest` (a table row's cells share one). A hovered link is underlined; a hovered status chip (`quiet(chips, ground)`, from `live::chips`) grows by `POP` instead, drawn over its own symbol so nothing moves. |
| `highlight.rs` | 224 | iced highlighter over `core::syntax`; status and link colours; `@names` with no crew card in amber (`Mark::UnknownMention`). `LinkStates::with` (updates). |
| `source_scroll.rs` | 230 | Tracks the Source editor's scroll for Split mode. |
| `right_click.rs` | 235 | Wrapper reporting where a right-click landed. |
| `status_menu.rs` | 85 | Right-click status menu. |
| `sidebar.rs` | 1095 | The sidebar (`Tree`), after ZenNotes': header (vault's coloured initial + name + ⌄ open the vault menu and are the drop target for the root; + new note; panel button hides it), search row (`Search` → quick switcher, new note, new folder, sort by name / newest, locate = keep the open note in view (`auto_reveal`), collapse all), the file tree as a virtual list (`row_h`; file/folder icons, indent guides, chevrons on hover or open, note counts per folder, the open note filled and outlined (`row_style`), kept in view by `follow` / `show`), then BOOKMARKS and TAGS sections (tag chips, `set_tags` from `LinkIndex::tag_counts`, only while open). Rows: `Press` → `Enter` (drag) → `Released` (from a subscription while `holding`): a click opens or toggles, a drop returns `Action::Move`. Right-click → `Menu` (rename, new note/folder here, bookmark, reveal in Explorer, delete with a question) drawn by `overlay`. `update` returns an `Action` for the app. `initial_badge`, `tip`. Edge drag / `ToggleSidebar` as before (in `main.rs`). |
| `side_panel.rs` | 390 | `impl App` glue for the sidebar: `sidebar_message` (does each `Action`: open, `rename`/`rename_folder` for drops, forms, `delete_path` via `trash`, `FindTag`, crew), `create_folder`, `follow_open_note` (called from `update`), `vault_switcher_message`, `close_vault`, `view_recent_vaults` (the start page's list), `view_rail` (the icon rail: files, search, backlinks, graph, crew, runs, settings; `RAIL_WIDTH`). The left button's release always arrives as `Message::LeftUp` (main.rs), handed to the tree (`Released`), its edge (`SidebarRelease`) and Live Preview (`MouseUp`), so a quick click can't be lost. |
| `vault_switcher.rs` | 311 | `VaultSwitcher`, the vault menu (ZenNotes'): the open vault ("Current"; `Rename(true)` renames it in place, `rename_id`), the other vaults (`settings::vaults()`), Rename vault…, Close current vault, Add local vault…, Manage vaults (rename shown names, remove from list) → `Outcome::{Open, PickFolder, Renamed{close}, CloseVault, Close}`. |
| `trash.rs` | 58 | `delete(path)` to the Recycle Bin (`SHFileOperationW`, undo allowed), `reveal(path)` in Explorer. |
| `tabs.rs` | 453 | `Tabs { list: Vec<Tab>, focused, hovered }`: every pane's tabs (in every window) in one list (strip order within each pane); `focused` = the focused pane's front tab. `Tab { id: TabId, pane, note, back, forward, preview, show_graph, editor, elsewhere, graph }` (the last four: the focused front tab's live in `App`/`Workspace`; stashed on the tab while it's behind, or in front of another pane (`graph` only then)). `next_id` (one counter for all panes), `note()` / `note_mut()` = the open note, `note_by_id` (timers), `notes_on(rel)`, `add(pane)`, `in_pane`, `move_to(id, pane, before)`, `remove`, `neighbour` / `cycle` (within the pane); `view(pane, front, focused, mark)` (a pane's strip, after ZenNotes and Obsidian: ← →, tabs cut with … (`ellipsize`, in a `responsive`), × on the front or hovered tab, dividers between unlit tabs, an accent bar at `Mark::{Before(id), End}` while a tab is dragged, italic preview, the path in a tooltip, +), `Message::{Select, Close, Keep, Hover, New, Back, Forward, Menu}` (a right-click on a tab, through `right_click`). |
| `panes.rs` | 1244 | Splits and windows: `PaneKey { window, pane }`; `Panes { windows: Vec<Window { id, grid: pane_grid::State<Leaf { front, mode }>, last }>, focus: PaneKey }` (main window first; `leaf`, `leaves`, `showing`, `ordered`, `last_in`, `window`, `is_main`). `impl App`: `pane_message` (`Message::{Clicked, Resized, Tab(key, …), DragMove(window, at), Zone, Strip, Mode, Menu, MenuPick}`), `strip_message` (a press on a tab starts `App::tab_drag`), `target_outside` (a tab dragged outside its window: another window's pane and part from `App::geometry`, else `Target::NewWindow`), `focus_pane` = `save_now` + `stow_focus` + `load_focus` (sets the window's `last`), `window_focused`, `draw_graphs`, `drop_tab(TabDrag)` (reorder, join, split (+ `swap` for left/top), new window (`window::open` + `placed`); the old pane's next tab drawn, `tidy` closes an empty pane or window), `close_behind`, `close_empty_focus`, `close_window` (its tabs go), `close_other_windows`, `saved_layout`, `restore_tabs` (opens saved windows); `view_panes(ws, window)`, `view_pane`, `view_window` (a window of its own: header + panes), `view_drag_label(window)`, `view_tab_menu(window)`, `zones`; `window_settings`, `placed`. |
| `switcher.rs` | 135 | Quick switcher (Ctrl+P). |
| `find.rs` | 208 | Vault search popup (Ctrl+Shift+F): `Find` (query, results, selection), `Message::{Query, Submit, Pick, Close, Scrolled}`. Results are a virtual list (`ROW`, `PITCH`: only rows on screen); Up/Down scroll the selection into view. |
| `new_note.rs` | 125 | New-note box (Ctrl+N), also the rename box for a note (F2) or a folder (`Purpose::{New, Rename, RenameFolder}`). |
| `backlinks.rs` | 249 | Backlinks panel: `Panel` (`set_links` draws each snippet with `live::line`; unlinked mentions once `want_unlinked`, `unlinked_stale`), `Message::{Open, FindUnlinked}`. |
| `graph.rs` | 2576 | Graph view (`canvas::Program`): `Graph::build(text, rel, vault, store, team, links, library, previous, show_links)` → `cards: Vec<Card>`, `wires: Vec<WireView>` with `WireState::{Plain, Solid, Broken(why)}`. `Message::{Moved, Open, Connect(PinRef, PinRef), Delete, Function(wire), Assign{member, card, task}, OpenCrew}`. The crew hand: `HandCard`, `set_crew(&[Member])`, `show_hand`. `draw_crew` lights the person's nodes in the overlay and leaves `hand_now` (`HandNow`: size, raised card and lift, the dragged token); `HandLayer`, a draw-only canvas stacked over the graph in `Graph::view` (its own layer, so graph text can't show through), draws it with `draw_hand` → `draw_hand_card` (whole) or `draw_hand_strip` (face, name and badge in the visible strip of a covered card; `hand_step`, `hand_visible`, `badge_short`). `takes_function(wire)`: no ƒ on wires to or from a function node's pin. `WireView::from_row` / `to_row` (via `row_in` → `links::task_at`): a `#^block` / `#heading` end meets that task row (`row_y`); `wire_ends` uses it. Hover is worked out again when a drag ends. Drawing: the cached layer is `cache` (grid, wire words), `wire_mesh` (the wires as smooth meshes) and `cards_cache`, rebuilt when `DrawKey` changes; the overlay's wires are smooth too. `draw_wire(frame, shapes, …)`. `pan_bench` (`OBSESSION_DEV_PAN`). Shared drawing helpers: `View`, `curve_screen`, `draw_grid`, `fit`, `pin_color`. Cards look like the Possess mockup (`draw_card`: `CARD_WIDTH`, `HEADER`, `ROW`, `FOOTER`, `CHIP`; `wires_in` / `wires_out` for the footer). Long cards: `Card::open`, `shown()`, "+N more" (`Hover::More`, `Message::Rows` → `toggle_rows`, `place_rows` for wire ends; a dragged crew card resting on it opens it, `REST_MS`). |
| `smooth.rs` | 376 | Smooth lines without MSAA: `Shapes` (`line`, `dashed`, `ring`, `fill` convex, `circle`, `circle_ring`) builds a mesh with a soft edge one screen pixel wide; `into_geometry(size)` → an `iced_wgpu::Geometry` for a canvas. `bezier` (points along a curve), `set_scale` / `scale` (the window's scale factor, from `Message::ScaleFactor`). |
| `func_editor.rs` | 1651 | Function editor (`Editor`: canvas + panel; the title is a `text_input` on `name_draft`, `NameDraft`/`NameSubmit`), `Message` → `Outcome` (`Edit(closure)`, `Wire(call)`, `Back`, `Change`, `TakeOff`, `Duplicate`, `Status`, `Rename(new)`), `Context::{Wire{line}, Node}`. A step's id is a field in the panel (`IdDraft` / `IdSubmit` → `func::edit::rename_step`); the inputs node drags like a step (`ENTRY`) and saves to the `fn` line. Also `Picker` (choose or create a function). Drawing: `cache` (grid, inputs node), `wire_mesh` (smooth wires, `draw_wires_into(shapes, …)`), `steps_cache`. |
| `watch.rs` | 81 | The vault watcher (`notify` 9, every system): `watch(root)` subscription → `Vec<FsEvent>` (batches gathered for 50 ms, dot folders left out, a "rescan" event as the vault folder). |
| `runs.rs` | 251 | `Runs` (per vault: `index`, `indexing`/`index_again`/`touched`, `checking`/`check_again`, `pinned`, `pending`, `running`, `scheduled`, `last`, `out_of_date`, `log`, `show`), `IndexBuilt`, `Checked`, `ticket()`, `FsEvent`, `rel_of`, the Runs panel (`view`, `Message::{Undo, Close}`). |
| `theme.rs` | 369 | Colours, fonts, widget styles. Compact layout: `set_compact`, `compact`, `row_height`, `tool_pad`, `tool_gap`, `bar_pad`, `icon_pad`, `segment_pad`. Icon buttons: `icon_button(active)` (a muted glyph, no box; lit on hover, `PRESSED` when pressed, the accent colour on a soft fill when active), `segments` (a segmented control's dark pill, `SEGMENTS_BG`), `segment(selected)` (`SEGMENT_ON`). |
| `icons.rs` | 253 | Lucide icon font drawn as text (`FONT`, `FONT_BYTES` loaded in `main`; a subset in `app/assets/lucide/`, made by its `subset.py` from the codepoints written here). `Icon` (`glyph()` → codepoint and Lucide name), `icon(icon, size, color)` → `Text`, `tool_icon(icon, tooltip, message)`, `tool_icon_with(…, Option<message>, active)`, `tool_icon_dot` (a dot while something runs), `with_tooltip` (below, 400 ms delay), `segments(Vec<Segment>)` (each a word, or an icon if `icon` is set). Buttons leave the glyph's colour to the button style, so hover and pressed show. |
| `timer.rs` | 34 | One-shot delay future (`after`), and `on_thread(work)`: blocking work on a thread of its own, so it doesn't hold up tasks batched with it. |
| `settings.rs` | 143 | `%APPDATA%\Obsession`: the last vault, the vault list (`vaults.txt`: `vaults`, `save_vaults`, `remember_vault` puts the opened one first), and `Prefs { compact, sidebar_width, sidebar_hidden, sort_modified, tags_open, bookmarks_open }` (`prefs`, `save_prefs`). |
| `dev.rs` | 618 | Debug-only hooks driven by `OBSESSION_DEV_*` variables (open a note, type, click, run graph/editor steps, screenshot; `OBSESSION_DEV_KEYS` logs key presses; `OBSESSION_DEV_PAN` / `OBSESSION_DEV_MSAA` measure panning). See its header for the list. |

## Flows

**Opening a vault.** `App::scan` → `Vault::scan` off-thread → `Message::Scanned`
→ `Workspace` created, `Tree` built, `LinkIndex::build` off-thread →
`Message::Indexed` → `refresh_links`, `rebuild_graph`.

**Opening a note.** `App::open(rel)` → `open_at(rel, jump)` → `open_in(rel,
Target, jump)`: Ctrl held (`App::modifiers`, from `Message::Modifiers`) →
`Target::NewTab` (kept); else `Auto`: the front tab if it's a preview or empty,
else the preview tab, else a new preview tab. `bring_forward` (save, `leave_tab`)
→ `load_in_front(rel, Visit)`: `store.pin` + `store.get`, `Note::new`, the old
note onto the tab's history, unpin it; closes the editor and picker; a
`_nodes.md` → `rebuild_graph`; then `jump` or `scroll_top`.

**Tabs.** `focus_tab(id)`: `save_now`, `leave_tab` (graph dropped, editor /
`show_graph` / `elsewhere` stashed on the tab, `Note::park`: only text,
history and caret kept) → `show_tab` (`Note::unpark(mode)` → scroll back,
`rebuild_graph`, `refresh_links`). `close_tab`, `new_tab`, `go_back` (skips
notes gone), `tab_message`. Page messages come as `Message::InTab(id, msg)`:
from the focused tab they're handled; from another pane's front tab
(`Panes::showing`) a scroll is handled on that note, anything else gives that
pane the focus (`focus_pane`) and is then handled; otherwise only
`MouseUp` counts. Panes (`panes.rs`): `focus_tab` / `close_tab` hand off to
another pane's tab; Ctrl+T, Ctrl+W, Ctrl+Tab and the preview tab stay in the
focused pane; a tab dragged by its title (`App::tab_drag`, the pointer from a
subscription, let go through `Message::LeftUp`) → `drop_tab`. A preview tab is kept once its note is
`unsynced` (`update`) or on double-click. The same note in several tabs:
`save_now` puts the text into the others (`replace_text`); `put_text`,
outside changes, renames and format changes go to every tab (`notes_on`,
`notes_mut`); `Message::Timer` finds its note in any tab (`note_by_id`).
Windows: a tab let go outside its window (`Target::NewWindow`) or "Open in
new window" opens a window of its own (`window::open`); `Message::Window`
keeps `App::geometry` and gives a focused window's last pane the focus.
On scan `restore_tabs` (panes.rs) reads `workspace.txt` (the pane trees and
windows; each tab parked but the panes' front tabs); `save_blocking` and switching
vaults write it (`saved_layout`).

**Pictures.** `App::update` → `want_pictures` after every message:
`Note::pictures_near` (every pane's Live view on screen; nothing in Source, a graph,
or before the scale factor is known) → `Vault::attachment` for each target
→ `Pictures::set_targets` + `want` → a `pictures::decode` task per new one →
`Message::PictureLoaded` → `Pictures::loaded` (trims to the budget).
`Live::view(statuses, pictures)` draws from `Pictures::shown`. The scale
factor: `window::scale_factor` at boot, `Rescaled` events →
`Message::ScaleFactor`. `files_changed` forgets a changed picture;
`VaultRefreshed` retries failed ones; a new vault clears them.

**Portraits.** `portrait_of(vault, member)` resolves `portrait:`.
`rebuild_graph` → `Graph::set_crew(crew, portraits)` (each hand card's file,
and `card_faces` for crew card notes as nodes). `want_pictures` also wants
`Key::portrait` for `Graph::portraits()` (when the graph shows) and for the
open crew card (`Pictures::set_header`), then `Graph::set_faces` with the
decoded ones. Drawn by `draw_face` (hand, dragged token, `draw_card`) and,
for the card note, at the top of `Live::view` (`Pictures::header`,
`Live::header` in the page sums).

**Typing and saving.** Editor actions → `Note::perform` (history, timers) →
`Timer::Save` fires after 1 s → `save_now`: `store.set` + `LinkIndex::update` +
`store.take_save` → `SaveJob::run` off-thread → `Message::Saved` →
`store.finish_save`.

**Clicking a status.** Live: `live::Message` → `Note::perform` with the next
status from `Format::next`. Right-click: `EditorRightClick` → `StatusMenu`.

**Renaming.** `App::rename` (a note, F2 or right-click) or `rename_folder`
(right-click a folder) → `move_path(from, to, folder)`: save the open note,
gather the notes that may link to what moves (`LinkIndex::linking_names`)
and the moved notes with links, move it on disk, `Vault::scan`, move what's
held under the old paths (store, link and search indexes, views, tree, runs'
pins, the open note), rewrite each source with `links::rewrite_moved`
(before and after vaults; saved through the store), then `load_crew`,
`rebuild_index`, `refresh_links`, `rebuild_graph`; `move_crew_folder` if the
crew folder moved.

**Backlinks.** `refresh_links` → `Panel::set_links` (snippets drawn once) →
`refresh_unlinked`: once `FindUnlinked` was pressed (`build_search` if
needed; `SearchBuilt` calls it too), `SearchIndex::unlinked` for each note
opened.

**The graph.** `rebuild_graph`: `load_library` (graph's `## Functions` +
`_funct.md`) → `Graph::build` (cards read notes through the store; wire states
checked against the library; `previous` graph for the solid animation) →
`refresh_editor`. Canvas events → `graph::Message` → `graph_message`, which
changes the `_nodes.md` text through `edit_graph(change, rebuild)`
(`Note::apply_text`: undoable, autosaved).

**Functions.** Wire ƒ → `graph::Message::Function` → `open_editor` (the wire
has a known function) or `open_picker` (it doesn't; creates `_funct.md` first
via `ensure_saved_functions`). Picker → `picker_message` → `attach` (set the
wire's function, maybe add a block) → `open_editor`. Editor events →
`editor_message` → `Outcome::Edit` → `edit_function`: the open `_nodes.md`
through `edit_graph`, or `_funct.md` through `edit_files` (an `Elsewhere`
step, so Ctrl+Z undoes it; the status line stays quiet); then
`rebuild_graph` → `refresh_editor`, which finds the block again, gathers the
wire's values and the wired notes (`Bind`s), and calls `Editor::refresh`
(check + eval → live values). If the function's name isn't found, it takes
the block at the same lines (a rename or its undo) and moves the view key
(`Views::move_view`).

**Renaming a function.** Editor title + Enter → `Outcome::Rename` →
`rename_function`: `name_taken` refuses a name in use. Local: one `edit_graph`
(`func::edit::rename` + `nodes::rename_function`). Saved: `_funct.md` and every
other graph without its own function of that name (`graph_rels`) go to
`edit_files(files, what, joined)` as one `Elsewhere` step; the open graph's own
change is then an `edit_graph`, and `joined` ties the two into one Ctrl+Z.

**Outside changes.** `watch::watch` → `Message::Fs` → `files_changed`:
pictures forgotten, a structural change → `App::rescan` (at most every
250 ms; `Rescans`, `Message::Rescan`, `rescan_landed` after
`VaultRefreshed`), notes queued in `ws.outside` → `drain_outside` slices:
held notes via `Store::check_outside`, others read off-thread →
`Message::OutsideRead` → `outside_read`, then `Message::DrainOutside` after
a pause; 150 ms with nothing new ends the burst: `runs.record`, `note_changed`
for each, `refresh_links`, `rebuild_graph`.

**Runs.** `rebuild_index` (on scan, and when a graph, `_funct.md` or
`_settings.md` changes) → `Index::build` and the job notes read on a thread
(`timer::on_thread`) → `Message::IndexBuilt` → `index_built` (`Store::insert`,
pins job files) → `check_out_of_date` (`runner::pending` on a thread →
`Message::Checked` → `checked` → `runs.out_of_date`, drawn by `rebuild_graph`
as `WireView::stale` / `Card::stale`). One of each at a time (`index_again`,
`check_again`); `runs::ticket` drops late results. A changed note → `note_changed` (from
`save_now`, or from the end of an outside burst) → `runs.pending` → `schedule_run` (timer, 1 s gap) →
`Message::RunNow` (saves the open note, `index.affected`) → `start_run`
(`runner::run` off-thread) → `Message::RunDone` → `run_done` (`runner::apply`
to current texts, `put_text` + save each note once, `runs.record`, recheck).
`RunGraph` runs the open graph's out-of-date jobs. Undo:
`runs::Message::Undo` → `undo_run` (`runner::revert`, `log::mark_undone`).
Files created or deleted → `Vault::scan` → `Message::VaultRefreshed`.

**Crew.** `Workspace::load_team` reads `crew:` from `_settings.md` into
`ws.crew_folder`; `Workspace::load_crew` (scan, rescans, a card or
`_settings.md` changes) → `crew::seats` → `ws.crew`. The Settings page
(`SettingsMessage`, `view_settings`, `view_status_rows`, `settings_message`)
writes `crew:` with `crew::set_frontmatter` and the team's `statuses:` with
`status::set_statuses` (`StatusRow`, `statuses_from`) in one `put_text`.
`save_now` re-checks the open note's `@names` (`mention_states`), so a new
unknown one is amber in the editor too. `refresh_links` marks `@names` without a card in the link states and
refreshes `ws.mentions` (vault-wide open counts). `rebuild_graph` →
`Graph::set_crew`. Hand drop → `graph::Message::Assign` → `assign` (a row) or
the `Assigning` box → `AssignTo` → `assign` → `edit_elsewhere`. Delete on a
link wire → `Unlinking` box ("Remove the link to [[b]] from a?") →
`Message::Unlink` → `unlink` (`links::remove_links`, `leads_to`) →
`edit_elsewhere` → `edit_files`, which pushes a `history::Step` on
`ws.elsewhere`, then `put_files` (`put_text` + `note_changed` for each, then
`refresh_links` + `rebuild_graph` once). `undo` asks `ws.elsewhere` first (by
`open_fingerprint`) → `undo_elsewhere`, which refuses if a file changed since;
otherwise `undo_open` (the open note's history), then `undo_joined` for a step
joined to it. `App::open` clears `ws.elsewhere`.
`@name` click → `follow_link("@name")` → `open_crew` (opens or creates
`_crew/name.md`). Typing → `update_completion` → `Completion`; Tab
(`live::Intent::Complete` / `SourceEvent::Complete`, or `Shortcut::Tab` if the
editor didn't take it) or a click → `Message::CompleteMention` →
`Note::complete_mention`. `App::open` clears the suggestions.

**Files the app creates** (a crew card, a new note, `_funct.md`) are read
through `store.get` right after, so the watcher's events for them count as
the app's own writes, not as "Changed in another app".

**Search.** `Shortcut::FindInVault` → `open_find` (saves the open note;
builds `SearchIndex` on a thread the first time → `Message::SearchBuilt`) →
`find::Find`. Typing → `find_message` → `SearchIndex::query`. Enter or a click
→ `open_at(rel, Jump::Line)`. Every `ws.links.update` is followed by
`ws.search.update`, so search stays current.

**Views.** Panning or zooming a graph or the function editor publishes
`graph::Message::Viewed` / `func_editor::Message::Viewed` → `ws.views.set`
(in memory) and the canvas's `saved_view`. A canvas starting fresh (a graph
opened, coming back from the editor, a function opened) uses `saved_view`
instead of fitting. `save_views` writes `.obsessed/views.txt` on leaving a
graph (`open`, `ToggleGraph`, `SetMode`), switching vaults and closing
(`save_blocking`); never while idle. Renames move the keys.

**Startup cache.** `Message::Scanned` → background `LinkIndex::build_cached`
with `.obsessed/cache/links.txt` → `save_cache` if anything was read.
`Message::Saved` → `links.stamp`; `save_blocking` (close) writes the cache if
`links_dirty`.

## Conventions

- Text first: the app changes files with small line edits and never rewrites
  what it doesn't own. Core functions take `&str` and return the new `String`.
- Everything a user sees as ⚠ is a sentence saying what's wrong and what to do.
- Draw only when something changes; canvases cache their still layer and keep
  hover, drag and animation in an overlay. Idle CPU is measured at 0.
- Tests for anything in core; the app is checked with the `dev.rs` hooks and
  screenshots, and by hand (PLAN.md, "Checked by hand").
- Overlays go on a `stack!` that's always there; don't swap a widget for a
  `stack!` only when something shows, or the widgets under it lose their state.

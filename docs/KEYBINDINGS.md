# Keybindings

Industry: `Space y` or `:industry`; headless blueprint inspection uses
`eventually industry blueprint <name> --runs N`.

Mission/progression commands: `:mission new`, `:mission import <file>`, `:mission add <name>`, `:mission objective add <text>`, `:mission objective done <n>`, `:mission complete`, `:mission archive`, `:mission research <name>`, `:agent <name>`, `:career [category]`, `:skill plan <target>`, `:skill requirements <target>`, `:goal add <title>`, `:goal complete`, and `:goal remove confirm`. Use `Space q` for Missions and `Space s` for Skills. Multiline bracketed paste is accepted while the mission editor is active.

## Normal mode

| Key | Action |
|---|---|
| j / k | Move selection |
| h / l, Shift+Tab / Tab | Previous / next panel |
| gg / G | First entry / newest advisor message |
| Ctrl+d / Ctrl+u | Half-page down / up |
| Ctrl+f / Ctrl+b | Full-page down / up |
| Enter | Inspect or activate |
| Ctrl+o / Ctrl+i | Back / forward view history |
| / | Search mode |
| n / N | Next / previous search match |
| : | Command mode |
| y | Copy selected content with Wayland `wl-copy`; reports an install/terminal-selection fallback when unavailable |
| r | Refresh (reports unavailable on static pages) |
| ? | Context help |
| Space | Leader popup |
| Esc | Cancel sequence/input and return to Normal |

Leader destinations are d Dashboard, m Market, n Mining, i Intelligence,
r Navigation, f Fittings, s Skills, w Wallet, q Missions, a AI advisor,
c Characters, e Item intelligence, u Static data, g Captain's log, o Operations,
and ? Help.

Command and search modes provide insertion, Backspace/Delete, arrows,
Home/End, Up/Down history, Enter to submit, and Esc to cancel. Insert and
Visual are represented by the independent modal engine for future workflows.

Commands: :help, :help ask, page commands, :ask, :research, :chat,
:ai cancel, :ai usage, :ai new, :ai sessions, :ai resume, :ai rename,
:ai archive, :ai delete, :ai tools, :ai permissions, :ai status,
:mcp status, :set theme NAME, and :q. Session-management commands currently
report their explicit TUI limitation rather than silently starting a new thread.

Public data: `:status`, `:system <name>`, `:system info`, `:intel [system]`,
`:market [item]`, `:region <name>`, `:route <destination>`,
`:route <origin> <destination>`, `:refresh [status|intel|market]`,
`:cache status`, `:cache clear`, and `:esi status`. Destructive clearing
requires `:cache clear confirm`.

`Space Space` opens entity-derived contextual actions. `Space /` opens the
offline global finder; type to search and use j/k, Enter, and Esc. `Ctrl+i` is
encoded as Tab by some terminals and may therefore move to the next panel;
Ctrl+o plus finder/commands is the documented portable alternative.

Diagnostics: `:doctor`, `:doctor auth`, `:doctor esi`, `:doctor sde`,
`:doctor ai`, and `:doctor mcp`.

Navigation: `:route <destination> [--highsec|--risk-aware]`,
`:route compare <destination>`, `:nearby --jumps N [--highsec]`,
`:bookmark add|remove|list`, and `:waypoint enable|status|set|append`.
Waypoint writes require a repeated command ending in `confirm` and have no
ambiguous single-key binding.

Static data: `:sde status`, `:sde check`, `:sde install`, `:sde update`,
`:sde cancel`, `:item <name>`, `:ship <name>`, `:skill <name>`, and
`:agent <name>`. SDE operations are explicit and asynchronous.

Authentication: `:login`, `:characters`, `:character <name>`,
`:character info`, `:auth status`, `:auth scopes`, `:auth renew`, and
`:logout confirm`. Escape cancels an active authorization without exiting.

Mining: `:mine ores`, `:mine ore <name>`, `:mine profile`,
`:mine plan --duration 60m [--ore <name>]`, `:mine compare <ore> <ore>`,
`:mine refine <ore>`, `:mine upgrades`, `:mine ledger`,
`:mine locations --jumps 5`, and `:mine session start|stop|status`.
The mining workspace uses the shared `j/k`, `gg/G`, panel, resize, and focus
rules; `Space n` opens it.

Trading: `:market coverage`, `:market refresh <region>`,
`:trade discover [--budget 5m] [--cargo 400] [--jumps 5] [--highsec]`,
`:acquire quote <quantity>`, `:trade scan [--budget 5m] [--cargo 400] [--jumps 5] [--highsec]`,
`:trade station`, `:trade basket`, `:trade inspect`, `:trade history <item>`,
`:trade orders`, `:trade watch [add|remove <item>]`, `:trade refresh`,
`:trade cancel`, and `:trade config`. `Space m` is the conflict-free market
workspace leader binding.

History: `Space g`, `:log`, `:log add <note>`, `:log search <query>`,
`:history wallet --period 30d`, `:history mining --period 7d`,
`:history skills`, `:history summary`, `:session start <activity>`,
`:session pause|resume|stop|status|history`, and `:stats [--period 7d]`.
`Space o` opens Operations. Operations uses the normal `j/k`, `h/l`, `Tab`,
`gg/G`, `Enter`, `Esc`, history, and resize behavior. Planner commands include
`:plan`, `:plan --duration 90m`, `:plan --duration 60m --budget 5m --highsec`,
and `:plan --duration 120m --priority profit|progression`. Plans never trigger
waypoint or gameplay writes.

Fittings: `Space f`, `:fit`, `:fit new <hull>`, `:fit import <file>`,
`:fit load <name>`, `:fit validate`, `:fit simulate`, `:fit cost`,
`:fit compare <name>`, and `:fit backend`. Editor actions follow shared panel
navigation. Profile deletion requires explicit confirmation; there is no
binding or command that changes an in-game fitting.

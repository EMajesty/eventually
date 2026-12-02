# Captain's log

Open the adaptive workspace with `Space g` or `:log`. Manual notes remain
separate from automatically derived observed events; source observations are
immutable.

Activity sessions support mining, trading, exploration, missions, industry,
hauling, and custom labels. Start, pause, resume, and stop timestamps persist
across restart. Paused duration is excluded, and one active session per
character is allowed by default.

Starting/ending locations and wallet snapshots are context, not proof of a
route or attribution. Wallet changes and ledger increments are not automatically
assigned to a session. Revenue and costs require explicit attribution. Online
status is not treated as playtime.

    :log add <note>
    :log search <query>
    :log export
    :session start mining
    :session pause
    :session resume
    :session stop
    :history summary

Markdown and JSON exports must exclude credentials. The current TUI provides
the adaptive timeline and command workflow; rich multiline editing, interactive
charts, and in-TUI export selection remain partial.

# ADR-0017: The daily reminder through tauri-plugin-notification

- **Status:** Accepted
- **Date:** 2026-12-07

## Context

Module 20 adds an optional daily reminder: at a time the learner picks (19:00 by default, off by
default), if today's XP is below the goal, one desktop notification, never more than one a day,
never about the streak. The maintainer decided (2026-11-18) that in this module it comes only while
Parley is running, the window open or minimised; notifications scheduled with the operating system
for when Parley is closed wait for module 14's installers, which give the app the identity Windows
and macOS ask for. On 2026-12-07 the maintainer approved adding the notification dependency now.

- `tauri-plugin-notification` 2.8.1 (Apache-2.0 OR MIT) is part of the Tauri project, maintained
  with Tauri itself. It shows a notification from Rust, so the web view needs no notification
  permission.
- Underneath, on the desktop it uses `notify-rust` 4.19 (MIT OR Apache-2.0), which has one
  maintainer (crates.io and the repository, checked 2026-12-07), with `tauri-winrt-notification`
  0.8 (MIT OR Apache-2.0, the Tauri project) on Windows, `mac-notification-sys` 0.6 (MIT OR
  Apache-2.0) on macOS, and `zbus` 6 (MIT, the same project as the `zbus` 5 already in the tree
  for the keychain) with `zruntime` 0.2 (MIT) on Linux.
- On Windows a notification shows the sending app's name and icon only for an installed app; a
  development build shows PowerShell's.

CONTRIBUTING.md asks for a decision record that names the exit for each dependency with one
maintainer.

## Decision

The desktop crate adds `tauri-plugin-notification` and runs a thread that asks the core once a
minute whether the reminder is due (`Parley::reminder_check`, the rule `game::reminder_due`, the
last reminder's date kept in the store's `meta` table) and, when it is, shows one notification
from Rust. `capabilities/default.json` stays `core:default`: no permission is given to the web
view. The notification's text comes from the core and gives today's figures only ("A few minutes
of French today? You're at 12 of 20 XP."). If `notify-rust` stops being maintained, the exit is the
platform calls it wraps, behind the same `Notifier` trait: WinRT toast notifications on Windows,
`UNUserNotificationCenter` on macOS, and the freedesktop `org.freedesktop.Notifications.Notify`
call over `zbus` on Linux.

## Consequences

- The reminder works the same on Windows, macOS and Linux, with nothing registered with the
  system and nothing running when Parley is closed (Settings says so).
- Five more crates, all permissive, are built for the desktop app, including a second major version
  of `zbus` beside the keychain's until the two line up.
- A development build's notification on Windows carries PowerShell's name and icon; the installed
  app (module 14) carries Parley's.
- The reminder cannot come while Parley is closed; scheduled system notifications are later work
  after module 14.

## Alternatives considered

- **The platform calls directly now** (WinRT, `UNUserNotificationCenter`, freedesktop over `zbus`):
  three code paths to write and keep for a feature the plugin already gives; kept as the exit.
- **Notifications from the web view** (the Web Notification API or the plugin's JavaScript side):
  needs a notification permission for the web view, which the security model keeps at
  `core:default`, and the timer would stop with the window's scripts.
- **Scheduled system notifications** (WinRT scheduled toasts, macOS's equivalent): work while
  Parley is closed, but need the installed app identity of module 14 and have no Linux equivalent;
  later work.
- **A helper started at login**: a second process always running and reading the learner's data;
  not planned.

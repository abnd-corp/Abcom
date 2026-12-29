# 05 — User guide

**English** · [Français](../05-fonctionnalites.md) · [Documentation](../README.md)

## Conversations

Use **All** to address currently online peers, choose a peer for private chat, or create a group from the sidebar's `+` button. Groups send messages only to their members. Usernames cannot contain the reserved `#` prefix used internally for group IDs.

The timeline groups messages by author and day, with local timestamps and stable author colors in multi-user conversations. Select text by dragging. Search and older history are available locally; scrolling upwards loads older pages.

## Writing messages

Markdown supports bold, italic, strikethrough, inline/fenced code, quotes, lists, GFM tables and HTTP/HTTPS links. Other URL schemes are not clickable.

The embedded emoji picker supports categories, search and `:shortcode:` completion. Emoji-only messages use larger artwork. Hover over a message to react or reply; click a reaction to toggle it. Replies quote the original author and text and let you navigate back to the message. Typing indicators are sent to the relevant peer or group members and only appear in the conversation being typed in.

The send combination is chosen in Settings → General → Sending messages: Enter (default), Cmd+Enter (macOS) / Ctrl+Enter, or Shift+Enter. Other combinations with Enter start a new line. The table shows the default setting.

| Shortcut | Action |
|---|---|
| Enter | Send (default) |
| Shift+Enter | New line |
| Enter with shortcode suggestions open | Insert selected emoji |
| Tab with suggestions open | Complete with the first suggestion |
| Up / Down with suggestions open | Select a suggestion |
| Option+Backspace / Ctrl+Backspace | Delete previous word |
| Option+Delete / Ctrl+Delete | Delete next word |
| Cmd+Backspace on macOS | Delete to line start |
| Option+Left/Right / Ctrl+Left/Right | Move by word |
| Cmd+Left/Right on macOS, Home/End | Line start/end |
| Cmd/Ctrl+A | Select all |
| Cmd/Ctrl+C, X, V | Copy, cut, paste |
| Shift+arrows or click | Extend selection |
| Cmd/Ctrl+F | Search |
| Escape | Close the topmost overlay |

## Delivery and read receipts

Private conversations show sent, delivered and read states. Delivery is acknowledged only after the recipient commits the message to SQLite. Reading requires the conversation to be open and the window in the foreground; focus restoration catches up receipts.

Unacknowledged private messages retry with exponential backoff from 1 second to a 32-second cap. Messages for offline private peers remain in a durable queue until acknowledged, including across restarts.

Groups and All do not provide equivalent delivery/read receipts or offline message replay. A member offline during a group message will not receive it later.

## Groups

A group has an immutable ID, a display name, an owner, an ordered member list and a creation time. Names must be nonempty, at most 50 bytes, and contain only Unicode alphanumeric characters, `-` or `_`; duplicate names are rejected using ASCII case-insensitive comparison.

| Action | Owner | Member |
|---|---|---|
| Send and receive | Yes | Yes |
| Add a known peer | Yes | No |
| Remove another member | Yes | No |
| Leave | Yes, with succession | Yes |
| Delete the group | Yes | No |

Use the group's Actions menu for membership, leaving and deletion. Leaving or being removed **deletes that group's local history**. Remaining members keep their copies. If the owner leaves, the first remaining member becomes owner. Deleting a group asks members to remove its history.

Create, add/remove member, rename and delete events are sent only to members. New members receive group state, not old messages. The owner resends current state when a known peer returns. A Create event excluding the local user, or a message for an unknown/left group, is ignored. Authorization checks use the authenticated session and locally known group ownership.

The backend supports renaming without changing message hashes; a GUI trigger is not implemented yet. The [testing checklist](10-testing.md) distinguishes backend scenarios from available UI paths.

## Files, folders and images

Attach files or folders to a private conversation or group. Folders become ZIP archives. Each transfer is limited to 2 GiB and uses 60 KB chunks. Files up to 50 MB are received automatically; larger ones require acceptance, with a 120-second timeout. Progress is shown on both sides.

Received attachments live in the application's `media/` directory. Image previews preserve aspect ratio within 360 × 300 points; click to open the viewer. Download copies an attachment to the system Downloads directory. Existing names get a suffix rather than being overwritten.

The optional Klipy picker has GIF, meme and sticker tabs, a 300 ms search debounce and paginated results. It requires `ABCOM_KLIPY_API_KEY`. GIFs are sent by URL and fetched by each recipient from an allowed Klipy CDN; they need Internet access. See [network and security](03-network-and-security.md#optional-internet-access).

## Profile and aliases

Settings → Profile also sets your display name; by default it is your session name (the computer account's name), which remains your identity and never changes. The timeline and conversation header show only the chosen name. Whenever they differ, the session name appears in small, discreet type under the name in the conversation list, and next to it in the participant list and notifications. Clicking an author's picture or name, or the title of a private conversation, opens their card: picture, chosen name, session name, your alias for them and presence. The typing indicator uses chosen names. Taking a colleague's name is therefore not enough to impersonate them, especially as changing a session name is hard, or impossible on a managed computer. The name (1 to 32 characters, single line) is announced to peers on discovery and on every change, and survives restarts; a local alias you give a peer still takes precedence on your side. Settings → Profile shows the identity fingerprint and room-passphrase status. Choose, replace or remove an avatar. PNG/JPEG imports are normalized to 256 × 256; SVG import requires the optional `avatar-svg` build feature. Avatars are shared with peers. Contact aliases stay local and persist in SQLite.

## Notifications and resident mode

Everything is set in Settings → Notifications; every signal is on by default. In the active window, a message shows an internal toast and plays a sound when it arrives outside the open conversation. When the window is behind another application, minimized or hidden in the tray, Abcom shows a native system notification under its own name, with or without a message preview, and plays its own sound (system notifications stay silent). A background or minimized window also asks for attention: it flashes in the taskbar (Windows, Linux) or bounces in the Dock (macOS). The unread count appears on the application icon: Dock badge (macOS), red overlay on the taskbar button (Windows), compatible launchers (KDE Plasma, Ubuntu Dock, Dash to Dock) and the tray. Right-click a conversation, a room or Everyone to mute it: it no longer sounds, notifies or flashes, and the choice survives restarts. Clicking a system notification brings the window back to its conversation, as Discord or WhatsApp do. “Send a test notification” checks that the system allows Abcom notifications; on macOS, permission is asked at first launch; once denied, macOS never asks again, so the Notifications tab says so and offers a button opening System Settings → Notifications → Abcom and only exists for the packaged app (`Abcom.app`), so `make run2` launches real bundles. Badges stay readable at every scale: in the sidebar, a pill sized to the text, next to the pin (shown when pinned or hovered); in the tray, a red disc about 40% of the icon, with a coloured icon on macOS while unread messages remain (a template icon cannot be red). Settings → General controls login startup.

With tray support, Close and Cmd/Ctrl+W hide the window. On macOS its Dock icon disappears too. Choose Open Abcom or Quit from the tray menu; on Windows, left-click opens the window. Without tray support, closing exits. Linux tray availability depends on the desktop environment. On Linux, outside Flatpak and without a package providing it, the application installs its `abcom.desktop` menu entry and icon under `~/.local/share`: on Wayland, this is how GNOME and KDE show its logo in the title bar and window list.

First release launch enables login startup if no setting exists; debug builds do not enable it by default. Integration uses a macOS Launch Agent, Windows Run registry key or Linux XDG autostart entry. The entry runs `abcom --minimized`: the application starts directly in the tray, with no window or Dock icon. Without a tray, the window is shown. Only the main instance manages this entry; a secondary instance (`ABCOM_INSTANCE`) never touches it.

## Automatic updates

The main instance of a release checks GitHub releases two minutes after startup, then about every six hours. It downloads the new version, verifies its minisign signature and tries the new binary (`--version`) before installing it **in place, without administrator rights**: the current installation becomes a hidden backup (`.abcom.exe.old`, `.Abcom.app.old`…) and the new one takes its place. Shortcuts, login startup and the Dock stay valid, and the next launch already opens the new version.

While a version waits, a discreet “Restart to update” button appears on the right of the conversation header, with the same entry at the top of the tray menu (the application often lives in the tray). No window, system notification or sound. This button, like “Restart now” in Settings → General → Updates, closes the application: the previous version, kept as the backup, waits for the ports to be released, starts the new one and watches it. If it exits with an error or fails two starts, the previous version and the pre-update database are restored, and that version is skipped until the next one. After ten seconds of running, the update is confirmed, the backup removed and a message names the new version; after a rollback, a message explains it.

Flatpak, Nix, an app run from the disk image and a read-only folder show what to do instead of installing. On Windows, the version shown in Settings → Apps and WinGet follows the update; the Homebrew cask declares `auto_updates`.

## Settings and appearance

Settings contains Profile, General, Notifications, Appearance, Storage, Credits and License. Each tab scrolls as one area and adapts to the window. The language selector switches the interface between French and English, but its choice is currently session-only.

Appearance has four sections:

- **Themes:** light, dark or system mode (the default; on Linux, the desktop light/dark preference is read from the XDG portal, then KDE, XFCE or GTK settings, and followed live, title bar included); ten built-ins (Classic, Lounge, Frost, Nocturne, Sand, Slate, Marshmallow, Ink, Forest and Readable) and personal themes. Mode persists across restarts.
- **Text:** global scale from 80–160%, separate interface/conversation scales, conversation line and letter spacing. Combined scale is bounded to 0.7–2. Emoji artwork does not scale with these settings.
- **Colors:** background, surfaces, text and accent, plus advanced roles (21 total). Editing a built-in creates a personal copy. Enter `#RGB` or `#RRGGBB`; live text/background contrast warns below 4.5:1 without blocking the edit. The currently displayed light/dark variant is edited.
- **Fonts:** separate interface and conversation choices, each previewed in its own font: Noto Sans, Inter, Atkinson Hyperlegible, Lexend, OpenDyslexic, Literata, Nunito and JetBrains Mono. Import `.ttf`, `.otf`, `.ttc`, `.woff` or `.woff2` up to 30 MB; decoded data is limited to 60 MB. Invalid, bitmap/color or unsupported fonts are rejected with a reason. Importing identical data selects the existing copy.


True **italic and bold italic** files are bundled where available; Lexend uses a synthetic slant, identified in settings. Messages also recognize `***bold italic***`. For a personal font, expand **Font styles** under its name in Appearance → Fonts and associate bold, italic and bold italic files from the same family. Family and style metadata are checked; a rejected association preserves existing files. Style files are copied into the data directory and survive restarts. A single file remains sufficient: missing bold uses Inter, and missing italic uses a synthetic slant. TTC collections use their first face; variable axes are not adjustable. Missing or unreadable style files at startup cause the family to fall back with a notice.

The online font catalogue is off by default. It sends no request before consent; see [Internet access](03-network-and-security.md#optional-internet-access). Themes, imported fonts and appearance settings persist in the [data directory](04-storage.md). Missing fonts fall back with a notice. A read-only directory can leave appearance changes active only for the session, with a warning.

## Storage and exports

Settings → Storage displays disk usage and a manual purge preview. Choosing an age does not schedule automatic deletion. Zero days means incomplete/orphan cleanup; inline images are included only when explicitly selected. Original files sent from your computer are protected. See [retention and backup](04-storage.md).

Settings → General → Data exports the current conversation as text or compacts the database. Export is not a full backup. Credits lists bundled assets and licenses; License displays the AGPL text at the selected text size.

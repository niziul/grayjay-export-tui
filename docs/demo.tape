# VHS script for the README hero GIF.
#
#   mise run demo  →  docs/demo.gif
#
# The archive is generated from a synthetic example, and config/data are
# redirected to /tmp so the recording never reads a personal export or theme.

Output docs/demo.gif

Set FontSize 14
Set Width 1200
Set Height 720
Set Padding 12
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set Shell "bash"

# Prepare an isolated config, data directory, and export. Hidden so the
# recording opens directly into the TUI.
Hide
Type "rm -rf /tmp/grayjay-demo-cfg /tmp/grayjay-demo-data /tmp/grayjay-demo.zip && mkdir -p /tmp/grayjay-demo-cfg /tmp/grayjay-demo-data && cp .config/config.json5 /tmp/grayjay-demo-cfg/config.json5 && ./target/release/examples/demo_export /tmp/grayjay-demo.zip && export GRAYJAY_EXPORT_TUI_CONFIG=/tmp/grayjay-demo-cfg GRAYJAY_EXPORT_TUI_DATA=/tmp/grayjay-demo-data && clear"
Enter
Show

Type "./target/release/grayjay-export-tui /tmp/grayjay-demo.zip"
Enter

# 1. Overview — export summary and contents.
Sleep 3000ms

# 2. Settings — shared property view.
Tab
Sleep 2000ms
Type "j"
Sleep 1000ms

# 3. Subscriptions — move through the list and show the detail pane.
Tab
Sleep 2000ms
Type "j"
Sleep 1200ms
Type "j"
Sleep 1500ms

# 4. Groups — the grouped subscription view.
Tab
Sleep 2000ms
Type "j"
Sleep 1500ms

# 5. History — watch entries with timestamps and positions.
Tab
Sleep 2000ms
Type "j"
Sleep 1200ms
Type "j"
Sleep 1500ms

# 6. Command palette — fuzzy search over the same actions as the keys.
Type ":"
Sleep 1000ms
Type "theme"
Sleep 1500ms
Enter
Sleep 1800ms

# 7. Help — full keybinding reference, then quit.
Type "?"
Sleep 2200ms
Escape
Sleep 600ms
Type "q"
Sleep 800ms

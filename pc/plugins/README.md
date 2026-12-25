# yume-plugins

Runs plugins: small programs that read where the devices are and say how to move them.
`docs/plugins.md` is the rule for what a plugin reads and writes.

- `Plugins::in_folder(folder, off_file)` starts every program in the folder, except the ones
  named in the off file.
- `tell` writes the newest positions and buttons to every plugin.
- `listen` reads what the plugins answered. It never waits.
- `changes` gives the play space change and the change for each device, added up over every
  plugin that is answering.
- `pages` gives what each plugin wants to show in the menu, and `press` tells a plugin that one
  of its buttons was pressed.
- `switch` turns one plugin on or off and remembers it in the off file.

Each plugin is its own process with two threads on our side: one writes to it and one reads
from it. The server only passes text to those threads, so a plugin that hangs or dies cannot
make the server wait. At most two updates wait to be written; newer ones are dropped.

The tests run small `sh` scripts as plugins, one test at a time.

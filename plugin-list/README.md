# The list of plugins

A file here for each plugin that somebody has read, with the plugin's name as its own. `ph plugins find` shows them and `ph plugins add NAME` adds one, at exactly the commit and with exactly the files that the entry names. The list is built into `ph`, so it is as new as the ph that shows it.

To propose one, or a newer commit of one:

1. `ph plugins check ADDRESS [FOLDER] > plugin-list/NAME`. It runs nothing of the plugin. It refuses one with no licence, with a built program or a link in it, with a name that is taken, or with something that ph finds wrong. It names the lines to look at, such as those that reach the network.
2. Read every file of it. Then write `author`, and in `said` one sentence on what its programs really do: what they read, what they write, whether they use the network, and which programs they need.
3. Leave `approved` empty. ph does not show such an entry. The owner reads it and says yes, and only then the day of that yes is written there.

The list says that somebody has looked. It is no promise: a plugin runs with all rights of the person who adds it.

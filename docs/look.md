# The look: how it is made, and how to change it


## Getting it into Ghostty


Ghostty 1.4 reads four files, in this order: `config` and `config.ghostty` in `$XDG_CONFIG_HOME/ghostty/` (`~/.config/ghostty/` if that is not set), then the same two names in `~/Library/Application Support/com.mitchellh.ghostty/`. It skips a missing or empty one. The line goes into the last that it reads, or into a new `~/.config/ghostty/config` if there is none. Files named with `config-file` are read after all of these, in the order of their lines, so ours runs after the owner's own shaders.



## Three places

- `src/look.rs`: the settings, the themes, and the timing and curve of everything that moves.
- `src/draw.rs`: the look in cells, for iTerm2, tmux and a Ghostty without the shader. It is complete by itself.


## Motion

Everything goes from where it was to where it goes in 200 ms, fast at first and then settling. Both sides have the same number and the same curve (`MOVE`, `ease`). What leads arrives at 70% of the time and what trails at the end, which gives the light in front its stretch. The light of a copy takes 300 ms. A new thing that moves needs its place before, its place now and a time in the numbers, never a timer in the shader. The state changes first and the drawing follows; no key waits for it.

Longer things say that something goes on or has just come: a blocked agent breathes for 6 s, a green light runs round a finished pane in 1.2 s, an error blinks twice in 0.6 s.

## Getting the palette back by hand

The numbers for the shader sit in the window's colours 16 to 255. ph gives them back whenever it leaves, but a client killed with `kill -9` cannot. The next `ph` or `ph look` in that window does it first. By hand:

```sh
printf '\e]104\e\\'
```

## Colours












## Verdict

1. Yes. Stock Ghostty and one more small shader can make the eyes glow and look around, the records turn, and light run through the lines behind the dog.
3. Letters lose nothing you can see: contrast in a pane full of text goes from 10.10 to 10.09 at the median.
5. The best version is tied to the factory: a record turns for each working agent, and amber eyes look at the pane that waits for you.

## See it

Run this in a terminal. It opens one window in front of you and lists its keys. It refuses to run without a terminal.

```sh
.github/adrs/001-agentic-multiplexer/research/spikes/looks-wallpaper/play.sh
```

It uses its own daemon with fake agents. Your window, config, pictures and `~/.ph` are only read or not touched at all.

The clips show the picture, so they are not committed. They are in `tmp/wallpaper/` of this worktree: `factory.mp4` (agents work, one asks, one fails), `mood.mp4` (everything moves), `mood-sheen.mp4` (records stand, only light turns on them).

## What we lit, and why


| Part | What it does | Why this part |
|---|---|---|
| The four records | They turn, with a sheen | They are made to turn, and there are four, which is enough to count agents |
| The lines behind the dog | Waves of light run outward | They are rings around its head, like sound |
| The small lamps on the desk | They shimmer | Small and bright, far from most text |

## The trick



## The approaches

| Approach | How it looks | Cost | Limits |
|---|---|---|---|
| **2. Regions by colour** | Good inside a region, useless alone | Nothing extra | The eyes' black: 581 pixels in the eyes, 1849 elsewhere. The yellow of the lid: 466 at the eye, 7448 elsewhere. The lamps' green: about half is elsewhere |
| **3. A mask baked in** (`mask.py`) | Good for a shape like the whole dog. 64x36 points look the same as 640x360, because the picture brings the detail | No difference we could measure up to 640x360 | Text grows from 2 kB to 111 kB. An OpenGL driver took 18 s to load 320x180; Ghostty showed all sizes within 10 s. Stay at 160x90 or less |
| **5. ph draws the picture** (`kitty.py`) | Any animation, real layers | Eyes only: 5% CPU, 10% GPU. The whole picture in 8 strengths: 8% CPU, 9% GPU, 529 MB against 158 MB for the still picture | Every resize sends it again. Nothing in ssh or tmux. It cannot make room round letters, because it does not know where they are |

We use 1 with a bit of 2: the iris only appears where the eye is black, and the lamps only where the desk is bright. Approach 3 is worth adding when a picture needs a shape that ovals cannot make.


## The picture says how the factory is doing

All of it comes from numbers the daemon sends already. Nothing in `src/` changed.

| What happens | What you see |
|---|---|
| Quiet | Eyes breathe in the theme's colours and follow you. The records stand |
| Agents work | One record turns for each, up to four. Waves run through the lines |
| One waits for you | Both eyes turn amber and look at its pane. They breathe for 6 s, then stay on |
| One is done, unseen | One green wave runs out from the dog, the eyes flash green (seen off screen only) |
| One failed | Red eyes |

**Useful or a gimmick?** Our opinion, from stills and clips, not from a day of work:

- **Amber eyes are useful.** It is the only sign in the middle of the window, and it points at the pane. It covers agents in other tabs too, but then the eyes have no pane to look at.
- **Records as a count are half useful.** You see "some work" or "all quiet" at once. Nobody will count them.
- **The green wave is short and pretty.** It is the one you miss if you look away. The green tab stays.
- **The lamps are decoration.** We would drop them first.

## Text stays readable

Within about two thirds of a row from any letter the light goes away. So it lives in the gaps, and in a pane full of text you hardly see it. Contrast of letters against what is right behind them, measured off screen in `preview.py` (higher is better; median, and the worst 1%):

| Scene | Plain picture | With light | With light, but no room for letters |
|---|---|---|---|
| A pane full of text, `glow=medium` | 10.10, worst 8.51 | 10.09, worst 8.45 | 9.83, worst 3.37 |
| The same, `glow=high` | 10.10, worst 8.51 | 10.09, worst 8.39 | 9.89, worst 2.13 |
| Three panes, the moment of the green wave | 9.69, worst 2.15 | 9.64, worst 2.14 | 9.16, worst 1.60 |

The 2.15 is there without us too. It is dim or dark coloured text, such as the theme's dark blue. While you select text the light is off, because the selection has to find the letters itself.

## Cost

CPU is a share of one core. GPU is our own Ghostty's GPU time as a share of the clock. 6 s each, one run, other work on the machine. GPU shares move by 10 points between runs, so read these as "about".

| | At rest | You are active | At rest, 2 agents work |
|---|---|---|---|
| ph | 0.8% / 0.7% | 10.6% / 9.4% | 10.1% / 9.6% |
| **ph and the picture** | **1.0% / 0.5%** | **9.3% / 8.9%** | **8.8% / 7.8%** |

- "You are active" was measured with `colours=always`, which draws the same 30 pictures a second.
- One frame off screen, chip at full speed: `phactory.glsl` 0.20 ms, this one 0.25 ms. More than half of ours is the room for letters (0.11 ms without it).
- It rests like the rest of the look. `colours=active` settles 5 s after your last key, `glow` sets the strength, `glow=off` switches it off. With `motion=off` the colours stand still (reasoned). A turning record follows the working mark, so it turns while an agent works.

## Another picture

1. Open `pick.html` in a browser, choose the picture, drag a box round each part, and save the text it writes. Nothing is sent anywhere. We checked this with an automated browser: five regions came out within a pixel or two, except the ring, which is approximate by design.
2. Run `make-shader.py regions.txt out.glsl opacity=0.14`.
3. Look at it with `WP_PICTURE=... WP_REGIONS=... ./play.sh`.

By hand we would guess 5 to 10 minutes for a picture like this one. We did not time a person. The list for this picture is 12 lines of coordinates.

Not every picture works. It needs dark and bright parts, and bright lines on dark ground work best. A photo will mostly get brighter patches (reasoned).

## Limits

- **A program's own dark ground.** A ground that is coloured and darker than 36 of 255 looks like picture to the shader, and is lit where a region is. A dark green behind a changed line can do that. Greys and anything brighter are safe (reasoned from the test in the shader).
- **It must know the opacity.** With another `background-image-opacity` than the one built in, letters and picture are confused. Above about 0.16, `phactory.glsl` also takes bright parts of the picture for letters in titles and tabs (reasoned; at 0.3 the panes looked right).
- **Only inside ph.** Other windows and plain shells show the picture as today.
- **A divider in the middle covers the nose.** With two panes side by side each has one eye. An eye under text goes out.
- **A record jumps back** when its agent stops, since the daemon does not send how far to fade it. With `t` in `play.sh` only the light turns, and then nothing jumps.
- **The waves cross the dog and the desk** too. A mask would fix it.

## Recommendation, and what it takes to build

Build eyes, records and waves as a setting that is off by default. Leave the lamps out. Pick between turning records and turning light after you have seen both.

- **The setting:** `ph look wallpaper=<regions file>` and `wallpaper=off`. Strength and rest come from `glow`, `colours` and `motion`, so no more settings.
- **The regions** live in a text file next to the picture, like `regions-dj.txt`, with the path of the picture and the opacity as two more lines.
- **Installing:** `ph look install` already owns `~/.ph/ghostty.conf`, which Ghostty reads last. It would add `background-image`, `background-image-opacity`, `background-image-fit` and one more `custom-shader` line before ours. An opacity set there wins over the theme (seen). So nobody edits a config, the shader always knows the right opacity, and `uninstall` gives back the picture of the theme.
- **Work:** about 60 lines of Rust to read the file and fill in the shader, 150 lines of shader, the check in `tools/shadercheck.py` for it, and workflows for the setting and the install. We guess half a day to a day of agent work. No new numbers from the daemon. Two would be nice later: how long ago an agent stopped, so a record can slow down, and which tab waits, so the eyes can look at it.


## Files


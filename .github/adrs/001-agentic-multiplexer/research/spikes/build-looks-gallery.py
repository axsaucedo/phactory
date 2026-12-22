#!/usr/bin/env python3
"""Regenerate looks-gallery.html from the media folders of the looks spikes.

Run from this folder after a spike adds clips: python3 build-looks-gallery.py
"""

GROUPS = [
    ("looks-native", "Our own window", "A prototype window on the same daemon. Every pane is a layer, moved with springs."),
    ("looks-cells", "Cells and graphics, no shader", "What the daemon can draw by itself."),
]

for g, title, desc in GROUPS:
    d = os.path.join(g, "media")
    fs = sorted(os.listdir(d)) if os.path.isdir(d) else []
    clips = [f for f in fs if f.endswith(".mp4")] + [f for f in fs if f.endswith((".jpg", ".png", ".gif"))]
    for f in clips:
        name = os.path.splitext(f)[0].replace("still-", "").replace("-", " ")
    if not clips:
        out.append("<p class=d>Nothing here yet.</p>")
    out.append("</div>")
print("wrote looks-gallery.html")

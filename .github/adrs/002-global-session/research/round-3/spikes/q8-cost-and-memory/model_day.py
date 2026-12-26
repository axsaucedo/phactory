from count import PRICE

START = 26100       # context of the very first request, his own settings and plugins left out
SCREEN = 2350       # one screen of 110 lines, read as a file
OPUS_MORE = 1.07    # the same 3 turns cost 2.14 times Sonnet, of which 2 is the price


    i, w, w5, r, o = (x / 1e6 for x in PRICE[top])
    more = OPUS_MORE if top != "sonnet" else 1
    c, usd, tokens = START + extra, (START + extra) * w, START + extra
    pauses = {round(turns * (k + 1) / (gaps + 1)) for k in range(gaps)}
    for t in range(1, turns + 1):
        n = screens / turns
        new = (GROWTH + n * (back if below else SCREEN)) * more
        if t in pauses:                      # more than an hour with no request: all of it is written again
            usd += c * (w - r)
        usd += REQUESTS * c * r + new * w + OUTPUT * more * o
        tokens += REQUESTS * c + new
        c += new
        if c > limit:
            usd += c * r + SUMMARY * o + COMPACTED * w
            c = COMPACTED + extra
    if below:
        p = [x / 1e6 for x in PRICE[below]]
    return usd, tokens, c

if __name__ == "__main__":
    print("assumed:", ASSUMED)
    row = lambda name, *a, **k: print(f"{name:62} {day(*a, **k)[0]:6.2f} usd  {day(*a, **k)[1] / 1e6:5.1f} M tokens read  ends at {day(*a, **k)[2] / 1000:4.0f}k")
    row("Opus for everything", "opus")
    row("Opus, Sonnet reads the screens", "opus", "sonnet")
    row("Opus, Haiku reads the screens", "opus", "haiku")
    row("  the same, compaction at 100k", "opus", "haiku", limit=100_000)
    row("  the same, and 13 of 25 events never wake it", "opus", "haiku", turns=27, limit=100_000)
    row("Opus for everything, compaction at 100k", "opus", limit=100_000)
    row("Fable for everything", "fable")
    row("Fable, Haiku reads the screens, compaction at 100k", "fable", "haiku", limit=100_000)
    row("Sonnet for everything", "sonnet")
    row("Opus for everything, no pause over an hour", "opus", gaps=0)
    row("Opus for everything, 40 screens and not 80", "opus", screens=40)
    row("Opus+Haiku, 100k, 40 screens", "opus", "haiku", screens=40, limit=100_000)
    row("Opus+Haiku, 100k, 5,000 tokens more standing", "opus", "haiku", limit=100_000, extra=5000)
    print("one night: the first turn of the next day writes the context again:", f"{29300 * 8 / 1e6:.2f} after a compaction, {200000 * 8 / 1e6:.2f} at 200k, on Opus")

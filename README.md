# GitHub Trending Scraper — Rust core + Python glue

Rewrite of the original BeautifulSoup scraper. The fetch-and-parse step now
runs in Rust (`reqwest` + `tokio` for concurrent HTTP, `scraper` for HTML),
called from Python through PyO3. Python still does what it's good at:
`pandas` for the DataFrame, CSV export, and the summary stats.

## Why bother

The original script hits 3 URLs sequentially with a 2s sleep between each —
Rust wouldn't speed that up meaningfully; the bottleneck was the network
and the deliberate pause, not parsing. This version fetches the 3 trending
periods **across 12 language filters** (39 pages total), concurrently,
bounded by a semaphore so it doesn't hammer GitHub. That's a workload big
enough for concurrency to actually matter, and it prints wall-clock time so
the win is measurable, not claimed.

## Build

You'll need the Rust toolchain (`rustup.rs` if you don't have it) and
`maturin`:

```bash
pip install maturin --break-system-packages
cd github-trending-rust
maturin develop --release
```

This compiles `src/lib.rs` into a `trending_core` module and installs it
into your active Python environment.

## Run

```bash
pip install pandas --break-system-packages
python3 main.py
```

Output: a timestamped CSV in the same folder, plus a console preview and
a top-5-languages breakdown — same shape as the original script's output.

## Notes / things to check on your end

- Built and reasoned through by hand — **not compiled in this session**
  (no Rust toolchain or network access in the sandbox that wrote this).
  Run `maturin develop` and fix whatever the compiler flags; PyO3/tokio/
  reqwest version mismatches are the most likely source of errors if any
  come up.
- `MAX_CONCURRENT` in `main.py` controls politeness. 8 is a reasonable
  default; push it up only if you're not worried about GitHub rate-limiting
  or blocking the User-Agent.
- C++ and C# are left out of `LANGUAGES` because their GitHub URL slugs
  need percent-encoding (`c%2B%2B`, `c%23`). Easy to add back if you want
  them — just pass the encoded slug as the string.
- GitHub's trending page markup isn't a stable API — if the CSS selectors
  in `lib.rs` start returning empty results, that's why. Same fragility
  the original script had, just now in Rust.

# How to Use Orbit (`orbit`)

**Orbit** is a terminal process monitor that replaces flat scrolling process tables with a live 2D Braille gravity field. Heavy RAM consumers appear as larger planets, high-CPU processes spin faster around the core with glowing halos and motion wakes, and child processes can orbit their parent as moons.

---

## Quick Start

Run Orbit with Cargo from this repository:

```bash
# Safe interactive demo (recommended first run)
cargo run -- --demo --sort mem --group-children

# Live view of all processes
cargo run

# Live view of only your own processes, sorted by CPU
cargo run -- --mine --sort cpu
```

To build an optimized binary and run it directly:

```bash
cargo build --release
./target/release/orbit --demo --sort mem --group-children
```

> **Note:** Make sure your terminal is at least **60×18** characters. If it is smaller, Orbit displays a resize prompt until you enlarge the window.

---

## Reading the Gravity Field

| Visual Cue | Meaning |
| --- | --- |
| **Planet size (radius)** | Memory usage (RSS), scaled logarithmically so large apps stand out from small daemons. |
| **Distance from center** | Impact rank under the active sort mode (`combined`, `mem`, `cpu`, or `io`). Higher-impact processes sit in the inner ring; idle ones drift in the outer belt. |
| **Orbital speed & wake** | CPU usage. Fast-moving processes (`≥ 15%` CPU) leave a trailing dot wake. |
| **Cyan / Teal / Amber / Crimson** | Heat tiers: `< 5%` cyan, `5–35%` teal, `35–75%` amber, `≥ --cpu-alert` crimson with a **pulsing halo**. |
| **Double-ring aura (magenta/accent)** | Heavy RAM consumer (`≥ --mem-alert`) when not already flagged as a CPU alert. |
| **Dotted tethers & orbiting moons** | Parent–child process groups when `--group-children` (`g`) is enabled. Collapsed parents show `name (+N)`. |
| **Corner reticle `[ ]`** | Currently targeted process body. |
| **Top bar `N HOT`** | Count of processes currently exceeding `--cpu-alert`. |

---

## CLI Options

```text
orbit [OPTIONS]
```

| Flag | Description | Default |
| --- | --- | --- |
| `-s, --sort <MODE>` | Primary gravity/ranking metric: `combined`, `mem`, `cpu`, `io` | `combined` |
| `-g, --group-children` | Cluster child processes as orbiting moons around their parent | off |
| `-l, --limit <N>` | Max number of bodies rendered (`1..=150`) | `60` |
| `-f, --filter <REGEX>` | Filter processes by name or command line regex | none |
| `-u, --user <NAME>` | Show only processes owned by a specific username | none |
| `--mine` | Show only processes owned by your current UID | off |
| `-i, --interval <MS>` | Telemetry polling interval in ms (min `100`) | `500` |
| `--fps <N>` | Target render FPS (`15..=60`) | `60` |
| `--cpu-alert <PCT>` | CPU% threshold for runaway crimson glow | `80.0` |
| `--mem-alert <PCT>` | RAM% threshold for heavy-planet aura | `15.0` |
| `--theme <THEME>` | Color palette: `solar`, `cyber`, `nord`, `mono` | `solar` |
| `--demo` | Run with synthetic processes (safe for testing and killing) | off |
| `-h, --help` | Print help | — |
| `-V, --version` | Print version | — |

### Common Invocations

```bash
# Watch ML/dev runtimes with child clustering
orbit --filter "python|node|ollama" --group-children

# Focus on high-CPU user processes with a lower alert threshold
orbit --sort cpu --cpu-alert 50 --mine

# Battery-friendly 30 FPS mode with Nord theme
orbit --fps 30 --theme nord
```

---

## Keyboard Controls

### Navigation & Targeting

| Key | Action |
| --- | --- |
| `Arrow keys` or `W` / `A` / `S` / `D` | Directional cone targeting — jump to the nearest process body in that direction |
| `Tab` | Jump to the next hottest body (sorted by the active metric) |
| `Shift+Tab` | Jump to the previous hottest body |
| `f` | Toggle camera follow mode (centers viewport on the selected body) |
| `+` / `=` | Zoom in |
| `-` | Zoom out |
| `0` | Reset zoom to `1.00x` |

### View & Filtering

| Key | Action |
| --- | --- |
| `p` or `Space` | Pause / resume physics motion (telemetry stays live) |
| `g` | Toggle parent–child moon clustering |
| `c` | Collapse / expand moons of the selected parent process |
| `o` | Cycle sort mode: `combined` → `mem` → `cpu` → `io` |
| `/` | Open inline regex filter (case-insensitive; `Enter` to apply, `Esc` to clear) |
| `?` | Toggle the Help & Legend modal |
| `q` or `Ctrl+C` | Quit immediately and restore the terminal |

> **Why `o` for sort?** `s` is bound to **Down** for `WASD` navigation, so `o` cycles sort mode without any key conflict.

### Inspector Drawer

| Key | Action |
| --- | --- |
| `i` or `Enter` | Open / close the Inspector Drawer for the targeted process |
| `]` | Focus the Inspector Drawer (highlighted border) |
| `Up` / `Down` or `j` | Scroll Open Ports & Open Files (while drawer is focused) |
| `[` or `Esc` | Return focus from the Inspector Drawer to the canvas |

The Inspector Drawer loads open network ports and open files asynchronously (`lsof` on macOS, `/proc` with `lsof` fallback on Linux) with a 500 ms timeout. If you inspect a restricted system/root process, Orbit displays:

```text
Restricted process (run with sudo to inspect ports/files).
```

### Terminating a Process

1. Target the process with `Arrows`/`WASD` or `Tab`.
2. Press `k` to open the **Terminate Process** confirmation modal.
3. Choose an action:
   - `y` — send **`SIGTERM`** (graceful shutdown)
   - `K` (uppercase) — send **`SIGKILL`** (force kill)
   - `n` or `Esc` — cancel

When a signal succeeds, Orbit plays a brief 450 ms ASCII supernova burst and removes the body.

**Built-in safety guards:**
- Orbit refuses to kill **PID ≤ 1** or **its own PID**.
- A red warning appears in the modal for `root`-owned or critical system processes (`launchd`, `systemd`, `init`, `WindowServer`, `kernel_task`).
- In `--demo` mode, killing a process only removes it from the simulation and never touches real OS processes.

---

## Configuration File (Optional)

You can set persistent defaults in `~/.config/orbit/config.toml` (or `$XDG_CONFIG_HOME/orbit/config.toml`). CLI flags always override values in the config file.

```toml
sort = "mem"
group_children = true
limit = 60
interval_ms = 500
fps = 60
cpu_alert = 80.0
mem_alert = 15.0
theme = "solar"
```

---

## Demo Mode Walkthrough

Launch the built-in sandbox to test every feature safely:

```bash
cargo run -- --demo --sort mem --group-children
```

1. Find the pulsing crimson **`python3`** worker (PID `48212`, ~96% CPU, ~3.2 GB RAM).
2. Press `i` to inspect its mock listening/established ports, open files, and live sparklines.
3. Press `k`, then `y` to send `SIGTERM` and watch the supernova burst.
4. Select **`Google Chrome`** and press `c` to collapse and re-expand its 12 renderer moons.
5. Press `/` and type `chrome|ollama` then `Enter` to test live filtering; press `/` then `Esc` to clear.

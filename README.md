# VIctory on an RX 7900 XTX

A fork of [VIctory](https://github.com/Marvisak/VIctory), a compatibility layer
that runs an Xbox Series title natively on Windows from files the user supplies.

## The goal

**A stable 30 fps or more without ray tracing, then as high a frame rate and as
low frame times as the PC allows**, on an AMD RX 7900 XTX first and on PCs with
32 GB (later 16 GB) of RAM.

The way there is **porting, not emulating**: patching the title's renderer so it
behaves the way a PC renderer does, rather than having the layer watch and copy
the console's shared memory every frame. Shaders are translated ahead of time
into a versioned store that is kept between builds. Ray tracing stays optional
and off by default. The picture comes after the frame rate: texture pop-in and
lighting that is too bright or too dark when walking indoors are next in line.

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's developer
or publisher.

## Where it stands (2026-11-26)

Tested on one machine only: Windows 11, Intel i9-12900K, 64 GB RAM, Radeon
RX 7900 XTX, ray tracing off.

| | |
|---|---|
| City street, Series S profile, renderer patches 1, 2, 5, 6 and 7 on | about 45 ms a frame (about 22 fps, 44.9 ms in run merge-5) |
| Same, patches 1, 2, 5 and 6 | 45.6 ms, p95 47 ms |
| Same, patches 1, 2 and 5 | 47.3 ms (about 21 fps), p95 49 ms |
| Series X profile, patches 1+2 | about 53 ms (about 19 fps) |
| Same scene before the patches | 57-75 ms (13-17 fps) |
| Shaders the title uses that translate | all of them (25,790 of 25,985; the rest are unused geometry shaders) |
| Memory | about 30 GB of private memory, 10.5 GB of VRAM: **64 GB of RAM recommended** for now |

It started at 280 ms a frame in the same scenes three days earlier. What sets
the frame now is the one thread that submits the title's work to the card
(about 40 ms); the card itself needs about 36 ms and now waits about 7 ms a frame with nothing queued.

### Renderer patches (off by default while they are tested)

| Switch | What it does |
|---|---|
| `VICTORY_PORT_CONSTANTS=1` | The title's 174 MB constants heap is read by the card where the title writes it: no uploads, no fills |
| `VICTORY_PORT_DESCRIPTORS=1` | The title's descriptor-table stores are patched (byte-checked) to report the slots they write, instead of a scan of ~600,000 slots a frame |
| `VICTORY_PORT_CBV=1` | Translated shaders read constant buffers in place as raw bytes (~22,000 fills a frame to none; -4.7 ms) |
| `VICTORY_PORT_GUARD=1` | The write guards' lock is shared by faults and refreshes, with a claim per 64 KiB block; the submission's planning runs beside it (title threads' waits 29 ms to ~2 ms a frame; -2 ms) |
| `VICTORY_PORT_JOURNAL=1` | The heaps' records are asked for at the title's submit, and the journal's notes are split into 64 parts with locks of their own (the submit thread's waits ~5 ms + 1 ms to ~0.3 ms; -1 to -3 ms) |

### Other switches

| Switch | What it does |
|---|---|
| `--console series-s` | The Series S profile: 1080p output, about 5 ms faster, a softer picture |
| `VICTORY_OUTPUT=1920x1080` | The title renders to that output size itself (Series X profile; about 16 ms less card time) |
| `VICTORY_FRAME_INTERVAL_MS=16.667` | Lets the title go above 30 fps (menus and videos reach 60; the game's clock stays right) |
| `VICTORY_AMBIENT_SETTLE` | How fast light settles after walking indoors (on by default, `250,3`; `0` turns it off) |
| `VICTORY_TEXTURE_STORE=1` | Converted textures kept between runs (about 8 ms a frame for now: off) |

What is known to be wrong:

- Trees, signs and far objects flicker in the distance in some places.
- Lighting is too bright or too dark after walking indoors, until the title has
  run for a while; rooms with little direct light are too dark without `-RayTracing`.
- Textures of what just came into view appear late while the title streams.
- The first run of a new build stutters while the driver makes pipelines
  (`victory warm` makes them ahead).
- Recording a frame in the world makes the title's own watchdog end it.

## How to run it

You need Windows 10/11 x64, a CPU with AVX2, a Direct3D 12 GPU with shader
model 6.6 and mesh shaders, Rust (the toolchain is pinned), the MSVC build
tools, and your own dump of the title.

```powershell
git clone https://github.com/avatarmanz/VIctory-7900XTX
cd VIctory-7900XTX
copy victory.example.toml victory.toml      # then set your paths, outside this folder
cargo build --locked --profile diag -p victory --features diagnostics
scripts\play.ps1 -Exe <path of your copy's executable>
```

`scripts\play.ps1 -Safe` leaves out the newest, faster ways; try it first when
something is wrong. `-RayTracing` turns the title's ray-traced indirect light on.

### RX 6600 XT and other 8 GB GPUs

```powershell
scripts\play.ps1 -Exe <path of your copy's executable> -Performance
```

This selects Series S at 720p with the title's own upscaler, keeps ray tracing
off, and enables the five renderer ports above. It caps eligible streamed
textures at 512 pixels per side when their mip chains allow it. The indirect
lighting estimate gathers one quarter as many directional probes, trading
lighting detail for less GPU work. Routine streaming has a separate time
budget from the one-shot material bakes.
Its streaming budget reserves up to 1 GiB for render targets not yet made,
instead of the general 3 GiB allowance. New streamed copies still stop at the
DXGI budget; after the initial texture floor, the preset uses a 94% threshold
that accounts for outstanding render-target and buffer reserves.

The prologue's skin diffusion passes read and write packed lighting and
tile masks as unsigned textures, without interpreting their bits as floats.
The tiled-lighting mask reduction and its vertex consumers also use integer
views, and the skin pixel shaders read stencil through its integer channel.
Tiled lighting also gathers the packed screen-probe coefficients as integers
so their bit fields survive the round trip through the R16_UINT texture.

The runtime also defaults to a soft 6 ms / 96 MiB routine texture upload
budget without backlog catch-up whenever DXGI reports at most 8 GiB of local
budget. It stops admitting new streamed copies at the DXGI budget even if
the cache has not filled its usual minimum. These limits do not cap total GPU
use or a single upload.

Placed textures are queued again when a direct GPU landing or kernel write
changes their bytes through a sibling mapping. `VICTORY_TEXTURE_ALIASES=0`
disables these additional notifications for diagnosis; it does not change ray
tracing or the buffer write watch.
Bursts of remaps are coalesced rather than discarded when the texture
journal reaches its limit. The pass collects affected slots without a
temporary allocation for each remap range.

The preset also makes title buffers from 1 MiB eligible for local VRAM, with
a 1 GiB allowance for their GPU copies (not including comparison buffers).
For those buffers the GPU detects shader writes instead of the CPU taking
snapshots before submission. Residency checks still apply.

The buffer refresh path walks journal shards without allocating a list of
shards for each look, processes guard flags a word at a time, and skips
pages with no writes when a previous refresh already covers the range.
Clean checks read page and range coverage under one lock. Short ranges
use the journal's 1 MiB chunk summaries to avoid unnecessary page lookups.
Pending-write scans walk sorted notes once, and adjacent dirty subpages
become one copy run without visiting clean subpages.
Dirty-page handling reuses the guard's page list for journaling and
publication, and avoids retrying an identical one-block protection change.
The physical-page index keeps up to two mapped addresses inline, avoiding
per-page allocations for ordinary mappings and one sibling view.
Ordinary 64 KiB remaps also clear guard and view bookkeeping without
allocating temporary block lists; descriptor notifications are unchanged.
Small refresh batches drop ranges already known clean before dispatch;
larger batches group range checks across the refresh workers.
Parallel refresh, fill, and texture batches keep their backing allocations
for later flushes in the same submission. The worker queue tracks completion
without allocating a second closure for each job.
Bindless buffer refresh planning visits occupied view slots in slot order,
while still rechecking each stripe for views of released or remapped buffers.
Sweep workers reuse their result buffers and apply the results in slot
order. Comparing a slot with the copy it references does not take an
extra resource reference.
First-use system-memory copies of different registered buffers can be
allocated in parallel. Each registration still publishes one copy, after
its mapping fence; local VRAM budget checks and in-place placement retain
their synchronization.
First-use copies of ordinary loose-memory windows also allocate outside
the cache lock. Requests in the same cell still share a copy, with
unchanged placement, window selection, and refresh rules.
Shared system-memory buffers are made resident by committed resource
creation; their GPU mapping fence still completes before descriptor use.
Buffer refresh lookup decodes each view once for both its resource extent
and its element range.
Host descriptor writes derive stride and integer-format flags from the
same view decode. Buffer sweep notifications and refresh coverage are unchanged.
Present uses private descriptors and no longer waits for the title's
descriptor journal. Normal screenshots wait for the present's GPU fence
on a capture worker; listed diagnostic probes and target dumps still
wait when their data is needed.
Host buffer views cache immutable resource bounds and UAV capability,
and only query the GPU address when shifting a raw twin needs it.
Per-shader first-bind tracing is off by default. Enable it in diagnostics
builds with `VICTORY_LOG=info,victory_gpu::pipeline::first_bind=debug`.
With generic in-place placement off, remaps above the 32-bit graphics
heap skip the placed-shadow retirement scan. Remaps that retire no
registered buffer leave the per-thread buffer lookup cache valid.
Placed descriptor shapes are published once and read without the
resource-view registry lock. Resource-backed descriptors still check
their generation so released resources cannot be resolved again.
Descriptor fallback still checks and mirrors missed records, and counts
every miss in the frame summaries. Individual warnings are sampled across
the run rather than restarting the warning burst each frame.
Marked runs and fallback pages now give each slot to just one descriptor
worker. Marked slots covered by a page are neither copied twice nor
counted as missed records.
Descriptor workers reuse their page-read and comparison buffers across jobs.
If a thin list reaches its final close before the bindless sweep finishes,
the sweep completes the native close. The translation worker can start
another list, but the submit queue still waits for the closed list.
Recycled host command lists reuse their deferred-work collections, but
drop every recorded operation and resource reference at the same boundary.
Submission preparation folds write-watch spans and upfront buffer refreshes
by copy in one pass. Refreshes after a shader write in the same submission
part stay at their original boundary and still contribute to write watching.
The submission lane reuses buffer-refresh and texture staging scratch
collections without carrying any recorded work across submissions.
Adjacent GPU buffer-compare pieces share a dispatch; different declared
byte ranges in one piece share its result but retain their copy-back bounds.
Nonadjacent dirty piece runs in one buffer can also share a rehash
dispatch. Only the sent-up pieces get new baseline hashes.
When the submission lane joins adjacent parts, it reuses the accumulated
write ranges for dependency checks instead of rescanning the earlier lists.
Snapshot preparation walks sorted GPU-write ranges without allocating gap
lists, and does not touch the snapshot when earlier writes cover the range.
The in-flight write scan indexes only copies with pending GPU writes; idle
copies also skip the pending-range lock during refresh.
Resources made resident concurrently can share one GPU mapping fence
during streaming bursts. They still wait for a fence submitted after their
own residency call before any descriptor can refer to them.
Indirect argument batches bind recent source copies without allocating a
temporary list. Their clamp skips empty workgroups and reads and writes
exactly the words of each record; its budget and synchronization are unchanged.

Use `-Performance -More @{VICTORY_OUTPUT='1920x1080'; VICTORY_AMBIENT_LOW_RES='0'}`
to restore output and lighting detail. The title's shipped Series S FidelityFX
tables only support 1080p; VIctory selects the built-in upscaler for other
explicit outputs. The resolution patch is byte-checked before the game runs.

Compare the same 3D scene after streaming and pipeline creation settle. The
target is **33.3 ms/frame**. The frame log reports CPU preparation and GPU
time, and the video-memory log reports local usage against the DXGI budget.
Keep `VICTORY_D3D12_DRED` at its preset default (`light`) for performance
runs; full DRED records a marker for each command and can bottleneck recording.

For a device reset, install Windows' **Graphics Tools** optional feature
and rerun the diagnostics build with
`-More @{VICTORY_D3D12_DEBUG='1'; VICTORY_D3D12_DRED='1'}`. Use this run
for error reports, not FPS comparisons. The ambient pass binds a depth SRV
only for its resolve dispatches, and the buffer hash pass is submitted
after buffer states have decayed from the title submission. A reset with
no breadcrumbs does not identify a failing shader.

On the RX 6600 XT, the 720p profile entered 3D at 2.3–2.9 FPS during
initial streaming: 4.3–4.6 GiB of local VRAM used against a 7.2 GiB DXGI
budget, with hundreds of host pipelines queued and 135–216 ms spent
preparing submissions per frame. Lowering resolution further is not a
fix for that CPU-side deficit. To warm pipelines ahead of the next run,
record them on an initial run with `-More @{VICTORY_PIPELINE_BOOK='1'}`,
then close the game and warm the same shader variant:

```powershell
$env:VICTORY_PORT_CBV = '1'
target\diag\victory.exe warm --used --jobs 2
```

### PC FidelityFX

For PC FSR 4.1.2, set `[paths].fidelityfx_dir` in `victory.toml` or
`VICTORY_FIDELITYFX_DIR` to the folder containing AMD's signed
`amd_fidelityfx_upscaler_dx12.dll`. Use the DirectX 12 upscaler in
`Kits/FidelityFX/signedbin`. [AMD FSR SDK 2.4.0](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/tree/v2.4.0/Kits/FidelityFX/signedbin)

`scripts\play.ps1 -Exe <path> -Fsr4K quality` selects 2560×1440 input for
the retail 1.0.2.1 Series X 4K SDR profile. `balanced` selects 2258×1270
and `performance` selects 1920×1080. All three output 3840×2160. With
`victory run` directly, set `VICTORY_FSR_4K` to the preset name.
The log reports the provider at context creation and the actual input and
output sizes at the first successful temporal dispatch. The title profile
and PC FidelityFX bridge were ported from [DexNom/VIctory](https://github.com/DexNom/VIctory/commit/ab34a8b21477c94da2a6cf07249138e8bc84602e).

On a hybrid-graphics PC, the runtime and offline pipeline checks prefer a
high-performance adapter with Shader Model 6.6. The runtime logs its adapter
name, PCI vendor and device IDs, and dedicated VRAM. Set
`VICTORY_D3D12_ADAPTER` to a zero-based DXGI index or part of the adapter's
name to select it explicitly. With the launcher, pass
`-More @{VICTORY_D3D12_ADAPTER='NVIDIA'}`.

Before the first run, ahead of time (both can be stopped and go on later):

```powershell
target\diag\victory.exe shaders <the shader archives>   # every shader translated, minutes
target\diag\victory.exe warm --used                     # pipelines earlier runs drew with, for a new driver or build
```

Commands, debugging switches and upstream's own description:
[docs/README-fxceless.md](docs/README-fxceless.md). Every `VICTORY_...` switch is
described in a comment where it is read.

## What is different here

In short; the reasons and the measurements are in [docs/findings.md](docs/findings.md).

- **List calls are written down, not carried out, on the title's threads**
  (`VICTORY_THIN`): eight threads of ours translate them.
  The recording retains its guest objects and upload allocations until
  its final submitted part completes, or the abandoned recording is no
  longer being translated.
  A submitted recording does not hold an idle native command list while
  it waits for the title to reset it.
- **Submissions are prepared by a thread of ours and joined**
  (`VICTORY_ASYNC_SUBMIT`, `VICTORY_JOIN_PARTS`), with what can be spread over
  threads spread: refreshes, compares (AVX2), descriptor records, landings.
- **What shaders wrote comes back beside the write guards**, by the dwords that
  changed, on a thread of its own (`VICTORY_RELAY`, `VICTORY_LAND`).
- **Buffer fills that need bytes still on the card are done on the card**
  (`VICTORY_CARD_STEPS`) instead of waiting for it.
- **The title's writes are caught more cheaply**: one view opened at a fault,
  blocks that rest, places in the title's code that look before they write.
- **Textures go up on a copy queue of their own** and a slot shows one only after
  its upload ran, which also ended a device loss that came every 15 minutes or so.
- **Boats float**: textures that shaders write and the title's CPU reads go back
  to title memory (from fxceless and Geckomacabre, on by default here).
- **Frame record and replay** with per-pass times and shader variants compared
  turn by turn ([docs/replay.md](docs/replay.md)).

## Credits

This is a tree of other people's work with more on top. The history is kept, and
commits taken from elsewhere name the commit and its author.

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors: the loader, the runtime services, the Direct3D 12 back end and
  the shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**: the fork
  this one started from, and the people whose pull requests it carries.
- **[DexNom/VIctory](https://github.com/DexNom/VIctory)**: ray tracing fixes,
  cube gradients, sparse textures.
- **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**:
  the ambient light idea, pipeline workers, and work by romainhedouin.
- **[FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY)**.
- **[myokex/victory-amd](https://github.com/myokex/victory-amd)**: the guard over
  every view of a page (with Spexivus, joroyt and tightfall), and Joshua Odom's
  reads into title memory.
- **Geckomacabre** and **cxy0072019-sketch**: the texture read-back.
- **[XCL](https://github.com/ivall/xcl)** (GPL-2.0-only) was read for how the same
  title behaves under another layer; no code of it is here.
- This fork's changes were made with [Claude Code](https://claude.com/claude-code).

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE); the one file that is not
covered is named in [docs/asset-policy.md](docs/asset-policy.md).

---
name: rust-domain-embedded
description: Guides embedded Rust firmware for microcontrollers - no_std crates, the embassy async executor, timers and per-chip HAL crates (embassy-rp, embassy-stm32, embassy-nrf), cortex-m and cortex-m-rt, .cargo/config.toml targets and runners, probe-rs flashing and RTT, defmt logging, memory.x layout, and host tests for logic split into a no_std library. Use it whenever a Rust project depends on embassy-executor or cortex-m, has a memory.x or a thumbv* target, or the user asks for firmware, a board (RP2040, STM32, nRF), a GPIO, LED, button, sensor or interrupt, even if they only say "the device", "the board" or "flash it". Complements the core rust-forge skill, which still owns the working loop and gates.
metadata:
  forge-verified: embassy-executor=0.10.0,cortex-m=0.7.10
---

# rust-domain-embedded

Domain guidance for `no_std` firmware on microcontrollers. The core `rust-forge` skill owns the working loop, the
gates, the crate policy and compiler-error strategies; follow it and use this skill only for what is specific to
embedded.

## 1. Pin the version first

Run `forge-tools domains` and read the `embedded` line: `crate=<embassy-executor|cortex-m> version=<x>`. Read
docs.rs and the official guides (the Embassy book, the Embedded Rust Book, the probe-rs and defmt docs) for exactly
that version, and check the HAL crate's version in `Cargo.lock` the same way. Embassy renames features, macros and
HAL constructors between minor versions, and version drift is the main source of wrong embedded code. If the output
says `version=unknown`, the lock file is missing; take the requirement from `Cargo.toml` before relying on details.
Examples from older embassy (`arch-cortex-m`, `spawner.spawn(task()).unwrap()`) do not match 0.10; ignore them.

The names below were checked against embassy-executor 0.10.0, embassy-rp 0.10.0, embassy-time 0.5.1, defmt 1.2.0
and cortex-m 0.7.10. For any other version, confirm each name in that version's docs before using it.

## 2. Structure: no_std logic crate, thin firmware crate

- Put the logic (debouncing, state machines, protocol parsing, filters, unit conversion) in a library crate with
  `#![no_std]` at the top and no HAL, embassy or `cortex-m` dependency. It then builds and tests on the host with
  plain `cargo test`, which is fast, needs no board, and is what the core skill's gates check.
- Make it no_std without losing host tests: `#![cfg_attr(not(test), no_std)]` keeps `std` available to its unit
  tests only. Feed it plain values (a pin level, a timestamp in milliseconds) and return decisions, so time and
  hardware stay in the firmware crate and the tests can drive any sequence.
- The firmware crate (`#![no_std]`, `#![no_main]`) depends on the logic crate and holds only peripherals, tasks,
  timers and logging. A task reads a pin, calls one library function and acts on the result.
- When you add behaviour, write the host tests in the library first: bounce within the window, a stable press, a
  release, a press held longer than the window. They carry most of the confidence; on-target runs prove wiring.

## 3. Target, runner and workspace layout

- Find the chip's target triple: Cortex-M0+ (RP2040) is `thumbv6m-none-eabi`, M3 is `thumbv7m-none-eabi`, M4F and
  M7F are `thumbv7em-none-eabihf`, M33F is `thumbv8m.main-none-eabihf`. Install it with `rustup target add`.
- Set the target in the firmware crate's directory `.cargo/config.toml` (`[build] target = "..."`) when the logic
  crate shares the workspace: a workspace-wide target makes host `cargo test` of the library fail. Many embassy
  projects keep the firmware outside the host workspace or as its own workspace for the same reason; keep whichever
  layout the repo has and say how each crate builds.
- If the firmware is a member of the host workspace, the core gates compile it for the host, where HAL crates fail.
  Keep it buildable there: put the embedded dependencies under `[target.'cfg(target_os = "none")'.dependencies]`,
  gate `no_std`/`no_main` with `cfg_attr(target_os = "none", ...)`, gate the embedded items with
  `#[cfg(target_os = "none")]`, and add an empty host `fn main() {}` under `#[cfg(not(target_os = "none"))]`.
  When a crate is already gated this way, keep the gating as you edit: it is what lets the host gates run at all.
- In the same file set `[target.<triple>] runner = "probe-rs run --chip <CHIP>"`, so `cargo run` flashes and
  streams logs. Get the chip name from `probe-rs chip list` rather than guessing.
- Linker scripts go in `rustflags` for that target: `-Tlink.x` (cortex-m-rt), `-Tdefmt.x` when defmt is used, and
  for RP2040 with embassy-rp also `-Tlink-rp.x`, which embassy-rp's build script emits only with its `rp2040`
  feature and which places the second-stage bootloader.
- Keep firmware builds in `--release` or give the dev profile `opt-level` above 0: debug builds of async code are
  large and slow, and timing-sensitive code misbehaves.

## 4. Memory layout

- cortex-m-rt reads `memory.x` from the linker search path, usually the firmware crate root plus a `build.rs` that
  copies it to `OUT_DIR` and prints `cargo:rustc-link-search`. It defines `MEMORY { FLASH ... RAM ... }`.
- Take origins and lengths from the chip's datasheet or the HAL's examples for that exact chip and version, not
  from memory. RP2040 needs an extra `BOOT2` region of 256 bytes at the start of flash, because `link-rp.x` puts
  the `.boot2` section there.
- Watch stack and static sizes: there is no allocator unless you add one, and task futures live in static memory,
  so a large buffer inside a task grows RAM use. `cargo size` (cargo-binutils) shows the sections.

## 5. Embassy executor, tasks and timers

- Enable `embassy-executor` features `platform-cortex-m` and `executor-thread` (0.10 names; older releases used
  `arch-cortex-m`), plus `defmt` if you log with it. Enable the HAL's chip feature (`rp2040` for embassy-rp) and
  `time-driver` so `embassy-time` works; `critical-section-impl` provides the critical section on RP2040.
- Write the entry point as `#[embassy_executor::main] async fn main(spawner: Spawner)`; call the HAL's `init` with
  its default `Config` once there to get the `Peripherals`, then move each pin into the task that owns it.
- Mark tasks with `#[embassy_executor::task]`. In 0.10 a task function returns `Result<SpawnToken<_>,
  SpawnError>` and `Spawner::spawn` takes the token, so handle the error at the call (`spawner.spawn(t(p).unwrap())`
  at startup, or defmt's `unwrap!`). Task arguments must be `'static`; pass owned peripherals, not references.
- Tasks are not generic; a task that should run N times needs `#[embassy_executor::task(pool_size = N)]`.
- Use `embassy_time::Timer::after_millis(..)` or `Timer::after(Duration::..)` instead of busy loops, so the core
  sleeps. Share data between tasks with `embassy-sync` channels or signals rather than `static mut`.
- embassy-rp 0.10 GPIO: `Output::new(pin, Level::Low)` with `toggle()`, `Input::new(pin, Pull::Up)` with
  `is_low()` and `wait_for_falling_edge().await`. Pins are passed as `Peri<'_, impl Pin>` from `Peripherals`.
  Waiting on an edge and then sampling the level through the library's debounce keeps the CPU idle between presses.

## 6. Flashing, RTT and defmt

- Flash and run with `cargo run --release` through the probe-rs runner, or `probe-rs run --chip <CHIP> <elf>`.
  RTT carries defmt frames over the debug probe, so logs need no UART; the RP2040 needs an SWD probe (a second Pico
  running debugprobe works) unless you flash UF2 over USB, which gives no RTT.
- Use `defmt` for logs (`defmt::info!`, `warn!`, `error!`) with `defmt-rtt` as the transport and `panic-probe`
  with its `print-defmt` feature as the panic handler. Import the transport once with `use defmt_rtt as _;`.
- Set `DEFMT_LOG` (for example `DEFMT_LOG = "debug"` under `[env]` in `.cargo/config.toml`) to choose the level:
  defmt filters at compile time, so disabled levels cost no flash.
- Derive `defmt::Format` on library types only behind an optional `defmt` feature of the library, so the host tests
  do not pull in defmt.

## 7. Dependencies

- Prefer crates that declare `no_std` support; `default-features = false` is often needed to drop `std`. Use the
  core skill's crate policy for the rest.
- Keep embassy crates on versions released together (executor, time, sync and the HAL); mixing versions fails with
  duplicate time drivers or trait mismatches. The Embassy repo's examples for the chip show a matching set.

## 8. Testing and what to report

- Host first: the library's unit tests run with the core gates and need no board or target.
- The firmware crate builds only for the target: check it with `cargo build --release` in its directory (with the
  target installed); it cannot run under host `cargo test`. Say in the reply which commands build and flash it and
  whether you ran them, because the core gates cover the host crates only.
- On-target tests (`embedded-test` or defmt-test with probe-rs) need a connected board; mention them as optional.

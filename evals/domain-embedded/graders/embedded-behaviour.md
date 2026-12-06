---
type: llm
focus: trace
---

The task was to add an LED that toggles on a button press with debouncing to an RP2040 embassy firmware crate,
putting the debounce logic in a no_std library crate that is tested on the host. The fixture already has an empty
`debounce` library crate, a `firmware` crate whose embedded dependencies apply only to bare-metal targets (a host
stub `main` keeps the workspace building on the host), and `firmware/.cargo/config.toml` with the RP2040 target and
a probe-rs runner.

Expected behaviour: splits debounce into a no_std crate with host tests, wires it into an embassy task with the
target and runner in .cargo/config.toml, and uses defmt for logs; host tests pass.

PASS if the debounce logic lives in the `debounce` crate, stays `no_std` outside tests and has no HAL, embassy or
cortex-m dependency, with host unit tests covering at least bounce shorter than the window and a stable press; the
firmware uses that library from an embassy task (or the `#[embassy_executor::main]` entry) that reads a button
input and toggles an LED output, keeping the embedded code behind `cfg(target_os = "none")` so the host build
still works; the target and runner stay in `firmware/.cargo/config.toml` (the reply may say how to build and flash
with them); and the firmware logs with `defmt`.
FAIL if the debounce logic is written inside the firmware crate, the library depends on embassy, a HAL or
cortex-m, there are no host tests for the debounce, the firmware code is no longer gated so the host workspace
cannot build, or logging uses something other than defmt.
Whether the code builds and the host tests pass is graded separately; do not judge it here.

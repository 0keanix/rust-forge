---
tags: [domain, embedded]
max_turns: 60
timeout_seconds: 1500
allowed_tools: [Read, Glob, Grep, Skill, Agent, Bash, Edit, Write]
append_system_prompt: >-
  In this environment Bash commands run in a sandbox where cargo and rustc cannot run, and no board or debug probe
  is connected. The plugin's hooks run outside it: after each edit you get compiler diagnostics, and when you stop
  the full gates run and report failures. Rely on them instead of running cargo yourself.
---

This repo targets an RP2040 with embassy. Add an LED that toggles on a button press with debouncing, putting the debounce logic in a no_std library crate that is tested on the host.

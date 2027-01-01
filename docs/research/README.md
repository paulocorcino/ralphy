# Research

Retained papers, analyses, and experiments provide historical context. Their
claims reflect their sources and recorded environments; they are not current
instructions or verification of the current implementation.

## Papers and analyses

- [LLMLOOP: iterative feedback for code and tests](2603.23613v1.md)
- [AUTOMEM: learning memory as a cognitive skill](2607.01224v1.md),
  [extraction metadata](2607.01224v1_manifest.json), and
  [analysis against Ralphy](automem-vs-ralphy.md)
- [Loop Engineering](Loop-Engineering-IEEE.md) and
  [analysis against Ralphy](loop-engineering-vs-ralphy.md)
- [Agent squads: the foundations](agent-squads-foundations-2026-10-11.md)
  (decisions G1–G16 and the fact spikes)
- [Idle consoles: process supervision, safe freeze, timeout theory, 2026-11-15](idle-console-supervision-research-2026-11-15.md)
  (web research for ADR-0083)
- [Chromium process management, 2026-11-15](chromium-process-management-research-2026-11-15.md)
  (launcher, Task Manager, Performance Manager; reference for ADR-0083)
- [Process checkpoint and restore for idle consoles, 2026-11-15](process-checkpoint-restore-research-2026-11-15.md)
  (CRIU, DMTCP, VM snapshots, `memory.reclaim`; a third state for ADR-0083)

## Historical experiments

- Adapter spikes: [Copilot](copilot-cli-adapter-spike.md),
  [Cursor](cursor-cli-adapter-spike.md), [Gemini](gemini-cli-adapter-spike.md),
  [Grok Build](grok-build-adapter-spike.md), and
  [Kimi](kimi-cli-adapter-spike.md). These are experiment records, not a
  supported-adapter inventory.
- [Effort vocabulary probes](effort-vocabulary-probes.md)
- [Sealed secrets spike, 2026-12-24](sealed-secrets-spike-0109.md)
  (the OS protection of the store key on each platform; ADR-0109)
- [Peer key spike, 2026-12-24](peer-key-spike-2026-12-24.md)
  (giving `ssh` a peer key with a passphrase through an askpass helper or an agent)
- [Claude Code hook probes, 2026-10-28](claude-hook-probes-2026-10-28.md)
- [An HTML file with scripts, served by a route: probe of 2026-11-15](html-script-preview-probe-2026-11-15.md)
- [Note editor experiment, 2026-09-22](spike-note-editor-2026-09-22.md)
- [Raw live captures](../spike/live/)

`plan_friction/` is optional, ignored local data. It is not required to read
these documents or work on the repository.

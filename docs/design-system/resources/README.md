# Resources view: the approved mockup

The screenshots of the mockup for the load of each machine (ADR-0107),
approved by the operator on 2026-12-20. They show the layout and the
states the view must have. They are not a pixel contract: the view is
built from the components of [DESIGN-SYSTEM.md](../../DESIGN-SYSTEM.md),
and a new component gets its entry there first. The numbers are made up.

| File | What it shows |
| --- | --- |
| `01-header-meters.png` | the CPU and memory meter in the header of each machine in the Projects tree; a disconnected peer shows no meter |
| `02-summary.png` | the load summary under a header: CPU, memory, the fullest disk, network, GPU, and "Expand". Since 2026-12-26 it shows up to three disks |
| `03-performance.png` | the Resources tab, Performance: items on the left, the large chart of the selected item, its numbers |
| `04-performance-24h.png` | the same chart over 24 hours: the mean and the peak of each minute |
| `05-top-consumers.png` | Top consumers: the 10 heaviest, with "Belongs to" (console, engine container, operating system service, or "—") |
| `06-ports.png` | Ports: listening TCP ports, where they listen, who they belong to, and "Open" |
| `07-detached.png` | the tab detached into a popup window that shows the same tab |

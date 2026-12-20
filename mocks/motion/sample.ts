// A single project ties the desk, file tree, board and run together.
export const project = "studio/atlas";
export const since = (seconds: number) => new Date(Date.now() - seconds * 1000).toISOString();
export const head = { kind: "branch", name: "main" };
export const repos = [project, "studio/atlas-docs", "studio/telemetry"].map((id) => ({
  id,
  project: id,
  name: id.split("/")[1],
  path: "/work/" + id,
  root: "/work/" + id,
  head,
  reachable: true,
  branch: head.name,
  dirty: id === project,
  remote: null,
}));

export const files = new Map([
  [
    "README.md",
    `# Atlas

Atlas turns field observations into a searchable catalogue. Each observation has a
station, a timestamp and a short note.

## Exporting data

Run **atlas export** to write the current selection to a CSV file.
The first line contains the column names.

| Station | Region | Samples |
| --- | --- | ---: |
| Itaparica | Bahia | 128 |
| Itacaré | Bahia | 64 |
| Maragogi | Alagoas | 48 |

## Working offline

Record a sample locally. Sync when the station reconnects.`,
  ],
  ["CHANGELOG.md", "# Changes\n\n## 0.8\n\n- Added CSV export.\n- Added a station filter."],
  [
    "docs/export.md",
    `# CSV exports

Export observations for a single station or for the whole catalogue.

## Example

    atlas export --station itacare > samples.csv

## Fields

- **station** is the station identifier.
- **time** is the observation time in UTC.
- **note** is free text. Quoted fields preserve commas and line breaks.`,
  ],
  ["docs/stations.md", "# Stations\n\nOne station can have many observations."],
  ["docs/field-guide.md", "# Field guide\n\nRecord the station before the first sample."],
  [
    "src/export.rs",
    `pub fn quote(field: &str) -> String {
    if field.contains([',', '"', '\\r', '\\n']) {
        return format!(r#""{}""#, field.replace('"', r#""""#));
    }
    field.to_owned()
}`,
  ],
  ["src/lib.rs", "pub mod export;"],
  ["src/main.rs", 'mod export;\n\nfn main() {\n    println!("Atlas");\n}'],
  ["src/station.rs", "pub struct Station {\n    pub name: String,\n}"],
  [
    "tests/export.rs",
    `use atlas::export::quote;

#[test]
fn commas() {
    assert_eq!(quote("wind, rain"), r#""wind, rain""#);
}

#[test]
fn quotes() {
    assert_eq!(quote(r#"a "note""#), r#""a ""note""""#);
}

#[test]
fn plain_text() {
    assert_eq!(quote("blue sky"), "blue sky");
}

#[test]
fn empty_fields() {
    assert_eq!(quote(""), "");
}`,
  ],
  ["Cargo.toml", '[package]\nname = "atlas"\nversion = "0.8.0"\nedition = "2024"'],
  [".gitignore", "/target\n*.csv"],
]);

export function entries(folder: string) {
  const prefix = folder ? folder + "/" : "";
  const level = new Map<string, boolean>();
  for (const key of files.keys()) {
    if (!key.startsWith(prefix)) continue;
    const [name, child] = key.slice(prefix.length).split("/");
    level.set(name, child !== undefined);
  }
  return [...level]
    .map(([name, dir]) => ({ name, dir }))
    .sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name));
}

const agent = "ready-for-agent";
const human = "ready-for-human";
function issue(number: number, title: string, labels: string[], body: string) {
  return {
    number,
    title,
    labels,
    body,
    assignees: [],
    blocked_by: [],
    comments: [],
    state: number <= 71 ? "closed" : "open",
    reason: number <= 71 ? "completed" : null,
    created: since((85 - number) * 86400),
    updated: since((85 - number) * 1800),
  };
}
export const issues = [
  issue(80, "Save recent station filters", ["enhancement"], "Remember the last five stations."),
  issue(79, "Show the number of samples", [], "Show the total for the current region."),
  issue(78, "Handle missing coordinates", ["bug"], "Skip stations with no location on the map."),
  issue(77, "Choose a time zone for exports", [human], "Confirm which time zone to print."),
  issue(76, "Review the field guide", [human], "Check the sample form with a field team."),
  issue(75, "Add a station filter to export", ["enhancement"], "Accept a station name or ID."),
  issue(74, "Keep the column order stable", [agent], "Match the header to the sample table."),
  issue(73, "Document CSV exports", [agent], "Describe the command, the fields and quoting."),
  issue(
    72,
    "Escape CSV fields",
    [agent, "bug"],
    "A note with a comma creates an extra column.\n\n## Acceptance criteria\n\n" +
      "- Quote fields with commas.\n- Escape double quotes.\n- Test a note with a line break.",
  ),
  issue(71, "Add the export command", [], "Write all observations to standard output."),
  issue(70, "Import station metadata", [], "Read the station names at startup."),
  issue(69, "Sort stations by name", [], "Sort the station list in the selector."),
];
export const labels = [...new Set(issues.flatMap((row) => row.labels))].map((name) => ({ name }));
export function assignReady(ready: boolean) {
  const issue = issues.find((row) => row.number === 80);
  if (issue) issue.labels = ready ? ["enhancement", agent] : ["enhancement"];
}

export const queue = [71, 72, 73, 74];
const started = since(426);
export function snapshot(active: number, state: string) {
  const steps =
    active === 72
      ? ["Quote fields with commas", "Escape double quotes", "Run the export tests"]
      : ["Add a command example", "Describe the CSV fields", "Check the examples"];
  return {
    v: 1,
    runid: "20261220-104208",
    repo: project,
    title: "CSV export",
    plan_path: state === "planning" ? "" : ".ralphy/plan.md",
    branch: "main",
    plan_agent: "codex",
    exec_agent: "codex",
    started_at: started,
    queue: { order: queue, total: queue.length },
    issues: queue.map((number) => ({
      number,
      title: issues.find((i) => i.number === number)?.title,
      status: number < active ? "done" : number === active ? state : "pending",
    })),
    phase: { active, state, since: since(active === 72 ? 53 : 0) },
    plan: {
      issue: active,
      steps:
        state === "planning"
          ? []
          : steps.map((text, n) => ({
              text,
              status: n < 2 && active === 72 ? "checked" : "open",
            })),
    },
  };
}

export function progress(active: number) {
  const row = issues.find((issue) => issue.number === 72);
  if (!row) return;
  row.state = active > 72 ? "closed" : "open";
  row.reason = active > 72 ? "completed" : null;
}

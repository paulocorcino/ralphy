// Unit tests for assets/ui/wb-number.ts: a number shown to a reader, in the
// format of the browser's language, and the texts of the views that call it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { inLocale } from "./browser-locale.mjs";
import { linesText, tokensText } from "../assets/ui/wb-editor-status.ts";
import { summaryRows } from "../assets/ui/wb-machine-load.ts";
import {
  count,
  decimal,
  fileSizeParts,
  formatBytes,
  formatSize,
  gigabytes,
  memorySize,
  plain,
  rateParts,
  shortCount,
  tokenCount,
} from "../assets/ui/wb-number.ts";
import { folderContents, folderSize } from "../assets/ui/wb-properties-format.ts";
import { interfaceFacts } from "../assets/ui/wb-resources-network.ts";
import { usageCells } from "../assets/ui/wb-resources-top.ts";
import { tokensLabel } from "../assets/ui/wb-runs-tokens.ts";

const GIB = 1024 ** 3;

const forms = () => [
  count(5240),
  decimal(12),
  plain(0.5),
  plain(2),
  gigabytes(155.9 * GIB),
  formatSize(12_698),
  memorySize(1.25 * GIB),
  rateParts(22.8 * 1024 ** 2).join(" "),
  shortCount(2473),
];

test("each form is in the format of the browser's language, with the unit in English", () => {
  assert.deepEqual(
    inLocale("en-US", forms),
    ["5,240", "12.0", "0.5", "2", "155.9", "12.4 KB", "1.3 GB", "22.8 MB/s", "2.5k"],
  );
  assert.deepEqual(
    inLocale("pt-BR", forms),
    ["5.240", "12,0", "0,5", "2", "155,9", "12,4 KB", "1,3 GB", "22,8 MB/s", "2,5k"],
  );
});

test("each view writes its numbers in the format of the browser", () => {
  const entry = {
    daemon: "local",
    state: "live",
    at: 0,
    cpu: 7,
    memory: { used: 6.5 * GIB, total: 155.9 * GIB },
    commit: null,
    swap: null,
    unknown: {},
  };
  const facts = { connected: true, ipv4: [], ipv6: [], gateway: null, mac: null, bits_per_second: 2_500_000_000 };
  const texts = () => ({
    summary: summaryRows(entry, undefined, false).find((r) => r.key === "memory").detail,
    process: usageCells({ cpu: 12.3, memory: 1.5 * GIB, io: 2048, unknown: {} }).cpu.text,
    network: interfaceFacts({ name: "eth0", facts }).at(-1).value,
    folder: folderSize({ bytes: 12_698 }),
    contents: folderContents({ files: 214_000, dirs: 2 }),
    editor: [linesText(5240, 6000, 100).join(""), tokensText(2473).join("")],
    run: tokensLabel([{ input: 1500, output: 0, cache_read: 0, cache_write: 0 }]),
  });
  assert.deepEqual(inLocale("pt-BR", texts), {
    summary: "6,5 of 155,9 GB",
    process: "12,3 %",
    network: "2,5 Gb/s",
    folder: "12,4 KB (12.698 bytes)",
    contents: "214.000 files, 2 folders",
    editor: ["5.240 ln ≈6.000@100", "≈2,5k tok (1 rd)"],
    run: "1.500 tokens",
  });
});

test("a size reads in units of 1024 and keeps the exact bytes", () => {
  const rows = [
    [0, "0 bytes"],
    [1, "1 byte"],
    [1023, "1,023 bytes"],
    [1024, "1.0 KB (1,024 bytes)"],
    [12698, "12.4 KB (12,698 bytes)"],
    [3435973837, "3.2 GB (3,435,973,837 bytes)"],
  ];
  for (const [bytes, want] of rows) assert.equal(formatBytes(bytes), want, String(bytes));
});

test("a size above the last unit stays in terabytes", () => {
  assert.equal(formatBytes(2 * 1024 ** 5), "2,048.0 TB (2,251,799,813,685,248 bytes)");
});

test("the short size has no exact count", () => {
  assert.equal(formatSize(377_681), "368.8 KB");
  assert.equal(formatSize(940), "940 bytes");
  assert.equal(formatSize(1), "1 byte");
});

test("the size of a file comes in two parts for a bar that styles each", () => {
  assert.deepEqual(fileSizeParts(940), ["940", "bytes"]);
  assert.deepEqual(fileSizeParts(3435973837), ["3.2", "GB"]);
});

test("a table cell keeps whole numbers under one gigabyte", () => {
  const sizes = [940, 300 * 1024, 212.4 * 1024 ** 2, 1.2 * GIB].map((b) => memorySize(b));
  assert.deepEqual(sizes, ["940 B", "300 KB", "212 MB", "1.2 GB"]);
});

test("a count reads short in the bar", () => {
  assert.equal(shortCount(950), "950");
  assert.equal(shortCount(2473), "2.5k");
  assert.equal(shortCount(150_000), "150k");
  assert.equal(shortCount(1_250_000), "1.3M");
});

test("a volume of tokens keeps one decimal, as in the terminal", () => {
  const texts = [0, 912, 8400, 184_000, 1_240_000].map((n) => tokenCount(n));
  assert.deepEqual(texts, ["0", "912", "8.4k", "184.0k", "1.2M"]);
});

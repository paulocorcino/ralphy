// Unit tests for assets/ui/wb-properties-format.ts: the words of the
// Properties dialog, as pure functions.
import { test } from "node:test";
import assert from "node:assert/strict";
import "./browser-locale.mjs";
import {
  folderContents,
  folderSize,
  modifiedText,
  typeText,
  yesNo,
} from "../assets/ui/wb-properties-format.ts";

test("a time the system does not keep reads Unknown", () => {
  assert.equal(modifiedText(), "Unknown");
  assert.equal(modifiedText(Date.UTC(2026, 9, 15, 19, 48)).startsWith("15/10/2026"), true);
});

test("the type of a file is what the workbench would do with it", () => {
  const rows = [
    [{ class: "text", encoding: "UTF-8", bom: false }, "Text · UTF-8"],
    [{ class: "text", encoding: "UTF-16LE", bom: true }, "Text · UTF-16LE with BOM"],
    [{ class: "image", image: "png" }, "Image · PNG"],
    [{ class: "image", image: "jpg" }, "Image · JPG"],
    [{ class: "binary" }, "Binary"],
    [{ class: "too_large" }, "Too large to open in the ADE"],
    [undefined, "Unknown"],
  ];
  for (const [type, want] of rows) assert.equal(typeText(type), want, JSON.stringify(type));
});

test("a yes or no fact reads Yes only for true", () => {
  assert.deepEqual([yesNo(true), yesNo(false), yesNo()], ["Yes", "No", "No"]);
});

test("a folder size is a minimum when the count stopped early", () => {
  const whole = { bytes: 2048, truncated: false };
  assert.equal(folderSize(whole), "2.0 KB (2,048 bytes)");
  assert.equal(folderSize({ ...whole, truncated: true }), "≥ 2.0 KB (2,048 bytes)");
});

test("a folder says how many files and folders it holds, with the right plural", () => {
  assert.equal(folderContents({ files: 3, dirs: 1 }), "3 files, 1 folder");
  assert.equal(folderContents({ files: 1, dirs: 0 }), "1 file, 0 folders");
  assert.equal(folderContents({ files: 214000, dirs: 2 }), "214,000 files, 2 folders");
});

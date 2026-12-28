"""Markdown from outside cannot restyle the page or put a form or a button in it.

Loads the vendored marked and DOMPurify, with the rules `wb-html.ts` passes to
the sanitizer, in Chromium, Firefox and WebKit. No daemon runs.

Run: python tests/browser/security/wb_markdown_rules.py   (exit 0 = all pass)
"""

import json
import re
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

UI = Path(__file__).resolve().parents[3] / "crates/ralphy-daemon/assets/ui"

CASES = {
    "style tag": "text\n\n<style>body{outline:3px solid red}</style>\n\nmore",
    "style attribute": '<p style="position:fixed">text</p>',
    "form": '<form action="/x"><button>text</button></form>',
    "task list": "- [x] text",
}

DRAW = """([cases, rules]) => Object.entries(cases).map(([name, md]) => {
  const box = document.createElement("div");
  box.innerHTML = DOMPurify.sanitize(marked.parse(md), rules);
  document.body.append(box);
  const seen = {
    name,
    text: box.textContent.includes("text"),
    outline: getComputedStyle(document.body).outlineStyle,
    refused: box.querySelectorAll("style, form, button, [style]").length,
    boxes: box.querySelectorAll("input[type=checkbox][disabled]").length,
  };
  box.remove();
  return seen;
})"""


def rules():
    """The two lists of OUTSIDE_RULES, read from the source the page ships."""
    source = (UI / "wb-html.ts").read_text(encoding="utf-8")
    found = {key: re.search(rf"{key}: (\[[^\]]*\])", source) for key in ("FORBID_TAGS", "FORBID_ATTR")}
    return {key: json.loads(match.group(1)) for key, match in found.items() if match}


def main():
    failed = 0
    with sync_playwright() as p:
        for engine in ("chromium", "firefox", "webkit"):
            browser = getattr(p, engine).launch()
            page = browser.new_page()
            page.set_content("<body></body>")
            for name in ("dompurify.min.js", "marked.min.js"):
                page.add_script_tag(path=str(UI / "vendor" / name))
            for seen in page.evaluate(DRAW, [CASES, rules()]):
                boxes = 1 if seen["name"] == "task list" else 0
                ok = seen["text"] and seen["outline"] == "none" and seen["refused"] == 0
                ok = ok and seen["boxes"] == boxes
                failed += not ok
                print(f"{'ok  ' if ok else 'FAIL'} {engine}: {seen}")
            browser.close()
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

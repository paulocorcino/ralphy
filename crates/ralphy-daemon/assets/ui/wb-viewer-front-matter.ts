// Front matter is displayed as source text, without interpreting YAML values.

/** Build the metadata table above a Markdown body using literal source text. */
export function frontMatterTable(inner: string, doc: Document): HTMLTableElement {
  const table = doc.createElement("table");
  const body = doc.createElement("tbody");
  table.append(body);
  const lines = inner.replaceAll("\r\n", "\n").split("\n");
  if (lines.at(-1) === "") lines.pop();
  let value: HTMLTableCellElement | undefined;
  for (const line of lines) {
    if (value && (line === "" || /^\s/u.test(line))) {
      value.textContent += "\n" + line;
      continue;
    }
    const row = doc.createElement("tr");
    body.append(row);
    const colon = line.indexOf(":");
    if (colon > 0 && !/^\s/u.test(line)) {
      row.append(sourceCell(line.slice(0, colon), doc));
      value = sourceCell(line.slice(colon + 1), doc);
      row.append(value);
    } else {
      const source = sourceCell(line, doc);
      source.colSpan = 2;
      row.append(source);
      value = undefined;
    }
  }
  return table;
}

function sourceCell(text: string, doc: Document): HTMLTableCellElement {
  const cell = doc.createElement("td");
  cell.style.whiteSpace = "pre-wrap";
  cell.textContent = text;
  return cell;
}

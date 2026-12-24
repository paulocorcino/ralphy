# Switch branch dialog

The dialog that switches or creates a branch of a project. The branch chip of
a project row opens it.

Layer: pattern. Made of: a [modal](./modal.md), a search
[text field](./text-field.md), a list of rows with an [icon](./icon.md), a
tag and an age in [status text](./status-text.md).

## The order of the rows

1. The current branch, with a check mark and the tag CURRENT.
2. The default branch of the repo, in bold, with the tag DEFAULT and a
   stronger line under it. The daemon names it (`branch.list`, field
   `default`); the page never takes `main` as the default.
3. The other branches not merged into the default branch, newest last commit
   first.
4. A group row "Merged into main · N", closed at first. A click opens it; a
   typed search opens it too, and filters it. Its rows are dimmed.

Each row shows on the right how old its last commit is (`3d`, `now`), by
`ageText` ([Date and time](./date-time.md)). A peer on an older build sends
no dates: its rows keep the old order, the current branch first, then by
name, with no age and no group.

## Reference markup

```html
<ul class="branch-list">
  <li class="branch-item current"><i class="bi bi-check2"></i>
    <span class="branch-name">docs/x</span><span class="branch-tag">current</span>
    <span class="branch-age">5h</span></li>
  <li class="branch-item default"><i class="bi bi-git"></i>
    <span class="branch-name">main</span><span class="branch-tag">default</span>
    <span class="branch-age">14h</span></li>
  <li class="branch-group"><i class="bi bi-chevron-right"></i>
    <span>Merged into main · 92</span></li>
  <li class="branch-item merged">…</li>
</ul>
```

## States

| State          | What the code does                                         |
| -------------- | ---------------------------------------------------------- |
| Held           | `.held`: another worktree has the branch; it is disabled   |
| Group closed   | Only the group row shows, with `bi-chevron-right`          |
| Group open     | The merged rows show, with `bi-chevron-down`               |
| Search         | Every row and the group are filtered; the group is open    |
| No match       | "No branches match." or the row that creates the branch    |

## Files

- `wb-branch-dialog.ts`, `wb-branch-dialog.part.html`: the dialog
- `wb-branch-order.ts`: the order, the filter and the age of a row
- `styles/09-branch.css`: `.branch-item`, `.branch-age`, `.branch-group`

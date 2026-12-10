// The project search of the Projects panel, from the store `projects`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { projectsStore } from "../assets/ui/wb-projects-store.ts";

test("the project search hides while there is no project or one is open", () => {
  const store = projectsStore();
  assert.equal(store.searchShown(), false);
  store.setProjects([{ slug: "owner/repo", branch: "main" }]);
  assert.equal(store.searchShown(), true);
  store.setOpen("owner/repo");
  assert.equal(store.searchShown(), false);
});

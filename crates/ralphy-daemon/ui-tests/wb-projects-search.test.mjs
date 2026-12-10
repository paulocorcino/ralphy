// The project search of the Projects panel, from the store `projects`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { projectsStore } from "../assets/ui/wb-projects-store.ts";

test("the project search hides while the list loads, has no project or one is open", () => {
  const store = projectsStore();
  store.listReady = true;
  assert.equal(store.searchShown(), false);
  store.setProjects([{ slug: "owner/repo", branch: "main" }]);
  assert.equal(store.searchShown(), true);
  store.listReady = false;
  assert.equal(store.searchShown(), false);
  store.listReady = true;
  store.setOpen("owner/repo");
  assert.equal(store.searchShown(), false);
});

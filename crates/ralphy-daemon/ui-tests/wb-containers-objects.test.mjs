// The shared replies of the images, volumes and networks of an engine, and of the verb
// `engine.volume.size`: what a page joins between them.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

const listed = (reply, kind) => reply.daemons[0].engines[0][kind];

test("a measured size and an object detail name a row of their list", () => {
  const images = listed(fixture("api-containers--images"), "images");
  const volumes = listed(fixture("api-containers--volumes"), "volumes");
  const networks = listed(fixture("api-containers--networks"), "networks");

  assert.ok(volumes.every((volume) => volume.size === null), "a list measures no size");
  const names = volumes.map((volume) => volume.name);
  const { sizes } = fixture("engine.volume.size");
  assert.ok(sizes.length > 0);
  for (const one of sizes) assert.ok(names.includes(one.name), one.name);

  const { image } = fixture("api-containers-detail--image");
  assert.ok(images.some((row) => row.id === image.id), image.id);
  const { volume } = fixture("api-containers-detail--volume");
  assert.ok(names.includes(volume.name), volume.name);
  const { network } = fixture("api-containers-detail--network");
  assert.ok(networks.some((row) => row.id === network.id), network.id);
});

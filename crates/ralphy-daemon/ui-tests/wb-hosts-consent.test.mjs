// The question of the Hosts dialog before a restart closes the consoles open on the host.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadShell } from "./harness.mjs";
import { updatePeer } from "../assets/ui/wb-projects-fleet.ts";
import { dialog, line, tick, VPS_ID } from "./wb-hosts-fixture.mjs";

test("dialog: a host with open consoles is changed only after a second click", async () => {
  const { state, replies, scripts, calls } = dialog();
  replies["host.key"] = { status: "ok", key: { state: "known" } };
  scripts["host.check"] = [
    { status: "output", chunk: line({ event: "check", id: "ralphy", status: "pass" }) },
    { status: "exited", code: 0 },
  ];
  const asks = [
    { status: "output", chunk: line({ event: "failed", kind: "closes_consoles", message: "2 consoles are open on vps" }) },
    { status: "exited", code: 1 },
  ];
  scripts["host.add"] = asks;
  state.openAddHost();
  await tick();
  state.addHostPick("svrapp");
  await state.addHostNext();
  state.addHostConnect();
  assert.equal(calls.at(-1).payload.close_consoles, undefined, "the first click asks");
  assert.deepEqual([state.hostReady(), state.hostSubmitLabel()], [true, "Continue"]);
  scripts["host.add"] = [{ status: "exited", code: 0 }];
  state.addHostConnect();
  assert.equal(calls.at(-1).payload.close_consoles, true);
  assert.deepEqual([state.addHost.step, state.addHost.failure], ["done", null]);

  scripts["host.remove"] = asks;
  state.openRemoveHost({ daemon_id: VPS_ID, name: "vps", tunnel: true });
  state.confirmRemoveHost();
  assert.equal(state.removeHostLabel(), "Continue");
  assert.equal(calls.at(-1).payload.close_consoles, undefined);
  state.confirmRemoveHost();
  assert.equal(calls.at(-1).payload.close_consoles, true);
});

test("the update of a host from the sidebar asks, and changes nothing after a no", async () => {
  const { window } = loadShell();
  const peer = { daemon_id: VPS_ID, name: "vps", tunnel: true, destination: "me@vps" };
  const store = { fleetPeers: [peer], updating: {}, loadRepos: () => Promise.resolve() };
  const sent = [];
  window.WBDaemon = {
    spawn: (verb, payload, onStatus) => {
      sent.push([verb, payload.close_consoles]);
      const asks = payload.close_consoles !== true;
      if (asks) {
        const chunk = line({ event: "failed", kind: "closes_consoles", message: "2 consoles are open on vps" });
        onStatus({ status: "output", chunk });
      }
      onStatus({ status: "exited", code: asks ? 1 : 0 });
      return 1;
    },
  };
  const questions = [];
  let answer = false;
  const messages = {
    flash: () => assert.fail("the question is the only text"),
    askConfirm: (opts) => {
      questions.push(opts.message);
      return Promise.resolve(answer);
    },
  };
  assert.equal(await updatePeer(store, messages, VPS_ID), false);
  assert.deepEqual(sent, [["host.install", undefined]]);
  answer = true;
  assert.equal(await updatePeer(store, messages, VPS_ID), true);
  assert.deepEqual(sent.slice(1), [["host.install", undefined], ["host.install", true], ["host.add", true]]);
  assert.deepEqual(questions, ["2 consoles are open on vps.", "2 consoles are open on vps."]);
});

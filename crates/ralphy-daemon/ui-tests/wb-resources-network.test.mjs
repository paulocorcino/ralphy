// Unit tests for the network interfaces of the Performance sub-tab
// (assets/ui/wb-resources-network.ts): the ones the list shows, and the facts
// of the selected one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";
import { deviceRows, moreInterfaces } from "../assets/ui/wb-resources-performance.ts";
import { facts } from "../assets/ui/wb-resources-stats.ts";

// The golden frame has Ethernet, with an address, and Wi-Fi, not connected.
const golden = fixture("machine-detail");
const names = (network, choice) =>
  deviceRows({ frames: [{ ...golden, network }], history: null }, choice)
    .filter((r) => r.key.startsWith("net:"))
    .map((r) => r.label);
const listed = { allInterfaces: false, chosen: "cpu" };

test("the list shows the interfaces with an address, and the button the others", () => {
  assert.deepEqual(names(golden.network, listed), ["Ethernet"]);
  assert.equal(moreInterfaces(golden, listed), "+1 interface with no address");
  const all = { ...listed, allInterfaces: true };
  assert.deepEqual(names(golden.network, all), ["Ethernet", "Wi-Fi"]);
  assert.equal(moreInterfaces(golden, all), "", "no button when all show");
  const chosen = { ...listed, chosen: "net:Wi-Fi" };
  assert.deepEqual(names(golden.network, chosen), ["Ethernet", "Wi-Fi"], "the selected row stays");
});

test("every interface shows when none has an address or an older peer sends no facts", () => {
  const older = golden.network.map(({ facts: _, ...i }) => i);
  assert.deepEqual(names(older, listed), ["Ethernet", "Wi-Fi"]);
  assert.deepEqual(names([golden.network[1]], listed), ["Wi-Fi"]);
});

const rows = (item) => facts(item, golden).map((f) => [f.label, f.value]);

test("an interface lists its known facts and leaves out the others", () => {
  assert.deepEqual(rows("net:Ethernet"), [
    ["IPv4 address", "192.0.2.7"],
    ["Subnet mask", "255.255.255.0 (/24)"],
    ["Gateway", "192.0.2.1"],
    ["IPv6 address", "2001:db8::7"],
    ["MAC address", "02:00:5e:00:53:01"],
    ["Link speed", "1 Gb/s"],
  ]);
  assert.deepEqual(rows("net:Wi-Fi"), [["Status", "Not connected"]]);
  assert.deepEqual(rows("disk:Disk 0"), []);
});

test("two addresses of one interface are told apart, and a slow link is in Mb/s", () => {
  const [ethernet] = golden.network;
  const [ip] = ethernet.facts.ipv4;
  const two = { ...ethernet.facts, ipv4: [ip, { ...ip, address: "192.0.2.8" }], bits_per_second: 585_000_000 };
  const shown = facts("net:Ethernet", { ...golden, network: [{ ...ethernet, facts: two }] });
  assert.deepEqual(
    shown.filter((f) => f.label.startsWith("IPv4")).map((f) => [f.label, f.value]),
    [["IPv4 address 1", "192.0.2.7"], ["IPv4 address 2", "192.0.2.8"]],
  );
  assert.equal(shown.at(-1).value, "585 Mb/s");
});

import assert from "node:assert/strict";
import { test } from "node:test";
import { addTab, addTile, clean, fromOld, nextSize, openOn, placeTile, removeTab, removeTile, resizeTile, usual, whereIs, withNew, type TileId } from "../src/panel/layout.ts";

const ids = (s: { home: { id: string }[] }) => s.home.map((x) => x.id).join();

test("a tile that was added can be removed, and everything can be", () => {
  const added = addTile(usual, "speed");
  assert.equal(added.home.length, usual.home.length + 1);
  assert.equal(addTile(added, "speed"), added);
  assert.deepEqual(removeTile(added, "speed"), usual);
  const none = usual.home.reduce((s, x) => removeTile(s, x.id), usual);
  assert.equal(none.home.length, 0);
  assert.equal(clean(JSON.parse(JSON.stringify(none))).home.length, 0, "an empty Home stays empty after a restart");
});

test("tabs can be removed and come back, but Home stays", () => {
  const no = removeTab(usual, "music");
  assert.ok(!no.tabs.includes("music"));
  assert.ok(!clean(no).tabs.includes("music"), "it stays away after a restart");
  assert.ok(addTab(no, "music").tabs.includes("music"));
  assert.equal(addTab(no, "music").gone.length, 0);
  assert.equal(removeTab(usual, "home"), usual);
  assert.ok(clean({ tabs: ["dev"], gone: ["home"] }).tabs.includes("home"));
});

test("moving and resizing", () => {
  assert.equal(ids(placeTile(usual, "cpu", 2)).split(",").indexOf("cpu"), 2);
  assert.equal(ids(placeTile(usual, "cpu", -5)), ids(usual));
  assert.equal(placeTile(usual, "cpu", 99).home.at(-1)!.id, "cpu");
  const at = (s: typeof usual) => { const x = s.home.find((x) => x.id === "cpu")!; return [x.w, x.h]; };
  assert.deepEqual(at(resizeTile(usual, "cpu", 3, 2)), [3, 2]);
  assert.deepEqual(at(resizeTile(usual, "cpu", 9, -4)), [4, 1], "sizes stop at the edge");
  assert.deepEqual(at(resizeTile(usual, "cpu", NaN, 2)), [1, 2]);
  assert.deepEqual(at(clean(JSON.parse(JSON.stringify(resizeTile(usual, "cpu", 3, 4))))), [3, 4], "a size stays after a restart");
  const seen = new Set<string>();
  let s = usual;
  for (let i = 0; i < 5; i++) { const x = s.home.find((x) => x.id === "cpu")!; s = resizeTile(s, "cpu", ...nextSize(x)); seen.add(at(s).join()); }
  assert.equal(seen.size, 5);
  assert.deepEqual(at(s), [1, 1]);
  assert.deepEqual(nextSize({ id: "cpu", w: 3, h: 3 }), [1, 1]);
});

test("damaged or strange saved data never breaks Home", () => {
  for (const bad of [null, 3, "x", [], {}]) assert.deepEqual(clean(bad), usual);
  const s = clean({ home: [{ id: "cpu", w: 9 }, { id: "cpu", w: 1 }, { id: "constructor" }, null, 4, { id: "mem", w: 4, h: 7 }], tabs: ["dev", "dev", "evil"] });
  assert.deepEqual(s.home, [{ id: "cpu", w: 1, h: 1 }, { id: "mem", w: 4, h: 1 }]);
  assert.deepEqual([...s.tabs].sort(), ["clip", "dev", "home", "music", "shelf"]);
});

test("older choices are carried over", () => {
  const s = fromOld(["mem", "cpu", "nope"] as TileId[], { order: ["music", "info", "dev", "agency", "clip", "shelf", "more"], hidden: ["clip", "agency"] });
  assert.equal(ids(s), "mem,cpu,next,timer,note,grab,awake");
  assert.deepEqual(s.tabs, ["music", "home", "dev", "shelf"]);
  assert.deepEqual(s.gone, ["clip"]);
  assert.deepEqual(fromOld(null, null), usual);
});

test("the panel opens on what is happening", () => {
  assert.equal(openOn(usual, { waiting: false, call: false, music: false }), "home");
  assert.equal(openOn(usual, { waiting: false, call: false, music: true }), "music");
  assert.equal(openOn(usual, { waiting: false, call: true, music: true }), "home");
  assert.equal(openOn(usual, { waiting: true, call: true, music: true }), "dev");
  assert.equal(openOn(removeTab(usual, "music"), { waiting: false, call: false, music: true }), "home");
});

test("old link names still lead somewhere", () => {
  assert.deepEqual(whereIs("agency"), { tab: "dev", dev: "agency" });
  assert.deepEqual(whereIs("info"), { tab: "home" });
  assert.equal(whereIs("settings"), null);
});

test("tiles from an update are added once and stay removed after", () => {
  const mine = clean({ home: [{ id: "cpu", w: 1, h: 1 }], tabs: [], gone: [] });
  const now = withNew(mine, 0);
  assert.deepEqual(now.home.map((x) => x.id), ["cpu", "macs", "windows", "yard"]);
  assert.deepEqual(withNew(removeTile(now, "macs"), 2).home.map((x) => x.id), ["cpu", "windows", "yard"]);
});

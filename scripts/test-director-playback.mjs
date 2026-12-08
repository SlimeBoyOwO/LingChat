import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";

const tick = () => new Promise(setImmediate);
function fixture() {
  const game = {
    currentStatus: "input", messages: [], runningScript: null,
    appendGameMessage(message) { this.messages.push(message); },
    enterStoryMode() { this.runningScript = {}; },
    exitStoryMode() { this.runningScript = null; },
  };
  const ui = {};
  const processors = [];
  const manager = { async processEvent(event) {
    const processor = processors.find((p) => p.canHandle(event.type));
    assert.ok(processor, `缺少处理器：${event.type}`);
    await processor.processEvent(event);
    return true;
  } };
  function load(path) {
    const exports = {};
    const { outputText } = ts.transpileModule(readFileSync(path, "utf8"), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    });
    runInNewContext(outputText, { exports, setTimeout, clearTimeout,
      console: { log() {}, error() {} },
      require(name) {
        if (name === "vue") return { ref: (value) => ({ value }) };
        if (name.endsWith("/game")) return { useGameStore: () => game };
        if (name.endsWith("/ui/ui")) return { useUIStore: () => ui };
        if (name.endsWith("dialogue-merge")) return { dialogueMerge: {} };
        if (name.endsWith("event-processor")) return { eventProcessorManager: manager };
        if (name.endsWith("/settings")) return { useSettingsStore: () => ({}) };
        throw new Error(name);
      },
    }, { filename: path });
    return exports;
  }
  for (const kind of ["narration", "music"]) {
    const Processor = load(`src/core/events/processors/${kind}-processor.ts`).default;
    processors.push(new Processor());
  }
  const { EventQueue } = load("src/core/events/event-queue.ts");
  const queue = new EventQueue();
  queue.resume();
  return { queue, game, ui };
}

test("真实旁白处理器逐页播放、记录并在读完后交接", async () => {
  for (const narrow of [false, true]) {
    const { queue, game, ui } = fixture();
    ui.isNarrowScreen = narrow;
    const paragraph = "一起沿走廊向前，窗外渐渐亮起来。🌙".repeat(20);
    queue.addEvent({ type: "narration", text: `开场\\n\\n${paragraph}\r\n结束`, duration: -1, isFinal: true });
    await tick();
    let entered = false;
    const ready = queue.beginStory("story").then((error) => { assert.equal(error, null); entered = true; });
    while (queue.getState().isWaitingForUser) {
      assert.equal(entered, false);
      assert.equal(game.currentStatus, "responding");
      assert.ok(Array.from(ui.showCharacterLine).length <= (narrow ? 60 : 120));
      queue.continue();
      await tick();
    }
    await ready;
    assert.equal(game.messages.map((m) => m.content).join(""), `开场${paragraph}结束`);
    assert.equal(game.runningScript.directorPlaybackId, "story");
    queue.releaseDirector("story");
    assert.equal(game.currentStatus, "input");
  }
});

test("环境并行、取消交接与切档隔离", async () => {
  const { queue, game, ui } = fixture();
  queue.addEvent({ type: "narration", text: "当前台词\\n剩余台词", duration: -1 });
  await tick();
  const ready = queue.beginStory("cancelled");
  queue.releaseDirector("cancelled");
  assert.match(await ready, /取消|失效/);
  assert.equal(queue.getState().isWaitingForUser, true);
  assert.equal(queue.beginDirector("env", true), null);
  queue.applyDirectorEnvironment("env", { type: "music", musicPath: "rain.ogg" });
  assert.equal(await queue.finishDirector("env", false), null);
  assert.equal(ui.currentBackgroundMusic, "rain.ogg");
  assert.equal(ui.showCharacterLine, "当前台词");
  assert.equal(queue.getState().isWaitingForUser, true);
  queue.clear();
  queue.resume();
  queue.applyDirectorEnvironment("env", { type: "music", musicPath: "late.ogg" });
  assert.match(await queue.finishDirector("env", false), /失效/);
  assert.equal(await queue.beginStory("new"), null);
  queue.releaseDirector("cancelled");
  await tick();
  assert.equal(game.runningScript.directorPlaybackId, "new");
  assert.equal(ui.currentBackgroundMusic, "rain.ogg");
  assert.equal(game.messages.length, 1);
  assert.equal(queue.getState().queueLength, 0);
  queue.releaseDirector("new");
});

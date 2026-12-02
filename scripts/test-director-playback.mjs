import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";

function fixture() {
  const game = {
    currentStatus: "input", currentLine: "原台词", currentInteractRoleId: 1,
    runningScript: null, scriptReadCursor: null,
    enterStoryMode(scriptName) {
      this.runningScript = { scriptName, choices: [], freeDialogueInfo: {} };
    },
    exitStoryMode() { this.runningScript = null; },
  };
  const ui = {
    autoMode: false,
    setCurrentBackground(value) { this.currentBackground = value; },
    applyEffectValue(value) { this.effect = value; },
    addAmbientTrack(value) { this.ambient = value; },
    clearAmbientTracks() { this.ambient = null; },
  };
  const merge = { armed: false, isTyping: true, isAudioPlaying: true, mergedLength: 100 };
  const processors = [];
  const manager = {
    async processEvent(event) {
      if (event.type === "reply") {
        game.currentStatus = "responding";
        return true;
      }
      const processor = processors.find((p) => p.canHandle(event.type));
      if (!processor) return false;
      await processor.processEvent(event);
      return true;
    },
  };
  function load(path) {
    const source = readFileSync(resolve(path), "utf8");
    const { outputText } = ts.transpileModule(source, {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    });
    const exports = {};
    runInNewContext(outputText, {
      exports, setTimeout, clearTimeout,
      console: { log() {}, error() {} },
      require(name) {
        if (name === "vue") return { ref: (value) => ({ value }) };
        if (name.endsWith("/game")) return { useGameStore: () => game };
        if (name.endsWith("/settings")) return { useSettingsStore: () => ({ text: { mergeLineThreshold: 0 } }) };
        if (name.endsWith("/ui/ui")) return { useUIStore: () => ui };
        if (name.endsWith("dialogue-merge")) return { dialogueMerge: merge };
        if (name.endsWith("event-processor")) return { eventProcessorManager: manager };
        if (name.endsWith("/types")) return load("src/types/websocket.ts");
        if (name.endsWith("particles")) return { canonicalEffectKey: (value) => value };
        if (name === "@tauri-apps/api/core") return { convertFileSrc: (value) => `asset:${value}` };
        throw new Error(`未配置的依赖：${name}`);
      },
    }, { filename: path });
    return exports;
  }
  for (const kind of ["background", "background-effect", "music", "sound", "ambient", "script-choice", "free-dialogue", "progress", "input"]) {
    const Processor = load(`src/core/events/processors/${kind}-processor.ts`).default;
    processors.push(new Processor());
  }
  const { EventQueue } = load("src/core/events/event-queue.ts");
  const queue = new EventQueue();
  queue.resume();
  return { queue, game, ui };
}

async function playing(queue) {
  queue.addEvent({ type: "reply", message: "还没有说完", roleId: 1, duration: -1, isFinal: true });
  await new Promise(setImmediate);
  assert.equal(queue.getState().isWaitingForUser, true);
}

test("小剧情台词播放中独立更新环境，回执和释放互不干扰", async () => {
  const { queue, game, ui } = fixture();
  assert.equal(await queue.beginStory("story"), null);
  await playing(queue);
  assert.equal(queue.beginDirector("env", true), null);
  queue.applyDirectorEnvironment("env", { type: "music", musicPath: "parallel.ogg" });
  assert.equal(await queue.finishDirector("env", false), null);
  queue.releaseDirector("env");
  assert.equal(ui.currentBackgroundMusic, "parallel.ogg");
  assert.equal(game.runningScript.directorPlaybackId, "story");
  assert.equal(queue.getState().isWaitingForUser, true);
  let finished = false;
  const done = queue.finishDirector("story", false).then(() => { finished = true; });
  await new Promise(setImmediate);
  assert.equal(finished, false);
  queue.continue();
  await done;
  queue.releaseDirector("story");
  assert.equal(game.runningScript, null);
});

test("切档同时作废剧情和环境播放，迟到环境事件不能改动新会话", async () => {
  const { queue, ui } = fixture();
  assert.equal(await queue.beginStory("story"), null);
  assert.equal(queue.beginDirector("env", true), null);
  queue.applyDirectorEnvironment("env", { type: "music", musicPath: "old.ogg" });
  queue.clear();
  queue.resume();
  assert.equal(await queue.beginStory("new"), null);
  queue.applyDirectorEnvironment("env", { type: "music", musicPath: "late.ogg" });
  assert.match(await queue.finishDirector("env", false), /失效/);
  assert.equal(ui.currentBackgroundMusic, undefined);
  queue.releaseDirector("new");
});

test("人物台词播放中，背景、音乐和环境效果立即生效且不推进台词", async () => {
  const { queue, game, ui } = fixture();
  await playing(queue);
  assert.equal(queue.beginDirector("env", true), null);
  for (const event of [
    { type: "background", imagePath: "room.png", transition: 0.5 },
    { type: "music", musicPath: "night.ogg" },
    { type: "background_effect", effect: "Rain" },
    { type: "sound", soundPath: "door.ogg" },
    { type: "ambient", ambientPath: "rain.ogg" },
  ]) queue.applyDirectorEnvironment("env", event);
  assert.equal(await queue.finishDirector("env", false), null);
  queue.releaseDirector("env");
  assert.equal(ui.currentBackground, "asset:room.png");
  assert.equal(ui.currentBackgroundMusic, "night.ogg");
  assert.equal(ui.effect, "Rain");
  assert.equal(ui.currentSoundEffect, "door.ogg");
  assert.equal(ui.ambient.src, "rain.ogg");
  assert.equal(game.currentStatus, "responding");
  assert.equal(game.currentLine, "原台词");
  assert.equal(queue.getState().isWaitingForUser, true);
  queue.clear();
});

test("模型仍在生成时允许更新环境，取消环境操作不终止当前回复", async () => {
  const { queue, game, ui } = fixture();
  game.currentStatus = "responding";
  assert.equal(queue.beginDirector("env", true), null);
  queue.applyDirectorEnvironment("env", { type: "music", musicPath: "new.ogg" });
  queue.cancelDirector("env");
  await queue.finishDirector("env", true);
  queue.releaseDirector("env");
  assert.equal(ui.currentBackgroundMusic, undefined);
  assert.equal(game.currentStatus, "responding");
  await playing(queue);
  assert.equal(queue.beginDirector("again", true), null);
  queue.cancelDirector("again");
  queue.releaseDirector("again");
  assert.equal(queue.getState().isWaitingForUser, true);
  queue.clear();
});

test("清空或切档后丢弃待执行和迟到的环境更新", async () => {
  const { queue, ui } = fixture();
  assert.equal(queue.beginDirector("old", true), null);
  queue.applyDirectorEnvironment("old", { type: "music", musicPath: "old.ogg" });
  queue.clear();
  queue.resume();
  assert.equal(queue.beginDirector("new", true), null);
  queue.applyDirectorEnvironment("old", { type: "music", musicPath: "late.ogg" });
  queue.applyDirectorEnvironment("new", { type: "music", musicPath: "new.ogg" });
  assert.equal(await queue.finishDirector("new", false), null);
  assert.equal(ui.currentBackgroundMusic, "new.ogg");
  assert.match(await queue.finishDirector("old", false), /失效/);
  queue.releaseDirector("new");
});

test("同一轮环境更新保持顺序，原有剧本事件仍然等待人物台词", async () => {
  const { queue, ui } = fixture();
  await playing(queue);
  queue.addEvent({ type: "music", musicPath: "script.ogg", duration: 0 });
  assert.equal(ui.currentBackgroundMusic, undefined);
  assert.equal(queue.beginDirector("env", true), null);
  queue.applyDirectorEnvironment("env", { type: "music", musicPath: "first.ogg" });
  queue.applyDirectorEnvironment("env", { type: "music", musicPath: "second.ogg" });
  assert.equal(await queue.finishDirector("env", false), null);
  assert.equal(ui.currentBackgroundMusic, "second.ogg");
  assert.equal(queue.getState().queueLength, 1);
  queue.releaseDirector("env");
  queue.continue();
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(ui.currentBackgroundMusic, "script.ogg");
  queue.clear();
});

test("旁白不能绕过对话顺序，未就绪页面也不能接收环境更新", async () => {
  const { queue } = fixture();
  await playing(queue);
  assert.match(queue.beginDirector("text"), /尚未播放完毕/);
  assert.equal(queue.beginDirector("env", true), null);
  queue.applyDirectorEnvironment("env", { type: "narration", text: "插入台词" });
  assert.match(await queue.finishDirector("env", false), /不能作为独立环境更新/);
  queue.releaseDirector("env");
  assert.equal(queue.getState().isWaitingForUser, true);
  queue.clear();
  assert.match(queue.beginDirector("paused", true), /未进入聊天页/);
});

test("小剧情在本轮人物台词播放完后接入，期间不开放新输入", async () => {
  const { queue, game } = fixture();
  await playing(queue);
  let entered = false;
  const ready = queue.beginStory("story").then((error) => { entered = true; return error; });
  await new Promise(setImmediate);
  assert.equal(entered, false);
  assert.equal(game.runningScript, null);
  assert.equal(queue.getState().isWaitingForUser, true);
  assert.equal(game.currentLine, "原台词");
  queue.continue();
  assert.equal(await ready, null);
  assert.equal(game.runningScript.directorPlaybackId, "story");
  assert.equal(game.currentStatus, "responding");
  queue.releaseDirector("story");
  assert.equal(game.currentStatus, "input");
  assert.equal(game.runningScript, null);
});

test("等待接入时关闭剧情，不切断原本人物的台词", async () => {
  const { queue, game } = fixture();
  await playing(queue);
  const ready = queue.beginStory("story");
  await new Promise(setImmediate);
  queue.releaseDirector("story");
  assert.match(await ready, /取消|失效/);
  assert.equal(queue.getState().isWaitingForUser, true);
  assert.equal(game.currentLine, "原台词");
  queue.continue();
  await new Promise(setImmediate);
  assert.equal(game.currentStatus, "input");
});

test("停止小剧情会丢弃它未播放的事件，切档也能结束交接等待", async () => {
  const { queue, ui } = fixture();
  assert.equal(await queue.beginStory("story"), null);
  await playing(queue);
  queue.addEvent({ type: "music", musicPath: "cancelled.ogg", duration: 0 });
  queue.releaseDirector("story");
  await new Promise(setImmediate);
  assert.equal(ui.currentBackgroundMusic, undefined);
  assert.equal(queue.getState().queueLength, 0);
  await playing(queue);
  const ready = queue.beginStory("old");
  queue.clear();
  assert.match(await ready, /失效|取消|清空/);
});

test("自动剧情沿用选项与自由对话处理器，退出后清理交互状态", async () => {
  const { queue, game, ui } = fixture();
  assert.equal(await queue.beginStory("interactive"), null);
  const choices = [{ text: "去看看", disabled: false }];
  for (const event of [
    { type: "choice", choices },
    { type: "free_dialogue", switch: true, maxRounds: 3, endLine: "继续" },
    { type: "progress", chapter: "intro", event_index: 2, line_count: 4, vars: { visited: true } },
    { type: "input", hint: "说说你的想法" },
  ]) queue.addEvent({ ...event, duration: 0 });
  assert.equal(await queue.finishDirector("interactive", false), null);
  assert.equal(game.runningScript.choices, choices);
  assert.equal(game.runningScript.freeDialogueInfo.isFreeDialogue, true);
  assert.equal(game.runningScript.freeDialogueInfo.maxRounds, 3);
  assert.equal(game.currentStatus, "input");
  assert.equal(game.scriptReadCursor.vars.visited, true);
  queue.releaseDirector("interactive");
  assert.equal(game.runningScript, null);
  assert.equal(game.scriptReadCursor, null);
  assert.equal(ui.showPlayerHintLine, "");
});

test("切档清理自动剧情，迟到的释放不能清理新剧本", async () => {
  const { queue, game } = fixture();
  assert.equal(await queue.beginStory("old"), null);
  queue.clear();
  assert.equal(game.runningScript, null);
  queue.resume();
  assert.equal(await queue.beginStory("new"), null);
  queue.releaseDirector("old");
  assert.equal(game.runningScript.directorPlaybackId, "new");
  game.runningScript = { scriptName: "另一个剧本" };
  queue.releaseDirector("new");
  assert.equal(game.runningScript.scriptName, "另一个剧本");
  assert.match(await queue.beginStory("conflict"), /已有剧本/);
});

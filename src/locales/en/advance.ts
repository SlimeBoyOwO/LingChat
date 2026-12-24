// English language pack, maintained from zh-CN/advance.ts
export default {
  tabs: {
    llm: "LLM Management",
    tts: "Local TTS",
    asr: "Speech Recognition",
    tools: "Tool Settings",
    cast: "Cast Settings",
    game: "Game Systems",
    memory: "Memory Debug",
    other: "All Settings",
  },
  desc: {
    llm: "Configure and manage AI LLM providers — add, edit, and test model connection parameters",
    tts: "Manage DeBERTa and character voice models for offline local TTS, or clone voices in the cloud",
    asr: "Configure Alibaba Cloud ASR, send mode, and microphone auto-listen",
    tools: "Configure the tools AI can use, like web search (looking things up online)",
    cast: "Stream the game scene to LAN devices — configure the port, resolution, and picture tuning",
    game: "System switches for gameplay features such as affection and permanent memory",
    memory:
      "Inspect a role's memory bank and the context actually sent to the LLM, for diagnosing memory compaction and injection",
  },
  guide: "Guide",
  guideDesc:
    "View the built-in TTS tutorial (downloading models, importing voices, switching devices, etc.)",
  llmGuide: "Setup Guide",
  llmGuideDesc:
    "View the LLM setup guide (getting an API key, choosing a model, adding providers, etc.)",
  unsaved: "Unsaved changes",
  game: {
    memory: "Permanent Memory",
  },
  affection: {
    title: "Affection System",
    desc: "Choose a color mode for the affection journal in {tab}. Turning affection off hides the toolbar entry and pauses evaluations. Bond stories remain available from the menu.",
    toggle: "Enable affection system",
    confirm:
      "Toggle the affection system? When disabled, affection evaluation stops and the affection panel is hidden immediately.",
    failed: "Failed to toggle the affection system, please try again later",
  },
};

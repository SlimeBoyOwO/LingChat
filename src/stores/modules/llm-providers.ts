import { defineStore } from "pinia";
import {
  listLlmProviders,
  saveLlmProvider,
  deleteLlmProvider,
  setLlmRole,
  setGodAgentThinking,
  switchLlm,
  type GodTier,
  type LlmProviderConfig,
  type LlmRole,
} from "@/api/services/llm-providers";

const ROLES: LlmRole[] = [
  "chat",
  "translate",
  "god_agent_basic",
  "god_agent_medium",
  "god_agent",
  "vision",
  "audio",
];

const emptyRoles = () =>
  Object.fromEntries(ROLES.map((r) => [r, null])) as Record<LlmRole, string | null>;

export const useLlmProvidersStore = defineStore("llm-providers", {
  state: () => ({
    providers: [] as LlmProviderConfig[],
    roles: emptyRoles(),
    godAgentThinking: { basic: false, medium: false, advanced: true } as Record<GodTier, boolean>,
    codexClientVersions: {} as Record<string, string>,
    loaded: false,
  }),
  getters: {
    chatProvider: (state) => state.providers.find((p) => p.id === state.roles.chat) ?? null,
    /** 发送的音频能否被处理：对话模型原生支持，或已指定音频识别模型。 */
    canHandleAudio(state): boolean {
      const chat = state.providers.find((p) => p.id === state.roles.chat);
      const native =
        !!chat?.support_audio && ["openai", "lmstudio", "gemini"].includes(chat.provider);
      return native || state.providers.some((p) => p.id === state.roles.audio);
    },
  },
  actions: {
    async load() {
      try {
        const data = await listLlmProviders();
        this.providers = data.providers;
        for (const role of ROLES) this.roles[role] = data[`${role}_provider_id`];
        this.godAgentThinking = data.god_agent_thinking;
        this.codexClientVersions = data.codex_client_versions;
        this.loaded = true;
      } catch (e) {
        console.error("Failed to load LLM providers:", e);
      }
    },
    async saveProvider(provider: LlmProviderConfig, codexClientVersion?: string) {
      await saveLlmProvider(provider, codexClientVersion);
      await this.load();
      // 任何变更（首次添加、修改 url/key/model）都触发热切换
      await switchLlm();
    },
    async deleteProvider(id: string) {
      await deleteLlmProvider(id);
      await this.load();
      // 删除后触发热切换（可能删除了正在使用的模型）
      await switchLlm();
    },
    async assignRole(role: LlmRole, providerId: string | null) {
      await setLlmRole(role, providerId);
      await this.load();
      // 角色分配变更后触发热切换
      await switchLlm();
    },
    async setThinking(tier: GodTier, enabled: boolean) {
      await setGodAgentThinking(tier, enabled);
      await this.load();
      await switchLlm();
    },
  },
});

import { call } from '@/shared/tauri';

/** What is on this computer, matches `Found` in ai_hooks.rs. */
export interface AiTools {
  /** Claude Code or Codex is here, so that there can be news. */
  news: boolean;
  /** One of them, or Antigravity, can be asked for its limits. */
  limits: boolean;
  /** Codex has the hooks, which the user has to allow there once. */
  codexHooks: boolean;
}

export const aiNewsApi = {
  tools: () => call<AiTools>('ai_tools'),
};

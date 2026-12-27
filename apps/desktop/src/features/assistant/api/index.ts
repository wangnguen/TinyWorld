import {
  EVENTS,
  type ChatPrefill,
  type ChatReply,
  type ChatTarget,
  type CommandOutcome,
  type TaskImage,
  type TaskTargets,
} from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const assistantApi = {
  /** Daily Gemini suggestions keyed by ISO day and localized date. An empty list means none are available. */
  chatSuggestions: (today: string, date: string) => call<string[]>('chat_suggestions', { today, date }),
  /** The pet currently selected in chat. */
  chatTarget: () => call<ChatTarget | null>('chat_target'),
  /** Consume the pending task or chat draft once, or return null. */
  takeChatPrefill: () => call<ChatPrefill | null>('take_chat_prefill'),
  /** Whether another app already uses the chosen shortcut. */
  quickKeyTaken: () => call<boolean>('quick_key_taken'),
  /** Stop listening for the shortcut while the user presses a new one. It resumes by itself after a while. */
  pauseQuickKey: (paused: boolean) => call<void>('pause_quick_key', { paused }),
  /** Run a command from the Tasks tab. Some keyboards write the accents apart from their letters, which it cannot read. */
  runCommand: (text: string) => call<CommandOutcome>('run_command', { text: text.normalize('NFC') }),
  /** Whether a pet can do this text as typed. */
  understandsTask: (text: string) => call<boolean>('understands_task', { text }),
  /** The result of a calculation is on the clipboard: the pet says so. */
  answerCopied: (text: string) => call<void>('answer_copied', { text }),
  /** Hide the chat window. */
  closeChat: () => call<void>('close_chat'),
  /** Apps and sites a task can open. */
  taskTargets: () => call<TaskTargets>('task_targets'),
  /** Open the folder containing /chup screenshots. */
  openScreenshots: () => call<void>('open_screenshots'),
  /** Wait for a reply. Errors include BUSY, OFFLINE and UNAVAILABLE. */
  sendChat: (prompt: string, request: string) => call<ChatReply>('send_chat', { prompt, request }),
  onChatTarget: (callback: (target: ChatTarget) => void) =>
    listen<ChatTarget>(EVENTS.chatTarget, (event) => callback(event.payload)),
  /** Cumulative reply text while sendChat is pending. */
  onChatPartial: (callback: (part: { request: string; text: string }) => void) =>
    listen<{ request: string; text: string }>(EVENTS.chatPartial, (event) => callback(event.payload)),
  /** A /chup screenshot was saved. */
  onTaskImage: (callback: (image: TaskImage) => void) =>
    listen<TaskImage>(EVENTS.taskImage, (event) => callback(event.payload)),
  /** The overlay has a draft ready for takeChatPrefill. */
  onChatPrefill: (callback: () => void) => listen(EVENTS.chatPrefill, () => callback()),
};

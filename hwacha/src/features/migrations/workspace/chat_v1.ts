/**
 * The AI chat, saved with its project. Before this slice existed every project shared one history in localStorage
 * (`chat_history`), whose records name no project; a project without this slice opens with no chat.
 */
import type { ChatState } from "@/globals/chat";

export interface ChatDataV1 extends ChatState {
  versionTag: 1;
}

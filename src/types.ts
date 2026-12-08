// 定义 ChunkMetadata 类型
export interface ChunkMetadata {
  chunk_id: number;
  source_file_path: string;
  file_name: string;
  file_hash: string;
  chunk_index: number;
  start_char_offset: number;
  end_char_offset: number;
  content: string;
  prev_chunk_id: number | null;
  next_chunk_id: number | null;
  embed: boolean;
}

// 搜索结果类型
export type SearchResult = [ChunkMetadata, number];

// 进度事件类型
export interface ProgressEvent {
  phase: "start" | "processing" | "committing" | "complete";
  current: number;
  total: number;
  message: string;
}

// 向量化进度事件类型
export interface EmbedProgressEvent {
  phase: "start" | "embedding" | "embedding_done" | "updating_status" | "complete" | "error";
  current: number;
  total: number;
  message: string;
}

// LLM Provider 配置
export interface LLMConfigIn {
  api_key: string;
  base_url: string;
  provider_name: string;
  openai_like?: boolean;
  models_list_fetch_url?: string;
  completions_url?: string;
  responses_url?: string;
  default_thinkable?: boolean;
  use_as_default?: boolean;
}

// Prompt 配置
export interface Prompt {
  id: number | null;
  name: string;
  summary: string;
  content: string;
}

// 最后使用的 LLM 配置
export interface LastUsed {
  genProvider: string;
  genModelName: string;
  genPromptId: number;
  polishProvider: string;
  polishModelName: string;
  polishPromptId: number;
}

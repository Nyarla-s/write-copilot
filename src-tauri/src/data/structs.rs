use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkMetadata {
    pub chunk_id: u64,
    pub source_file_path: String,
    pub file_name: String,
    pub file_hash: String,
    pub chunk_index: usize,
    pub start_char_offset: usize,
    pub end_char_offset: usize,
    pub content: String,
    pub prev_chunk_id: Option<u64>,
    pub next_chunk_id: Option<u64>,
    pub embed: bool,
}
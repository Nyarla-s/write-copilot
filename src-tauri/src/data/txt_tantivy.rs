use crate::data::structs::ChunkMetadata;
use anyhow::Result;
use log::{debug, info};
use std::path::Path;
use std::sync::Mutex;
use tantivy::collector::TopDocs;
use tantivy::query::QueryParser;
use tantivy::schema::*;
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument};
use tantivy_jieba::JiebaTokenizer;

pub struct SchemaFields {
    chunk_id: Field,
    content: Field,
    file_name: Field,
}

pub struct TantivyEngine {
    index: Index,
    fields: SchemaFields,
    writer: Mutex<IndexWriter>,
    reader: IndexReader,
}

impl TantivyEngine {
    /// 初始化 Tantivy 引擎
    pub fn new(
        index_path: &Path,
        heap_size_bytes: usize,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let schema = Self::build_schema();

        let index = if index_path.exists() {
            Index::open_in_dir(index_path)?
        } else {
            std::fs::create_dir_all(index_path)?;
            Index::create_in_dir(index_path, schema.clone())?
        };

        index.tokenizers().register("jieba", JiebaTokenizer);

        let writer = index.writer(heap_size_bytes)?;

        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::OnCommitWithDelay) // 核心策略
            .try_into()?;

        let fields = SchemaFields {
            chunk_id: schema.get_field("chunk_id")?,
            content: schema.get_field("content")?,
            file_name: schema.get_field("file_name")?,
        };

        Ok(Self {
            index,
            fields,
            writer: Mutex::new(writer),
            reader,
        })
    }

    /// 构建极简的 Tantivy 索引 Schema
    fn build_schema() -> Schema {
        let mut schema_builder = Schema::builder();

        // 1. 唯一主键 (必须存储，用于去 SQLite 捞数据)
        let int_options = NumericOptions::default().set_indexed().set_stored();
        schema_builder.add_u64_field("chunk_id", int_options);

        // 2. 需要参与中文分词搜索的文本字段
        let text_options = TextOptions::default()
            .set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer("jieba")
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            )
            .set_stored(); // 存储原文，用于前端直接高亮展示，省去一次 SQLite 查询

        schema_builder.add_text_field("content", text_options.clone());
        schema_builder.add_text_field("file_name", text_options);

        schema_builder.build()
    }

    /// 批量写入 Chunks
    pub fn add_chunks(&self, chunks: &[ChunkMetadata]) -> Result<(), tantivy::TantivyError> {

        debug!("tantivy Adding chunks start");

        let writer = self.writer.lock().expect("Failed to lock IndexWriter");
        for chunk in chunks {
            let mut doc = TantivyDocument::default();

            doc.add_u64(self.fields.chunk_id, chunk.chunk_id);
            doc.add_text(self.fields.content, &chunk.content);
            doc.add_text(self.fields.file_name, &chunk.file_name);

            writer.add_document(doc)?;
        }

        debug!("tantivy Adding chunks end");
        Ok(())
    }

    /// 提交写入
    pub fn commit(&self) -> Result<(), tantivy::TantivyError> {
        debug!("tantivy commit start ");
        let mut writer = self.writer.lock().expect("Failed to lock IndexWriter");
        writer.commit()?;
        debug!("tantivy commit end ");
        Ok(())
    }


    fn get_searcher(&self) -> Result<tantivy::Searcher> {
        // 手动触发 reload，确保能看到最新的 commit 数据
        self.reader.reload()?;
        Ok(self.reader.searcher())
    }

    /// 执行 BM25 关键词搜索, 返回 chunkid 和secore
    pub fn search(&self, query_str: &str, limit: usize) -> Result<Vec<(String, f32)>> {

        if query_str.trim().is_empty() {
            return Ok(vec![]);
        }

        let search_fields = vec![self.fields.content, self.fields.file_name];

        let query_parser = QueryParser::for_index(&self.index, search_fields);


        let query = match query_parser.parse_query(query_str) {
            Ok(q) => q,
            Err(e) => {
                info!("⚠️ 查询语法解析失败: {}, 尝试作为纯文本搜索", e);
                // Fallback: 如果语法解析失败，强制作为普通短语搜索
                let fallback_query = format!("\"{}\"", query_str.replace("\"", ""));
                query_parser.parse_query(&fallback_query)?
            }
        };

        let searcher = self.get_searcher()?;
        let collector = TopDocs::with_limit(limit);
        let top_docs = searcher.search(&query, &collector)?;
        info!("doc length: {}", top_docs.len());
        let mut results = Vec::with_capacity(top_docs.len());

        for (score, doc_address) in top_docs {
            // 从 Searcher 中获取文档
            let doc: TantivyDocument = searcher.doc(doc_address)?;

            info!("doc is : {:?}", doc);

            // 提取 chunk_id
            if let Some(value) = doc.get_first(self.fields.chunk_id) {
                if let Some(chunk_id) = value.as_u64() {
                    results.push((chunk_id.to_string(), score));
                }
            }
        }

        Ok(results)
    }
}

use crate::data::db_sqlite::ChunkMetadata;
use anyhow::Result;
use log::info;
use std::path::Path;
use tantivy::collector::TopDocs;
use tantivy::query::QueryParser;
use tantivy::schema::*;
use tantivy::{Index, IndexWriter, ReloadPolicy, TantivyDocument};
use tantivy_jieba::JiebaTokenizer;

pub struct SchemaFields {
    pub chunk_id: Field,
    pub content: Field,
    pub file_name: Field,
    pub source_file_path: Field,
    pub chunk_index: Field,
    pub start_char_offset: Field,
    pub end_char_offset: Field,
}

pub struct TantivyEngine {
    pub index: Index,
    pub writer: IndexWriter,
    pub fields: SchemaFields,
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

        let fields = SchemaFields {
            chunk_id: schema.get_field("chunk_id")?,
            content: schema.get_field("content")?,
            file_name: schema.get_field("file_name")?,
            source_file_path: schema.get_field("source_file_path")?,
            chunk_index: schema.get_field("chunk_index")?,
            start_char_offset: schema.get_field("start_char_offset")?,
            end_char_offset: schema.get_field("end_char_offset")?,
        };

        Ok(Self {
            index,
            writer,
            fields,
        })
    }

    /// 构建索引 Schema
    fn build_schema() -> Schema {
        let mut schema_builder = Schema::builder();
        
        let string_options = TextOptions::default().set_stored();
        schema_builder.add_text_field("chunk_id", string_options.clone());
        schema_builder.add_text_field("source_file_path", string_options);
        
        let text_options = TextOptions::default()
            .set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer("jieba")
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions),
            )
            .set_stored(); // set_stored() 允许检索后直接取回原文，无需查 SQLite

        schema_builder.add_text_field("content", text_options.clone());
        schema_builder.add_text_field("file_name", text_options);

        let int_options = NumericOptions::default().set_indexed().set_stored();
        schema_builder.add_u64_field("chunk_index", int_options.clone());
        schema_builder.add_u64_field("start_char_offset", int_options.clone());
        schema_builder.add_u64_field("end_char_offset", int_options);

        schema_builder.build()
    }

    /// 批量写入 Chunks
    pub fn add_chunks(&mut self, chunks: &[ChunkMetadata]) -> Result<(), tantivy::TantivyError> {
        for chunk in chunks {

            let mut doc = TantivyDocument::default();

            doc.add_text(self.fields.chunk_id, &chunk.chunk_id);
            doc.add_text(self.fields.content, &chunk.content);
            doc.add_text(self.fields.file_name, &chunk.file_name);
            doc.add_text(self.fields.source_file_path, &chunk.source_file_path);

            doc.add_u64(self.fields.chunk_index, chunk.chunk_index as u64);
            doc.add_u64(
                self.fields.start_char_offset,
                chunk.start_char_offset as u64,
            );
            doc.add_u64(self.fields.end_char_offset, chunk.end_char_offset as u64);

            self.writer.add_document(doc)?;
        }
        Ok(())
    }

    /// 提交写入
    pub fn commit(&mut self) -> Result<(), tantivy::TantivyError> {
        self.writer.commit()?;
        Ok(())
    }
    pub fn get_searcher(&self) -> Result<tantivy::Searcher> {
        let reader = self
            .index
            .reader_builder()
            .reload_policy(ReloadPolicy::OnCommitWithDelay)
            .try_into()?;

        Ok(reader.searcher())
    }

    /// 执行 BM25 关键词搜索, 返回 chunkid 和secore
    pub fn search(
        &self,
        searcher: &tantivy::Searcher,
        query_str: &str,
        limit: usize,
    ) -> Result<Vec<(String, f32)>, Box<dyn std::error::Error>> {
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

        let collector = TopDocs::with_limit(limit);
        let top_docs = searcher.search(&query, &collector)?;

        let mut results = Vec::with_capacity(top_docs.len());

        for (score, doc_address) in top_docs {
            // 从 Searcher 中获取文档
            let doc: TantivyDocument = searcher.doc(doc_address)?;

            // 提取 chunk_id
            if let Some(value) = doc.get_first(self.fields.chunk_id) {
                if let Some(chunk_id) = value.as_str() {
                    results.push((chunk_id.to_string(), score));
                }
            }
        }

        Ok(results)
    }
}

use std::path::Path;
use tantivy::schema::*;
use tantivy::{Index, IndexWriter, TantivyDocument};
use tantivy_jieba::JiebaTokenizer;
use crate::data::db_sqlite::ChunkMetadata;

// 1. 缓存 Field 对象 (极致性能优化的关键)
// 每次通过名字查找 Field 都有微小开销，在写入 70 万条数据时，提前缓存能节省大量时间。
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
    pub fn new(index_path: &Path, heap_size_bytes: usize) -> Result<Self, Box<dyn std::error::Error>> {
        // 构建 Schema
        let schema = Self::build_schema();

        // 创建或打开索引目录
        let index = if index_path.exists() {
            Index::open_in_dir(index_path)?
        } else {
            std::fs::create_dir_all(index_path)?;
            Index::create_in_dir(index_path, schema.clone())?
        };

        // 🌟 核心：注册中文分词器 "jieba"
        index.tokenizers().register("jieba", JiebaTokenizer::default());

        // 获取 IndexWriter
        // heap_size_bytes 决定了内存中缓冲区的容量，对于 2GiB 数据，建议设置 100MB - 200MB
        let writer = index.writer(heap_size_bytes)?;

        // 提取并缓存 Field 对象
        let fields = SchemaFields {
            chunk_id: schema.get_field("chunk_id")?,
            content: schema.get_field("content")?,
            file_name: schema.get_field("file_name")?,
            source_file_path: schema.get_field("source_file_path")?,
            chunk_index: schema.get_field("chunk_index")?,
            start_char_offset: schema.get_field("start_char_offset")?,
            end_char_offset: schema.get_field("end_char_offset")?,
        };

        Ok(Self { index, writer, fields })
    }

    /// 构建索引 Schema
    fn build_schema() -> Schema {
        let mut schema_builder = Schema::builder();

        // 不分词的字符串字段 (相当于 SQL 的 VARCHAR，用于精确匹配和存储)
        let string_options = TextOptions::default().set_stored();
        schema_builder.add_text_field("chunk_id", string_options.clone());
        schema_builder.add_text_field("source_file_path", string_options);

        // 🌟 核心：需要中文分词的文本字段
        let text_options = TextOptions::default()
            .set_indexing_options(
                TextFieldIndexing::default()
                    .set_tokenizer("jieba") // 指定使用我们注册的结巴分词器
                    // WithFreqsAndPositions: 记录词频和位置，这是支持“短语搜索”和“高亮显示”的前提
                    .set_index_option(IndexRecordOption::WithFreqsAndPositions)
            )
            .set_stored(); // set_stored() 允许检索后直接取回原文，无需查 SQLite

        schema_builder.add_text_field("content", text_options.clone());
        schema_builder.add_text_field("file_name", text_options);

        // 数值字段 (Tantivy 没有 usize，统一使用 u64)
        let int_options = NumericOptions::default().set_indexed().set_stored();
        schema_builder.add_u64_field("chunk_index", int_options.clone());
        schema_builder.add_u64_field("start_char_offset", int_options.clone());
        schema_builder.add_u64_field("end_char_offset", int_options);

        schema_builder.build()
    }

    /// 批量写入 Chunks
    pub fn add_chunks(&mut self, chunks: &[ChunkMetadata]) -> Result<(), tantivy::TantivyError> {
        for chunk in chunks {
            // 在 Tantivy 0.22+ 中，推荐使用 TantivyDocument
            let mut doc = TantivyDocument::default();

            doc.add_text(self.fields.chunk_id, &chunk.chunk_id);
            doc.add_text(self.fields.content, &chunk.content);
            doc.add_text(self.fields.file_name, &chunk.file_name);
            doc.add_text(self.fields.source_file_path, &chunk.source_file_path);

            // Rust 的 usize 转为 Tantivy 的 u64
            doc.add_u64(self.fields.chunk_index, chunk.chunk_index as u64);
            doc.add_u64(self.fields.start_char_offset, chunk.start_char_offset as u64);
            doc.add_u64(self.fields.end_char_offset, chunk.end_char_offset as u64);

            // 将文档加入 Writer 的内存缓冲区
            self.writer.add_document(doc)?;
        }
        Ok(())
    }

    /// 提交写入 (将内存缓冲区的数据刷入磁盘并生成倒排索引)
    pub fn commit(&mut self) -> Result<(), tantivy::TantivyError> {
        self.writer.commit()?;
        // 提交后，建议重新加载 IndexReader 以便立刻能搜索到新数据
        // (如果你的 Searcher 是长连接，需要调用 reader.reload())
        Ok(())
    }
}

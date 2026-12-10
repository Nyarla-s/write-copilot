# Writer Copilot

一个基于 **RAG（检索增强生成）** 的本地写作助手(文本存储 sqlite, BM25搜索Tantivy, 向量检索USearch )。导入本地文本文件，通过关键字或长句进行精准/模糊检索，将匹配内容连同提示词一起发送给大模型，实现续写、润色或自定义生成。你在编辑器中保存的内容也会自动纳入本地知识库，持续积累写作素材。

> **当前状态**：编辑器功能较为粗糙，仅支持无格式纯文本（`.txt`）的编辑与保存。需要gpu0 是英伟达显卡, 否则会使用cpu进行向量化和推理

![img.png](readmeassets/img.png)
ui的文字可能会换成更容易理解的暂时这个样子
---

## 📦 用户指南

### 前置依赖

- **CUDA Toolkit 12.8**
  下载地址：https://developer.nvidia.com/cuda-12-8-0-download-archive

### 本地模型准备

需要在本地放置两个模型（均为 `safetensors` 格式），包含以下三个文件：

| 文件 | 说明 |
|------|------|
| `config.json` | 模型配置 |
| `tokenizer.json` | 分词器 |
| `model.safetensors` | 模型权重 |

#### 1. 向量化嵌入模型（Embedding）

- **架构**：XLM-RoBERTa
- **存放路径**：`%USERPROFILE%\.writer-copilot\embedd\bge-m3\`
- **推荐模型**：[BAAI/bge-small-zh-v1.5](https://huggingface.co/BAAI/bge-small-zh-v1.5/tree/main)
- 
> **注意**：更换Embedding模型后原来的usearch索引将失效,需要全量重新向量化导入
> 
#### 2. 重排序模型（Reranker）

- **架构**：BERT / XLM-RoBERTa
- **存放路径**：`%USERPROFILE%\.writer-copilot\embedd\reranker\`
- **推荐模型**：[BAAI/bge-reranker-v2-m3](https://huggingface.co/BAAI/bge-reranker-v2-m3/tree/main)

### 应用数据目录

| 内容 | 路径 |
|------|------|
| 模型文件 | `%USERPROFILE%\.writer-copilot\` |


> **提示**：在 Windows 文件资源管理器的地址栏输入 `%USERPROFILE%`，即可快速定位到用户目录，手动创建上述文件夹即可。运行日志,大模型 API Key,导入的文档数据会在运行时存放在这个目录

---

## 🛠️ 开发者指南

### 环境要求

| 依赖 | 版本 |
|------|------|
| Rust | `1.99.0` |
| CUDA Toolkit | `12.8` |

### 构建配置

在 `src-tauri/.cargo/config.toml` 中配置 CUDA 环境变量（请根据实际安装路径修改）：

```toml
[env]
CUDA_PATH           = "C:\\Program Files\\NVIDIA GPU Computing Toolkit\\CUDA\\v12.8"
NVCC                = "C:\\Program Files\\NVIDIA GPU Computing Toolkit\\CUDA\\v12.8\\bin\\nvcc.exe"
CUDARC_CUDA_VERSION = "12080"
CUDA_COMPUTE_CAP    = "120"

[build]
rustflags = ["-C", "target-feature=+crt-static"]
```

---

## 📋 功能概览

- ✅ 导入本地 `.txt` 文件构建知识库
- ✅ 关键字 / 长句检索（精准 & 模糊匹配）
- ✅ 检索结果 + 提示词打包发送至大模型
- ✅ 支持续写、润色、自定义指令
- ✅ 编辑保存的内容自动回写知识库
- ⚠️ 编辑器仅支持纯文本，无富文本格式

---

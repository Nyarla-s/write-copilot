import { useState, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  AppShell,
  Burger,
  Button,
  TextInput,
  Textarea,
  Title,
  Text,
  Paper,
  Divider,
  Stack,
  Group,
  ScrollArea,
  ActionIcon,
  Tooltip,
  Card,
  Loader,
  Progress,
  Select,
  Modal,
  Checkbox,
} from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import QuillEditor, { QuillEditorRef } from "./components/QuillEditor";

// 定义 ChunkMetadata 类型
interface ChunkMetadata {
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
type SearchResult = [ChunkMetadata, number];

// 进度事件类型
interface ProgressEvent {
  phase: "start" | "processing" | "committing" | "complete";
  current: number;
  total: number;
  message: string;
}

// 向量化进度事件类型
interface EmbedProgressEvent {
  phase: "start" | "embedding" | "embedding_done" | "updating_status" | "complete" | "error";
  current: number;
  total: number;
  message: string;
}

// LLM Provider 配置
interface LLMConfigIn {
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
interface Prompt {
  id: number | null;
  name: string;
  summary: string;
  content: string;
}

// 最后使用的 LLM 配置
interface LastUsed {
  provider: string;
  modelName: string;
  promptId: number;
}

function App() {
  const [selectedDir, setSelectedDir] = useState<string | null>(null);
  const [navbarOpened, { toggle: toggleNavbar }] = useDisclosure(true);
  const [asideOpened, { toggle: toggleAside }] = useDisclosure(true);

  // 搜索相关状态
  const [searchKeyword, setSearchKeyword] = useState("");
  const [searchResults, setSearchResults] = useState<SearchResult[]>([]);
  const [isSearching, setIsSearching] = useState(false);
  const [selectedChunk, setSelectedChunk] = useState<SearchResult | null>(null);
  const [useRerank, setUseRerank] = useState(false);

  // 智能搜索相关状态
  const lastSelectionRef = useRef<{ index: number; length: number } | null>(null);
  const cursorTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const lastSmartSearchKeywordRef = useRef<string>("");
  const [chatResponse, setChatResponse] = useState<string>("");
  
  // 使用 ref 保存最新的 provider/model/prompt 值，避免闭包问题
  const selectedProviderRef = useRef<string | null>(null);
  const selectedModelRef = useRef<string | null>(null);
  const selectedPromptRef = useRef<number | null>(null);
  
  // 添加 ref 用于从 DOM 中读取 Select 组件的值
  const providerSelectRef = useRef<any>(null);
  const modelSelectRef = useRef<any>(null);
  const promptSelectRef = useRef<any>(null);

  // 进度相关状态
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [isProcessing, setIsProcessing] = useState(false);

  // 向量化进度相关状态
  const [embedProgress, setEmbedProgress] = useState<EmbedProgressEvent | null>(null);
  const [isEmbedding, setIsEmbedding] = useState(false);

  // 主内容区文本状态
  const [isContentSaving, setIsContentSaving] = useState(false);
  const editorRef = useRef<QuillEditorRef>(null);

  // AI Providers 下拉框状态
  const [providers, setProviders] = useState<string[]>([]);
  const [selectedProvider, setSelectedProvider] = useState<string | null>(null);
  const [showProviderModal, setShowProviderModal] = useState(false);

  // AI Models 下拉框状态
  const [models, setModels] = useState<string[]>([]);
  const [selectedModel, setSelectedModel] = useState<string | null>(null);

  // Prompts 下拉框状态
  const [prompts, setPrompts] = useState<Prompt[]>([]);
  const [selectedPrompt, setSelectedPrompt] = useState<number | null>(null);

  // 添加 Provider 表单状态
  const [showAddProviderModal, setShowAddProviderModal] = useState(false);
  const [isEditMode, setIsEditMode] = useState(false);
  const [addForm, setAddForm] = useState({
    api_key: "",
    base_url: "",
    provider_name: "",
    completions_url: "",
    models_list_fetch_url: "",
  });
  const [isTesting, setIsTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; message: string } | null>(null);
  const [isTestPassed, setIsTestPassed] = useState(false);
  const [showTestWarningModal, setShowTestWarningModal] = useState(false);

  // Prompt 表单状态
  const [showPromptModal, setShowPromptModal] = useState(false);
  const [isPromptEditMode, setIsPromptEditMode] = useState(false);
  const [promptForm, setPromptForm] = useState({
    id: null as number | null,
    name: "",
    summary: "",
    content: "",
  });
  const [isPromptSaving, setIsPromptSaving] = useState(false);
  const [showDeletePromptConfirmModal, setShowDeletePromptConfirmModal] = useState(false);
  const [isPromptDeleting, setIsPromptDeleting] = useState(false);
  const [isRefreshingPrompts, setIsRefreshingPrompts] = useState(false);
  const [showOverwritePromptConfirmModal, setShowOverwritePromptConfirmModal] = useState(false);
  const [isSaving, setIsSaving] = useState(false);

  // 同步更新 ref 的值，避免闭包问题
  useEffect(() => {
    console.log('selectedProvider changed:', selectedProvider);
    selectedProviderRef.current = selectedProvider;
  }, [selectedProvider]);

  useEffect(() => {
    console.log('selectedModel changed:', selectedModel);
    selectedModelRef.current = selectedModel;
  }, [selectedModel]);

  useEffect(() => {
    console.log('selectedPrompt changed:', selectedPrompt);
    selectedPromptRef.current = selectedPrompt;
  }, [selectedPrompt]);

  // 监听进度事件
  useEffect(() => {
    const unlisten = listen<ProgressEvent>("save-progress", (event) => {
      setProgress(event.payload);
      if (event.payload.phase === "complete") {
        // 数据库保存完成，开始向量化
        setIsEmbedding(true);
        setEmbedProgress(null);
        // 延迟隐藏保存进度条
        setTimeout(() => {
          setProgress(null);
        }, 1000);
      }
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // 监听向量化进度事件
  useEffect(() => {
    const unlisten = listen<EmbedProgressEvent>("embed-progress", (event) => {
      setEmbedProgress(event.payload);
      if (event.payload.phase === "complete" || event.payload.phase === "error") {
        // 向量化完成或失败，延迟隐藏进度条
        setTimeout(() => {
          setIsEmbedding(false);
          setIsProcessing(false);
        }, 2000);
      }
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // 应用启动初始化
  useEffect(() => {
    const initializeApp = async () => {
      // 延迟1秒后开始初始化
      await new Promise((resolve) => setTimeout(resolve, 1000));

      try {
        // 1. 刷新 providers
        const providersResult = await invoke<string[]>("list_ai_providers");
        setProviders(providersResult);

        if (providersResult.length === 0) {
          return;
        }

        // 2. 获取上次使用的配置
        let lastUsed: { provider: string; modelName: string; promptId: number } | null = null;
        try {
          lastUsed = await invoke<{ provider: string; modelName: string; promptId: number } | null>(
            "get_last_used_llm_cfg"
          );
        } catch (e) {
          console.error("获取最后使用的配置失败:", e);
        }

        // 3. 设置 provider 选中状态
        // 注意：设置 selectedProvider 会触发另一个 useEffect 来加载 models
        if (lastUsed && providersResult.includes(lastUsed.provider)) {
          setSelectedProvider(lastUsed.provider);
        } else {
          setSelectedProvider(providersResult[0]);
        }

        // 4. 刷新 prompts 并设置选中状态
        const promptsResult = await invoke<Prompt[]>("get_all_prompts");
        setPrompts(promptsResult);

        let selectedPromptValue: number | null = null;
        if (lastUsed && promptsResult.some((p) => p.id === lastUsed.promptId)) {
          selectedPromptValue = lastUsed.promptId;
        } else if (promptsResult.length > 0) {
          selectedPromptValue = promptsResult[0].id;
        }
        setSelectedPrompt(selectedPromptValue);

        // 5. 如果有 lastUsed，延迟设置 model 选中状态
        // 等待 useEffect 加载完 models 后再设置
        if (lastUsed) {
          await new Promise((resolve) => setTimeout(resolve, 500));
          setSelectedModel(lastUsed.modelName);
        }
      } catch (e) {
        console.error("应用初始化失败:", e);
      }
    };

    initializeApp();
  }, []);

  // 加载 Prompts
  const loadPrompts = async () => {
    try {
      const result = await invoke<Prompt[]>("get_all_prompts");
      setPrompts(result);
    } catch (e) {
      console.error("获取 Prompts 失败:", e);
    }
  };

  // 刷新 Models
  const [isRefreshingModels, setIsRefreshingModels] = useState(false);
  const handleRefreshModels = async () => {
    if (!selectedProvider || isRefreshingModels) return;
    setIsRefreshingModels(true);
    try {
      const result = await invoke<string[]>("list_llm_by_provider", { provider: selectedProvider });
      setModels(result);
      // 刷新后选中第一个
      if (result.length > 0) {
        setSelectedModel(result[0]);
      } else {
        setSelectedModel(null);
      }
    } catch (e) {
      console.error("刷新 Models 失败:", e);
    } finally {
      setIsRefreshingModels(false);
    }
  };

  // 打开添加 Prompt 弹窗
  const openAddPromptModal = () => {
    setPromptForm({ id: null, name: "", summary: "", content: "" });
    setIsPromptEditMode(false);
    setShowPromptModal(true);
  };

  // 打开编辑 Prompt 弹窗
  const openEditPromptModal = () => {
    if (selectedPrompt === null) return;
    const prompt = prompts.find((p) => p.id === selectedPrompt);
    if (!prompt) return;
    setPromptForm({
      id: prompt.id,
      name: prompt.name,
      summary: prompt.summary,
      content: prompt.content,
    });
    setIsPromptEditMode(true);
    setShowPromptModal(true);
  };

  // 保存 Prompt
  const handleSavePrompt = async () => {
    if (!promptForm.name.trim() || !promptForm.content.trim()) {
      alert("name 和 content 为必填项");
      return;
    }
    
    // 添加模式下检查名字是否重复
    if (!isPromptEditMode) {
      const existingPrompt = prompts.find(p => p.name === promptForm.name.trim());
      if (existingPrompt) {
        setShowOverwritePromptConfirmModal(true);
        return;
      }
    }
    
    await doSavePrompt();
  };

  // 确认覆盖保存
  const handleConfirmOverwritePrompt = async () => {
    setShowOverwritePromptConfirmModal(false);
    await doSavePrompt();
  };

  // 实际执行保存
  const doSavePrompt = async () => {
    setIsPromptSaving(true);
    try {
      const payload: Prompt = {
        id: isPromptEditMode ? promptForm.id : null,
        name: promptForm.name.trim(),
        summary: promptForm.summary.trim(),
        content: promptForm.content.trim(),
      };
      const newId = await invoke<number>("add_or_update_a_prompt", { promptPayload: payload });
      await loadPrompts();
      // 新增模式下默认选中新添加的 prompt
      if (!isPromptEditMode && newId) {
        setSelectedPrompt(newId);
      }
      setShowPromptModal(false);
    } catch (e) {
      console.error("保存 Prompt 失败:", e);
      alert(`保存失败: ${e}`);
    } finally {
      setIsPromptSaving(false);
    }
  };

  // 删除 Prompt
  const handleDeletePrompt = () => {
    if (selectedPrompt === null) return;
    setShowDeletePromptConfirmModal(true);
  };

  const handleConfirmDeletePrompt = async () => {
    if (selectedPrompt === null) return;
    const prompt = prompts.find((p) => p.id === selectedPrompt);
    if (!prompt) return;
    setShowDeletePromptConfirmModal(false);
    setIsPromptDeleting(true);
    try {
      await invoke<number>("delete_a_prompt", { promptPayload: prompt });
      setSelectedPrompt(null);
      await loadPrompts();
    } catch (e) {
      console.error("删除 Prompt 失败:", e);
      alert(`删除失败: ${e}`);
    } finally {
      setIsPromptDeleting(false);
    }
  };

  // 刷新 Prompts
  const handleRefreshPrompts = async () => {
    if (isRefreshingPrompts) return;
    setIsRefreshingPrompts(true);
    try {
      const result = await invoke<Prompt[]>("get_all_prompts");
      setPrompts(result);
      // 如果当前选中的 prompt 不在新列表中，选中第一条
      if (selectedPrompt !== null && !result.some((p) => p.id === selectedPrompt)) {
        setSelectedPrompt(result.length > 0 ? result[0].id : null);
      }
    } catch (e) {
      console.error("刷新 Prompts 失败:", e);
    } finally {
      setIsRefreshingPrompts(false);
    }
  };

  // 监听 provider、model、prompt 变化，保存最后使用的配置
  useEffect(() => {
    // 只有当三个值都有效时才保存
    if (!selectedProvider || !selectedModel || selectedPrompt === null) {
      return;
    }

    const saveLastUsed = async () => {
      try {
        const lastUsed: LastUsed = {
          provider: selectedProvider,
          modelName: selectedModel,
          promptId: selectedPrompt,
        };
        await invoke<boolean>("set_update_last_used_llm_cfg", { used: lastUsed });
      } catch (e) {
        console.error("保存最后使用的配置失败:", e);
      }
    };

    saveLastUsed();
  }, [selectedProvider, selectedModel, selectedPrompt]);

  // 当 provider 改变时加载对应的 models
  useEffect(() => {
    if (!selectedProvider) {
      setModels([]);
      setSelectedModel(null);
      return;
    }
    // 清空旧的 models 和选中值
    setModels([]);
    setSelectedModel(null);
    (async () => {
      try {
        const result = await invoke<string[]>("list_llm_by_provider", { provider: selectedProvider });
        setModels(result);
        // 自动选择第一个
        if (result.length > 0) {
          setSelectedModel(result[0]);
        }
      } catch (e) {
        console.error("获取 Models 失败:", e);
        setModels([]);
      }
    })();
  }, [selectedProvider]);

  // 保存主内容
  const handleSaveContent = async () => {
    setIsContentSaving(true);
    try {
      if (editorRef.current) {
        const plainText = editorRef.current.getText();
        
        // 打开保存对话框，让用户选择路径和输入文件名
        const filePath = await save({
          title: "保存文件",
          defaultPath: "untitled.txt",
          filters: [
            { name: "文本文件", extensions: ["txt"] },
            { name: "所有文件", extensions: ["*"] },
          ],
        });
        
        if (filePath) {
          // 调用后端 Tauri 函数写入文件
          await invoke("save_text_file", {
            filePath: filePath,
            content: plainText,
          });
          console.log("文件保存成功:", filePath);
          
          // 提取父目录路径
          const parentDir = filePath.substring(0, filePath.lastIndexOf(filePath.includes('\\') ? '\\' : '/'));
          console.log("父目录:", parentDir);
          
          // 调用 set_work_dir 处理该目录
          await invoke("set_work_dir", {
            path: parentDir,
          });
          console.log("set_work_dir 调用成功");
        }
      }
    } catch (e) {
      console.error("保存失败:", e);
      alert(`保存失败: ${e}`);
    } finally {
      setIsContentSaving(false);
    }
  };

  // 搜索功能
  const handleSearch = async () => {
    if (!searchKeyword.trim()) return;
    setIsSearching(true);
    try {
      const results = await invoke<SearchResult[]>("search_in", {
        keyWord: searchKeyword,
        useRerank: useRerank,
      });
      setSearchResults(results);
    } catch (e) {
      console.error("搜索失败:", e);
      setSearchResults([]);
    } finally {
      setIsSearching(false);
    }
  };

  // 智能搜索：处理光标选择变化
  const handleSelectionChange = (selection: { index: number; length: number } | null) => {
    // 清除之前的定时器
    if (cursorTimerRef.current) {
      clearTimeout(cursorTimerRef.current);
      cursorTimerRef.current = null;
    }

    // 如果没有选择或编辑器没有准备好，直接返回
    if (!selection || !editorRef.current) {
      lastSelectionRef.current = null;
      return;
    }

    // 保存当前选择
    lastSelectionRef.current = selection;

    // 设置3秒定时器
    cursorTimerRef.current = setTimeout(() => {
      if (!editorRef.current || !lastSelectionRef.current) return;

      console.log('Smart search triggered, checking refs:');
      console.log('  selectedProviderRef:', selectedProviderRef.current);
      console.log('  selectedModelRef:', selectedModelRef.current);
      console.log('  selectedPromptRef:', selectedPromptRef.current);
      
      // 直接从 Select 组件的 ref 中读取当前值
      const currentProvider = providerSelectRef.current?.value || selectedProviderRef.current;
      const currentModel = modelSelectRef.current?.value || selectedModelRef.current;
      const currentPrompt = promptSelectRef.current?.value ? Number(promptSelectRef.current.value) : selectedPromptRef.current;
      
      console.log('  currentProvider:', currentProvider);
      console.log('  currentModel:', currentModel);
      console.log('  currentPrompt:', currentPrompt);

      // 使用当前光标位置获取文本
      const selection = editorRef.current.getSelection();
      if (!selection) return;
      const cursorIndex = selection.index;
      const textLength = cursorIndex;
      
      if (textLength === 0) return;

      // 获取光标前所有文本
      const fullText = editorRef.current.getText(0, textLength);
      
      // 检查非空字符数量
      const nonEmptyChars = fullText.replace(/\s/g, "");
      
      if (nonEmptyChars.length >= 50) {
        // 取最后50个非空字符作为搜索关键词
        const searchKeyword = nonEmptyChars.slice(-50);
        
        // 检查是否与上次搜索的关键词相同
        if (searchKeyword === lastSmartSearchKeywordRef.current) {
          console.log("智能搜索跳过：关键词未变化");
          return;
        }
        
        console.log("智能搜索触发:", searchKeyword);
        
        // 保存当前搜索关键词
        lastSmartSearchKeywordRef.current = searchKeyword;
        
        // 调用搜索接口
        invoke<SearchResult[]>("search_in", {
          keyWord: searchKeyword,
          useRerank: true,
        })
          .then((results) => {
            setSearchResults(results);
            console.log("智能搜索结果:", results.length, "条");
            console.log("selectedProvider:", currentProvider);
            console.log("selectedPrompt:", currentPrompt);
            console.log("selectedModel:", currentModel);
            // 如果有结果，调用 chat_with_agent_comp
            if (results.length > 0 && currentProvider && currentModel && currentPrompt) {
              // 生成 uuid 作为 conversion_id
              const conversionId = crypto.randomUUID();
              
              // 取分数最高的三段内容作为 write_hint
              const writeHint = results
                .slice(0, 3)
                .map(([chunk]) => chunk.content);
              
              // 构建 ChatRequestDto
              const chatPayload = {
                conversionId: conversionId,
                userMessage: searchKeyword,
                provider: currentProvider,
                modelName: currentModel,
                promptId: currentPrompt,
                writeHint: writeHint,
              };
              
              console.log("调用 chat_with_agent_comp:", chatPayload);
              
              // 调用 chat_with_agent_comp
              invoke<string>("chat_with_agent_comp", {
                chatPayload: chatPayload,
              })
                .then((response) => {
                  console.log("chat_with_agent_comp 响应:", response);
                  // 去掉空行和多余空格
                  const cleanedResponse = response
                    .split('\n')
                    .map(line => line.trim())
                    .filter(line => line.length > 0)
                    .join('\n');
                  setChatResponse(cleanedResponse);
                })
                .catch((e) => {
                  console.error("chat_with_agent_comp 失败:", e);
                  setChatResponse(`错误: ${e}`);
                });
            }
          })
          .catch((e) => {
            console.error("智能搜索失败:", e);
          });
      }
    }, 3000);
  };



  const handleSelectDirectory = async () => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "选择目录",
      });
      if (selected) {
        const dirPath = selected as string;
        setSelectedDir(dirPath);
        setIsProcessing(true);
        setProgress(null);
        const result = await invoke<string>("set_work_dir", { path: dirPath });
        console.log("set_work_dir result:", result);
      }
    } catch (e) {
      console.error(e);
      setIsProcessing(false);
    }
  };

  // 打开添加 Provider 弹窗
  const openAddProviderModal = () => {
    setAddForm({
      api_key: "",
      base_url: "",
      provider_name: "",
      completions_url: "",
      models_list_fetch_url: "",
    });
    setTestResult(null);
    setIsTestPassed(false);
    setIsEditMode(false);
    setShowAddProviderModal(true);
  };

  // 打开编辑 Provider 弹窗
  const openEditProviderModal = async () => {
    if (!selectedProvider) return;
    setTestResult(null);
    setIsTestPassed(false);
    setIsEditMode(true);
    try {
      const config = await invoke<{
        api_key: string;
        base_url: string;
        provider_name: string;
        completions_url: string;
        models_list_fetch_url: string;
      }>("get_ai_provider_config", { providerName: selectedProvider });
      setAddForm({
        api_key: config.api_key,
        base_url: config.base_url,
        provider_name: config.provider_name,
        completions_url: config.completions_url || "",
        models_list_fetch_url: config.models_list_fetch_url || "",
      });
      setShowAddProviderModal(true);
    } catch (e) {
      console.error("获取 Provider 配置失败:", e);
    }
  };

  // 覆盖确认状态
  const [showOverwriteConfirmModal, setShowOverwriteConfirmModal] = useState(false);

  // 刷新 Providers
  const [isRefreshing, setIsRefreshing] = useState(false);
  const handleRefreshProviders = async () => {
    if (isRefreshing) return;
    setIsRefreshing(true);
    try {
      const result = await invoke<string[]>("list_ai_providers");
      setProviders(result);
      // 如果当前选中的 provider 不在新列表中，清空选中状态
      if (selectedProvider && !result.includes(selectedProvider)) {
        setSelectedProvider(null);
        setSelectedModel(null);
        setModels([]);
      }
    } catch (e) {
      console.error("刷新 Providers 失败:", e);
    } finally {
      setIsRefreshing(false);
    }
  };

  // 删除 Provider
  const [isDeleting, setIsDeleting] = useState(false);
  const [showDeleteConfirmModal, setShowDeleteConfirmModal] = useState(false);
  const handleDeleteProvider = () => {
    if (!selectedProvider || isDeleting) return;
    setShowDeleteConfirmModal(true);
  };
  const handleConfirmDelete = async () => {
    if (!selectedProvider) return;
    setShowDeleteConfirmModal(false);
    setIsDeleting(true);
    try {
      await invoke<string>("delete_ai_provider", { providerName: selectedProvider });
      // 清空选中状态
      setSelectedProvider(null);
      setSelectedModel(null);
      setModels([]);
      // 刷新 providers 列表
      const result = await invoke<string[]>("list_ai_providers");
      setProviders(result);
    } catch (e) {
      console.error("删除 Provider 失败:", e);
      alert(`删除失败: ${e}`);
    } finally {
      setIsDeleting(false);
    }
  };

  // 测试连接
  const handleTestConnection = async () => {
    if (!addForm.base_url || !addForm.api_key) {
      setTestResult({ ok: false, message: "请填写 base_url 和 api_key" });
      return;
    }
    setIsTesting(true);
    setTestResult(null);
    setIsTestPassed(false);
    try {
      const modelsPath = addForm.models_list_fetch_url.trim() || "/models";
      const url = addForm.base_url.replace(/\/+$/, "") + "/" + modelsPath.replace(/^\/+/, "");
      const response = await fetch(url, {
        method: "GET",
        headers: {
          "Accept": "application/json",
          "Authorization": `Bearer ${addForm.api_key}`,
        },
      });
      if (response.ok) {
        const data = await response.json();
        const modelCount = data?.data?.length ?? 0;
        setTestResult({ ok: true, message: `连接成功！获取到 ${modelCount} 个模型` });
        setIsTestPassed(true);
      } else {
        const text = await response.text();
        setTestResult({ ok: false, message: `请求失败 (${response.status}): ${text.slice(0, 200)}` });
        setIsTestPassed(false);
      }
    } catch (e) {
      setTestResult({ ok: false, message: `请求异常: ${e instanceof Error ? e.message : String(e)}` });
      setIsTestPassed(false);
    } finally {
      setIsTesting(false);
    }
  };

  // 确认保存 Provider
  // 确认保存 Provider（实际执行保存的逻辑）
  const doSaveProvider = async () => {
    setIsSaving(true);
    setTestResult(null);
    try {
      const config: LLMConfigIn = {
        api_key: addForm.api_key,
        base_url: addForm.base_url,
        provider_name: addForm.provider_name,
        completions_url: addForm.completions_url || undefined,
        models_list_fetch_url: addForm.models_list_fetch_url.trim() || "/models",
      };
      await invoke<string>("add_update_llm_provider", { conId: config });
      // 刷新 providers 列表
      const result = await invoke<string[]>("list_ai_providers");
      setProviders(result);
      // 新增模式下默认选中新添加的 provider 并加载 models
      if (!isEditMode) {
        const newProviderName = addForm.provider_name;
        setSelectedProvider(newProviderName);
        // 直接加载新 provider 的 models
        try {
          const modelsResult = await invoke<string[]>("list_llm_by_provider", { provider: newProviderName });
          setModels(modelsResult);
          if (modelsResult.length > 0) {
            setSelectedModel(modelsResult[0]);
          }
        } catch (e) {
          console.error("获取 Models 失败:", e);
        }
      }
      setShowAddProviderModal(false);
    } catch (e) {
      setTestResult({ ok: false, message: `保存失败: ${e instanceof Error ? e.message : String(e)}` });
    } finally {
      setIsSaving(false);
    }
  };

  // 保存 Provider（检查是否需要覆盖确认）
  const handleSaveProvider = async () => {
    if (!addForm.api_key || !addForm.base_url || !addForm.provider_name) {
      setTestResult({ ok: false, message: "api_key、base_url、provider_name 为必填项" });
      return;
    }
    // 如果是添加模式且 provider name 已存在，显示覆盖确认弹窗
    if (!isEditMode && providers.includes(addForm.provider_name)) {
      setShowOverwriteConfirmModal(true);
      return;
    }
    // 如果测试未通过或未测试，显示警告弹窗
    if (!isTestPassed) {
      setShowTestWarningModal(true);
      return;
    }
    await doSaveProvider();
  };

  // 确认忽略测试警告保存
  const handleConfirmSaveWithoutTest = async () => {
    setShowTestWarningModal(false);
    await doSaveProvider();
  };

  // 确认覆盖保存
  const handleConfirmOverwrite = async () => {
    setShowOverwriteConfirmModal(false);
    await doSaveProvider();
  };

  return (
    <>
      <AppShell
      header={{ height: 56 }}
      navbar={{
        width: 280,
        breakpoint: "sm",
        collapsed: { mobile: !navbarOpened, desktop: !navbarOpened },
      }}
      aside={{
        width: 300,
        breakpoint: "sm",
        collapsed: { mobile: !asideOpened, desktop: !asideOpened },
      }}
      padding="md"
    >
      {/* 顶部 Header */}
      <AppShell.Header>
        <Group h="100%" px="md" justify="space-between">
          <Group gap="sm">
            <Burger
              opened={navbarOpened}
              onClick={toggleNavbar}
              hiddenFrom="sm"
              size="sm"
            />
            <Tooltip label="切换左侧栏">
              <ActionIcon
                variant="subtle"
                size="lg"
                onClick={toggleNavbar}
                visibleFrom="sm"
              >
                ☰
              </ActionIcon>
            </Tooltip>
            <Title order={3}>Write Copilot</Title>
          </Group>

          <Group gap="sm">
            <Tooltip label="切换右侧栏">
              <ActionIcon
                variant="subtle"
                size="lg"
                onClick={toggleAside}
                visibleFrom="sm"
              >
                ☰
              </ActionIcon>
            </Tooltip>
          </Group>
        </Group>
      </AppShell.Header>

      {/* 左侧列 - 导航 / 文件列表 */}
      <AppShell.Navbar p="md">
        <ScrollArea flex={1}>
          <Stack gap="sm">
            <Stack gap={2}>
              <Group justify="space-between" align="center">
                <Text size="sm" fw={500}>Providers</Text>
                <Group gap={4}>
                  <Tooltip label="添加 Provider">
                    <ActionIcon
                      variant="subtle"
                      size="sm"
                      onClick={openAddProviderModal}
                    >
                      ＋
                    </ActionIcon>
                  </Tooltip>
                  <Tooltip label="修改 Provider">
                    <ActionIcon
                      variant="subtle"
                      size="sm"
                      onClick={openEditProviderModal}
                      disabled={!selectedProvider}
                    >
                      ✎
                    </ActionIcon>
                  </Tooltip>
                  <Tooltip label="删除 Provider">
                    <ActionIcon
                      variant="subtle"
                      size="sm"
                      color="red"
                      onClick={handleDeleteProvider}
                      disabled={!selectedProvider || isDeleting}
                      loading={isDeleting}
                    >
                      ✕
                    </ActionIcon>
                  </Tooltip>
                  <Tooltip label="刷新 Providers">
                    <ActionIcon
                      variant="subtle"
                      size="sm"
                      onClick={handleRefreshProviders}
                      disabled={isRefreshing}
                      loading={isRefreshing}
                    >
                      ↻
                    </ActionIcon>
                  </Tooltip>
                </Group>
              </Group>
              <Select
                ref={providerSelectRef}
                placeholder="选择 AI Provider"
                data={providers}
                value={selectedProvider}
                onChange={setSelectedProvider}
                onDropdownOpen={() => {
                  if (providers.length === 0) {
                    setShowProviderModal(true);
                  }
                }}
              />
              <Stack gap={2}>
                <Group justify="space-between" align="center">
                  <Text size="sm" fw={500}>Models</Text>
                  <Tooltip label="刷新 Models">
                    <ActionIcon
                      variant="subtle"
                      size="sm"
                      onClick={handleRefreshModels}
                      disabled={!selectedProvider || isRefreshingModels}
                      loading={isRefreshingModels}
                    >
                      ↻
                    </ActionIcon>
                  </Tooltip>
                </Group>
                <Select
                  ref={modelSelectRef}
                  placeholder="选择 Model"
                  data={models}
                  value={selectedModel}
                  onChange={setSelectedModel}
                  searchable
                  disabled={!selectedProvider || models.length === 0}
                />
              </Stack>
              <Stack gap={2}>
                <Group justify="space-between" align="center">
                  <Text size="sm" fw={500}>Prompts</Text>
                  <Group gap={4}>
                    <Tooltip label="添加 Prompt">
                      <ActionIcon variant="subtle" size="sm" onClick={openAddPromptModal}>
                        ＋
                      </ActionIcon>
                    </Tooltip>
                    <Tooltip label="修改 Prompt">
                      <ActionIcon
                        variant="subtle"
                        size="sm"
                        onClick={openEditPromptModal}
                        disabled={selectedPrompt === null}
                      >
                        ✎
                      </ActionIcon>
                    </Tooltip>
                    <Tooltip label="删除 Prompt">
                      <ActionIcon
                        variant="subtle"
                        size="sm"
                        color="red"
                        onClick={handleDeletePrompt}
                        disabled={selectedPrompt === null || isPromptDeleting}
                        loading={isPromptDeleting}
                      >
                        ✕
                      </ActionIcon>
                    </Tooltip>
                    <Tooltip label="刷新 Prompts">
                      <ActionIcon
                        variant="subtle"
                        size="sm"
                        onClick={handleRefreshPrompts}
                        disabled={isRefreshingPrompts}
                        loading={isRefreshingPrompts}
                      >
                        ↻
                      </ActionIcon>
                    </Tooltip>
                  </Group>
                </Group>
                <Select
                  ref={promptSelectRef}
                  placeholder="选择 Prompt"
                  data={prompts.map((p) => ({ value: String(p.id), label: p.name }))}
                  value={selectedPrompt !== null ? String(selectedPrompt) : null}
                  onChange={(value) => setSelectedPrompt(value ? Number(value) : null)}
                  searchable
                />
              </Stack>
            </Stack>
            <Divider />
            <Button
              variant="light"
              fullWidth
              onClick={handleSelectDirectory}
              loading={isProcessing}
              disabled={isProcessing}
            >
              {isProcessing ? "处理中..." : "导入新资料"}
            </Button>
            {selectedDir && (
              <Paper p="xs" withBorder radius="sm">
                <Text size="xs" c="dimmed">
                  当前目录：
                </Text>
                <Text size="sm" lineClamp={2}>
                  {selectedDir}
                </Text>
              </Paper>
            )}
            {/* 进度条显示 */}
            {isProcessing && progress && (
              <Paper p="xs" withBorder radius="sm">
                <Stack gap={4}>
                  <Group justify="space-between">
                    <Text size="xs" c="dimmed">
                      处理进度
                    </Text>
                    <Text size="xs" c="blue">
                      {progress.current}/{progress.total}
                    </Text>
                  </Group>
                  <Progress
                    value={
                      progress.total > 0
                        ? (progress.current / progress.total) * 100
                        : 0
                    }
                    size="sm"
                    animated
                  />
                  <Text size="xs" c="dimmed" lineClamp={2}>
                    {progress.message}
                  </Text>
                </Stack>
              </Paper>
            )}
            {/* 向量化进度条显示 */}
            {isEmbedding && embedProgress && (
              <Paper p="xs" withBorder radius="sm">
                <Stack gap={4}>
                  <Group justify="space-between">
                    <Text size="xs" c="dimmed">
                      向量化进度
                    </Text>
                    <Text size="xs" c="green">
                      {embedProgress.current}/{embedProgress.total}
                    </Text>
                  </Group>
                  <Progress
                    value={
                      embedProgress.total > 0
                        ? (embedProgress.current / embedProgress.total) * 100
                        : 0
                    }
                    size="sm"
                    animated
                    color={embedProgress.phase === "error" ? "red" : "green"}
                  />
                  <Text size="xs" c="dimmed" lineClamp={2}>
                    {embedProgress.message}
                  </Text>
                </Stack>
              </Paper>
            )}
            <Divider my="xs" />
            {/*<Text size="xs" c="dimmed">*/}
            {/*  最近文档*/}
            {/*</Text>*/}
            {/*{["文档 1.md", "文档 2.md", "文档 3.md"].map((file) => (*/}
            {/*  <Paper*/}
            {/*    key={file}*/}
            {/*    p="xs"*/}
            {/*    withBorder*/}
            {/*    radius="sm"*/}
            {/*    style={{ cursor: "pointer" }}*/}
            {/*  >*/}
            {/*    <Text size="sm">{file}</Text>*/}
            {/*  </Paper>*/}
            {/*))}*/}
          </Stack>
        </ScrollArea>
      </AppShell.Navbar>

      {/* 中间列 - 主内容区 */}
      <AppShell.Main>
        <Paper shadow="xs" p="md" radius="md" withBorder style={{ height: "calc(100vh - 56px - 32px)" }}>
          <Stack gap="md" h="75%">
            <QuillEditor ref={editorRef} onSelectionChange={handleSelectionChange} />
          </Stack>
          <Textarea
            value={chatResponse}
            readOnly
            autosize
            minRows={3}
            maxRows={10}
            label="AI 写作助手"
            mt="md"
            style={{ maxHeight: '300px', overflow: 'auto' }}
          />
          <Button onClick={handleSaveContent} loading={isContentSaving}>
            保存
          </Button>
        </Paper>
      </AppShell.Main>

      {/* 右侧列 - 搜索面板 */}
      <AppShell.Aside p="md">
        <Stack gap="sm" h="100%">
          <Title order={5}>搜索</Title>
          <Divider />

          {/* 搜索输入框 */}
          <form
            onSubmit={(e) => {
              e.preventDefault();
              handleSearch();
            }}
          >
            <Group gap="xs">
              <TextInput
                value={searchKeyword}
                onChange={(e) => setSearchKeyword(e.currentTarget.value)}
                placeholder="输入关键词..."
                style={{ flex: 1 }}
              />
              <Button onClick={handleSearch} loading={isSearching}>
                搜索
              </Button>
            </Group>
            <Checkbox
              label="启用精排 (Rerank)"
              checked={useRerank}
              onChange={(event) => setUseRerank(event.currentTarget.checked)}
              mt="xs"
            />
          </form>

          <Divider my="xs" />

          {/* 搜索结果列表 */}
          <Text size="xs" c="dimmed">
            搜索结果 ({searchResults.length})
          </Text>

          {isSearching && (
            <Group justify="center" py="md">
              <Loader size="sm" />
              <Text size="sm">搜索中...</Text>
            </Group>
          )}

          <ScrollArea flex={1}>
            <Stack gap="xs">
              {searchResults.map(([chunk, score]) => (
                <Card 
                  key={chunk.chunk_id} 
                  p="xs" 
                  withBorder 
                  radius="sm"
                  style={{ cursor: "pointer" }}
                  onClick={() => setSelectedChunk([chunk, score])}
                >
                  <Stack gap={4}>
                    <Group justify="space-between">
                      <Text size="xs" c="dimmed" lineClamp={1}>
                        {chunk.file_name}
                      </Text>
                      <Text size="xs" c="blue">
                        {score.toFixed(2)}
                      </Text>
                    </Group>
                    <Text size="sm" lineClamp={4}>
                      {chunk.content}
                    </Text>
                  </Stack>
                </Card>
              ))}
              {!isSearching && searchResults.length === 0 && (
                <Text size="sm" c="dimmed" ta="center" py="md">
                  暂无搜索结果
                </Text>
              )}
            </Stack>
          </ScrollArea>
        </Stack>
      </AppShell.Aside>
    </AppShell>

    <Modal
      opened={showProviderModal}
      onClose={() => setShowProviderModal(false)}
      title="提示"
      centered
    >
      <Text>请先添加 AI Provider 配置</Text>
    </Modal>

    <Modal
      opened={showAddProviderModal}
      onClose={() => setShowAddProviderModal(false)}
      title={isEditMode ? "修改 AI Provider" : "添加 AI Provider"}
      centered
      size="lg"
    >
      <Stack gap="sm">
        <TextInput
          label="Provider Name"
          placeholder="例如: qianwen"
          value={addForm.provider_name}
          onChange={(e) => setAddForm({ ...addForm, provider_name: e.currentTarget.value })}
          required
          disabled={isEditMode}
          readOnly={isEditMode}
        />
        <TextInput
          label="Base URL"
          placeholder="例如: https://api.openai.com/v1"
          value={addForm.base_url}
          onChange={(e) => setAddForm({ ...addForm, base_url: e.currentTarget.value })}
          required
        />
        <TextInput
          label="API Key"
          placeholder="sk-..."
          value={addForm.api_key}
          onChange={(e) => setAddForm({ ...addForm, api_key: e.currentTarget.value })}
          required
          type="password"
        />
        <TextInput
          label="Completions URL"
          placeholder="例如: chat/completions (选填)"
          value={addForm.completions_url}
          onChange={(e) => setAddForm({ ...addForm, completions_url: e.currentTarget.value })}
        />
        <TextInput
          label="Models List Fetch URL"
          placeholder="默认: /models"
          value={addForm.models_list_fetch_url}
          onChange={(e) => setAddForm({ ...addForm, models_list_fetch_url: e.currentTarget.value })}
        />

        {testResult && (
          <Paper p="xs" withBorder radius="sm" bg={testResult.ok ? "green.0" : "red.0"}>
            <Text size="sm" c={testResult.ok ? "green" : "red"}>
              {testResult.message}
            </Text>
          </Paper>
        )}

        <Group justify="flex-end" mt="md">
          <Button variant="default" onClick={handleTestConnection} loading={isTesting}>
            测试
          </Button>
          <Button variant="subtle" onClick={() => setShowAddProviderModal(false)}>
            取消
          </Button>
          <Button onClick={handleSaveProvider} loading={isSaving}>
            确认
          </Button>
        </Group>
      </Stack>
    </Modal>
    <Modal
      opened={showDeleteConfirmModal}
      onClose={() => setShowDeleteConfirmModal(false)}
      title="确认删除"
      centered
      size="sm"
    >
      <Stack gap="md">
        <Text>确定要删除 Provider "{selectedProvider}" 吗？</Text>
        <Group justify="flex-end" gap="sm">
          <Button variant="default" onClick={() => setShowDeleteConfirmModal(false)}>
            取消
          </Button>
          <Button color="red" onClick={handleConfirmDelete}>
            确认删除
          </Button>
        </Group>
      </Stack>
    </Modal>

    <Modal
      opened={showOverwriteConfirmModal}
      onClose={() => setShowOverwriteConfirmModal(false)}
      title="确认覆盖"
      centered
      size="sm"
    >
      <Stack gap="md">
        <Text>Provider "{addForm.provider_name}" 已存在，旧配置将会被覆盖，是否继续？</Text>
        <Group justify="flex-end" gap="sm">
          <Button variant="default" onClick={() => setShowOverwriteConfirmModal(false)}>
            取消
          </Button>
          <Button color="orange" onClick={handleConfirmOverwrite}>
            确认覆盖
          </Button>
        </Group>
      </Stack>
    </Modal>

    <Modal
      opened={showTestWarningModal}
      onClose={() => setShowTestWarningModal(false)}
      title="测试警告"
      centered
      size="sm"
    >
      <Stack gap="md">
        <Text>连接测试未通过或未进行测试，是否仍要保存？</Text>
        <Group justify="flex-end" gap="sm">
          <Button variant="default" onClick={() => setShowTestWarningModal(false)}>
            取消
          </Button>
          <Button color="yellow" onClick={handleConfirmSaveWithoutTest}>
            仍要保存
          </Button>
        </Group>
      </Stack>
    </Modal>

    <Modal
      opened={showPromptModal}
      onClose={() => setShowPromptModal(false)}
      title={isPromptEditMode ? "修改 Prompt" : "添加 Prompt"}
      centered
      size="lg"
    >
      <Stack gap="sm">
        <TextInput
          label="Name"
          placeholder="例如: 写作助手"
          value={promptForm.name}
          onChange={(e) => setPromptForm({ ...promptForm, name: e.currentTarget.value })}
          required
          disabled={isPromptEditMode}
          readOnly={isPromptEditMode}
        />
        <TextInput
          label="Summary"
          placeholder="例如: 用于文章写作的提示词 (选填)"
          value={promptForm.summary}
          onChange={(e) => setPromptForm({ ...promptForm, summary: e.currentTarget.value })}
        />
        <Textarea
          label="Content"
          placeholder="请输入 Prompt 内容..."
          value={promptForm.content}
          onChange={(e) => setPromptForm({ ...promptForm, content: e.currentTarget.value })}
          required
          minRows={6}
          autosize
          maxRows={12}
        />
        <Group justify="flex-end" mt="md">
          <Button variant="subtle" onClick={() => setShowPromptModal(false)}>
            取消
          </Button>
          <Button onClick={handleSavePrompt} loading={isPromptSaving}>
            确认
          </Button>
        </Group>
      </Stack>
    </Modal>

    <Modal
      opened={showDeletePromptConfirmModal}
      onClose={() => setShowDeletePromptConfirmModal(false)}
      title="确认删除"
      centered
      size="sm"
    >
      <Stack gap="md">
        <Text>确定要删除 Prompt "{prompts.find((p) => p.id === selectedPrompt)?.name}" 吗？</Text>
        <Group justify="flex-end" gap="sm">
          <Button variant="default" onClick={() => setShowDeletePromptConfirmModal(false)}>
            取消
          </Button>
          <Button color="red" onClick={handleConfirmDeletePrompt} loading={isPromptDeleting}>
            确认删除
          </Button>
        </Group>
      </Stack>
    </Modal>

    <Modal
      opened={showOverwritePromptConfirmModal}
      onClose={() => setShowOverwritePromptConfirmModal(false)}
      title="确认覆盖"
      centered
      size="sm"
    >
      <Stack gap="md">
        <Text>Prompt "{promptForm.name}" 已存在，旧配置将会被覆盖，是否继续？</Text>
        <Group justify="flex-end" gap="sm">
          <Button variant="default" onClick={() => setShowOverwritePromptConfirmModal(false)}>
            取消
          </Button>
          <Button color="orange" onClick={handleConfirmOverwritePrompt}>
            确认覆盖
          </Button>
        </Group>
      </Stack>
    </Modal>

    <Modal
      opened={selectedChunk !== null}
      onClose={() => setSelectedChunk(null)}
      title={
        <Group gap="sm">
          <Text fw={500}>{selectedChunk?.[0].file_name}</Text>
          <Text size="sm" c="dimmed">
            (相关度: {selectedChunk?.[1].toFixed(2)})
          </Text>
        </Group>
      }
      centered
      size="lg"
    >
      <ScrollArea.Autosize mah="60vh">
        <Text size="sm" style={{ whiteSpace: "pre-wrap" }}>
          {selectedChunk?.[0].content}
        </Text>
      </ScrollArea.Autosize>
    </Modal>
    </>
  );
}

export default App;

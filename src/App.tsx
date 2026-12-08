import { useState, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";
import { save } from "@tauri-apps/plugin-dialog";
import { AppShell, Burger, Group, Title, Tooltip, ActionIcon } from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import type { QuillEditorRef } from "./components/QuillEditor";
import Sidebar from "./components/Sidebar";
import SearchPanel from "./components/SearchPanel";
import MainContent from "./components/MainContent";
import LLMConfigModal from "./components/LLMConfigModal";
import ImportModal from "./components/ImportModal";
import type { Prompt, ProgressEvent, EmbedProgressEvent, SearchResult, LastUsed } from "./types";

function App() {
  const [selectedDir, setSelectedDir] = useState<string | null>(null);
  const [navbarOpened, { toggle: toggleNavbar }] = useDisclosure(true);
  const [asideOpened, { toggle: toggleAside }] = useDisclosure(true);
  const [searchKeyword, setSearchKeyword] = useState("");
  const [searchResults, setSearchResults] = useState<SearchResult[]>([]);
  const [isSearching, setIsSearching] = useState(false);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [isProcessing, setIsProcessing] = useState(false);
  const [embedProgress, setEmbedProgress] = useState<EmbedProgressEvent | null>(null);
  const [isEmbedding, setIsEmbedding] = useState(false);
  const [isContentSaving, setIsContentSaving] = useState(false);
  const editorRef = useRef<QuillEditorRef>(null);
  const [providers, setProviders] = useState<string[]>([]);
  const [selectedProvider, setSelectedProvider] = useState<string | null>(null);
  const [models, setModels] = useState<string[]>([]);
  const [selectedModel, setSelectedModel] = useState<string | null>(null);
  const [prompts, setPrompts] = useState<Prompt[]>([]);
  const [selectedPrompt, setSelectedPrompt] = useState<number | null>(null);
  const [polishProviders, setPolishProviders] = useState<string[]>([]);
  const [selectedPolishProvider, setSelectedPolishProvider] = useState<string | null>(null);
  const [polishModels, setPolishModels] = useState<string[]>([]);
  const [selectedPolishModel, setSelectedPolishModel] = useState<string | null>(null);
  const [polishPrompts, setPolishPrompts] = useState<Prompt[]>([]);
  const [selectedPolishPrompt, setSelectedPolishPrompt] = useState<number | null>(null);
  const [showImportModal, setShowImportModal] = useState(false);
  const [showLLMConfigModal, setShowLLMConfigModal] = useState(false);
  const [writeHint, setWriteHint] = useState<string[]>([]);
  const [chatResponse, setChatResponse] = useState<string>("");
  const [isWriting, setIsWriting] = useState(false);
  const [isPolishing, setIsPolishing] = useState(false);

  // 监听进度事件
  useEffect(() => {
    const unlisten = listen<ProgressEvent>("save-progress", (event) => {
      setProgress(event.payload);
      if (event.payload.phase === "complete") {
        setIsEmbedding(true);
        setEmbedProgress(null);
        setTimeout(() => { setProgress(null); }, 1000);
      }
    });
    return () => { unlisten.then((fn) => fn()); };
  }, []);

  // 监听向量化进度事件
  useEffect(() => {
    const unlisten = listen<EmbedProgressEvent>("embed-progress", (event) => {
      setEmbedProgress(event.payload);
      if (event.payload.phase === "complete" || event.payload.phase === "error") {
        setTimeout(() => { setIsEmbedding(false); setIsProcessing(false); }, 2000);
      }
    });
    return () => { unlisten.then((fn) => fn()); };
  }, []);

  // 应用启动初始化
  useEffect(() => {
    const initializeApp = async () => {
      await new Promise((resolve) => setTimeout(resolve, 1000));
      try {
        const providersResult = await invoke<string[]>("list_ai_providers");
        setProviders(providersResult);
        setPolishProviders(providersResult);
        if (providersResult.length === 0) return;
        let lastUsed: LastUsed | null = null;
        try { lastUsed = await invoke<LastUsed | null>("get_last_used_llm_cfg"); } catch (e) { console.error("获取最后使用的配置失败:", e); }
        const promptsResult = await invoke<Prompt[]>("get_all_prompts");
        setPrompts(promptsResult);
        setPolishPrompts(promptsResult);
        if (lastUsed) {
          setSelectedProvider(providersResult.includes(lastUsed.genProvider) ? lastUsed.genProvider : providersResult[0]);
          setSelectedPolishProvider(providersResult.includes(lastUsed.polishProvider) ? lastUsed.polishProvider : providersResult[0]);
          if (promptsResult.some((p) => p.id === lastUsed.genPromptId)) setSelectedPrompt(lastUsed.genPromptId);
          else if (promptsResult.length > 0) setSelectedPrompt(promptsResult[0].id);
          if (promptsResult.some((p) => p.id === lastUsed.polishPromptId)) setSelectedPolishPrompt(lastUsed.polishPromptId);
          else if (promptsResult.length > 0) setSelectedPolishPrompt(promptsResult[0].id);
          await new Promise((resolve) => setTimeout(resolve, 500));
          setSelectedModel(lastUsed.genModelName);
          setSelectedPolishModel(lastUsed.polishModelName);
        } else {
          setSelectedProvider(providersResult[0]);
          setSelectedPolishProvider(providersResult[0]);
          if (promptsResult.length > 0) { setSelectedPrompt(promptsResult[0].id); setSelectedPolishPrompt(promptsResult[0].id); }
        }
      } catch (e) { console.error("应用初始化失败:", e); }
    };
    initializeApp();
  }, []);

  // 当 provider 改变时加载 models
  useEffect(() => {
    if (!selectedProvider) { setModels([]); setSelectedModel(null); return; }
    setModels([]); setSelectedModel(null);
    (async () => {
      try { const result = await invoke<string[]>("list_llm_by_provider", { provider: selectedProvider, forceUpdate: false }); setModels(result); if (result.length > 0) setSelectedModel(result[0]); }
      catch (e) { console.error("获取 Models 失败:", e); setModels([]); }
    })();
  }, [selectedProvider]);

  // 当润色 provider 改变时加载 models
  useEffect(() => {
    if (!selectedPolishProvider) { setPolishModels([]); setSelectedPolishModel(null); return; }
    setPolishModels([]); setSelectedPolishModel(null);
    (async () => {
      try { const result = await invoke<string[]>("list_llm_by_provider", { provider: selectedPolishProvider, forceUpdate: false }); setPolishModels(result); if (result.length > 0) setSelectedPolishModel(result[0]); }
      catch (e) { console.error("获取润色 Models 失败:", e); setPolishModels([]); }
    })();
  }, [selectedPolishProvider]);

  // 保存最后使用的配置
  useEffect(() => {
    if (!selectedProvider || !selectedModel || selectedPrompt === null) return;
    if (!selectedPolishProvider || !selectedPolishModel || selectedPolishPrompt === null) return;
    const saveLastUsed = async () => {
      try {
        const lastUsed: LastUsed = { genProvider: selectedProvider, genModelName: selectedModel, genPromptId: selectedPrompt, polishProvider: selectedPolishProvider, polishModelName: selectedPolishModel, polishPromptId: selectedPolishPrompt };
        await invoke<boolean>("set_update_last_used_llm_cfg", { used: lastUsed });
      } catch (e) { console.error("保存最后使用的配置失败:", e); }
    };
    saveLastUsed();
  }, [selectedProvider, selectedModel, selectedPrompt, selectedPolishProvider, selectedPolishModel, selectedPolishPrompt]);

  // 保存主内容
  const handleSaveContent = async () => {
    setIsContentSaving(true);
    try {
      if (editorRef.current) {
        const plainText = editorRef.current.getText();
        const filePath = await save({ title: "保存文件", defaultPath: "untitled.txt", filters: [{ name: "文本文件", extensions: ["txt"] }, { name: "所有文件", extensions: ["*"] }] });
        if (filePath) {
          await invoke("save_text_file", { filePath, content: plainText });
          const parentDir = filePath.substring(0, filePath.lastIndexOf(filePath.includes('\\') ? '\\' : '/'));
          await invoke("set_work_dir", { path: parentDir });
        }
      }
    } catch (e) { console.error("保存失败:", e); alert(`保存失败: ${e}`); }
    finally { setIsContentSaving(false); }
  };

  // 搜索
  const handleSearch = async () => {
    if (!searchKeyword.trim()) return;
    setIsSearching(true);
    try {
      const results = await invoke<SearchResult[]>("search_in", {keyWord: searchKeyword, useRerank: true});
      setSearchResults(results); }
    catch (e) { console.error("搜索失败:", e); setSearchResults([]); }
    finally { setIsSearching(false); }
  };

  // 按选中片段搜索
  const handleSearchBySelection = async () => {
    if (!editorRef.current) return;
    const selection = editorRef.current.getSelection();
    if (!selection || selection.length === 0) {
      alert("请先选中要搜索的文本");
      return;
    }
    const selectedText = editorRef.current.getText(selection.index, selection.length);
    if (!selectedText.trim()) {
      alert("选中的文本为空");
      return;
    }
    setIsSearching(true);
    setSearchKeyword(selectedText);
    try {
      const results = await invoke<SearchResult[]>("search_in", { keyWord: selectedText, useRerank: true });
      setSearchResults(results);
    } catch (e) {
      console.error("按选中片段搜索失败:", e);
      setSearchResults([]);
    } finally {
      setIsSearching(false);
    }
  };

  // 处理 API 错误
  const handleApiError = (error: unknown, action: string) => {
    console.error(`${action}失败:`, error);
    
    let errorMessage = "";
    let errorCode: number | null = null;
    
    // 直接检查错误对象是否有 code 和 message 属性
    if (typeof error === "object" && error !== null) {
      const errorObj = error as any;
      
      // 直接提取 code 和 message
      if (errorObj.code !== undefined) {
        errorCode = errorObj.code;
      }
      if (errorObj.message) {
        errorMessage = errorObj.message;
      } else {
        errorMessage = JSON.stringify(error);
      }
    } else if (error instanceof Error) {
      // Error 实例的情况
      errorMessage = error.message;
      
      // 尝试从 message 中解析 JSON
      try {
        const errorObj = JSON.parse(errorMessage);
        if (errorObj.code !== undefined) {
          errorCode = errorObj.code;
          errorMessage = errorObj.message || errorMessage;
        }
      } catch {
        // 如果不是 JSON，尝试提取错误码
        const codeMatch = errorMessage.match(/code[:\s]+(\d+)/i);
        if (codeMatch) {
          errorCode = parseInt(codeMatch[1]);
        }
      }
    } else {
      errorMessage = String(error);
    }
    
    console.log(`解析后的错误码: ${errorCode}, 错误信息: ${errorMessage}`);
    
    // 根据错误码处理
    if (errorCode === 3003) {
      alert("当前模型不可用，请更换");
    } else {
      setChatResponse(`错误: ${errorMessage}`);
    }
  };

  // 根据参考片段续写
  const handleWriteHint = async () => {
    if (!editorRef.current) return;
    const selection = editorRef.current.getSelection();
    if (!selection || selection.length === 0) {
      alert("请先选中要续写的文本");
      return;
    }
    const userMessage = editorRef.current.getText(selection.index, selection.length);
    if (!userMessage.trim()) {
      alert("选中的文本为空");
      return;
    }
    if (!selectedProvider || !selectedModel) {
      alert("请先选择 Provider 和 Model");
      return;
    }

    const conversionId = crypto.randomUUID();
    const chatPayload = {
      conversionId,
      userMessage,
      provider: selectedProvider,
      modelName: selectedModel,
      promptId: selectedPrompt,
      writeHint: writeHint.length > 0 ? writeHint : [],
    };

    setIsWriting(true);
    try {
      const response = await invoke<string>("chat_with_agent_comp", { chatPayload });
      console.log("续写结果:", response);
      setChatResponse(response);
    } catch (e) {
      handleApiError(e, "续写");
    } finally {
      setIsWriting(false);
    }
  };

  // 润色所选文本
  const handlePolishSelection = async () => {
    if (!editorRef.current) return;
    const selection = editorRef.current.getSelection();
    if (!selection || selection.length === 0) {
      alert("请先选中要润色的文本");
      return;
    }
    const userMessage = editorRef.current.getText(selection.index, selection.length);
    if (!userMessage.trim()) {
      alert("选中的文本为空");
      return;
    }
    if (!selectedPolishProvider || !selectedPolishModel) {
      alert("请先选择润色 Provider 和 Model");
      return;
    }

    const conversionId = crypto.randomUUID();
    const chatPayload = {
      conversionId,
      userMessage,
      provider: selectedPolishProvider,
      modelName: selectedPolishModel,
      promptId: selectedPolishPrompt,
      writeHint: [],
    };

    setIsPolishing(true);
    try {
      const response = await invoke<string>("chat_with_agent_comp", { chatPayload });
      console.log("润色结果:", response);
      setChatResponse(response);
    } catch (e) {
      handleApiError(e, "润色");
    } finally {
      setIsPolishing(false);
    }
  };

  // 导入确认
  const handleConfirmImport = async (form: { path: string; chunkSize: number | null; overlap: number | null; embedBatchSize: number | null }) => {
    if (!form.path) { alert("请先选择目录"); return; }
    try {
      setShowImportModal(false); setSelectedDir(form.path); setIsProcessing(true); setProgress(null);
      await invoke("set_work_dir", { path: form.path, targetSize: form.chunkSize, overLap: form.overlap, embedBatchSize: form.embedBatchSize });
    } catch (e) { console.error(e); setIsProcessing(false); }
  };

  return (
    <>
      <AppShell
        header={{ height: 56 }}
        navbar={{ width: 280, breakpoint: "sm", collapsed: { mobile: !navbarOpened, desktop: !navbarOpened } }}
        aside={{ width: 300, breakpoint: "sm", collapsed: { mobile: !asideOpened, desktop: !asideOpened } }}
        padding="md"
      >
        <AppShell.Header>
          <Group h="100%" px="md" justify="space-between">
            <Group gap="sm">
              <Burger opened={navbarOpened} onClick={toggleNavbar} hiddenFrom="sm" size="sm" />
              <Tooltip label="切换左侧栏">
                <ActionIcon variant="subtle" size="lg" onClick={toggleNavbar} visibleFrom="sm">☰</ActionIcon>
              </Tooltip>
              <Title order={3}>Write Copilot</Title>
            </Group>
            <Group gap="sm">
              <Tooltip label="切换右侧栏">
                <ActionIcon variant="subtle" size="lg" onClick={toggleAside} visibleFrom="sm">☰</ActionIcon>
              </Tooltip>
            </Group>
          </Group>
        </AppShell.Header>

        <AppShell.Navbar p="md">
          <Sidebar
            selectedDir={selectedDir}
            providers={providers} models={models} prompts={prompts}
            selectedProvider={selectedProvider} selectedModel={selectedModel} selectedPrompt={selectedPrompt}
            setSelectedProvider={setSelectedProvider} setSelectedModel={setSelectedModel} setSelectedPrompt={setSelectedPrompt}
            polishProviders={polishProviders} polishModels={polishModels} polishPrompts={polishPrompts}
            selectedPolishProvider={selectedPolishProvider} selectedPolishModel={selectedPolishModel} selectedPolishPrompt={selectedPolishPrompt}
            setSelectedPolishProvider={setSelectedPolishProvider} setSelectedPolishModel={setSelectedPolishModel} setSelectedPolishPrompt={setSelectedPolishPrompt}
            isProcessing={isProcessing} progress={progress} isEmbedding={isEmbedding} embedProgress={embedProgress}
            onOpenImportModal={() => setShowImportModal(true)}
            onOpenLLMConfigModal={() => setShowLLMConfigModal(true)}
          />
        </AppShell.Navbar>

        <AppShell.Main>
          <MainContent
            editorRef={editorRef}
            isContentSaving={isContentSaving}
            onSaveContent={handleSaveContent}
            onSearchBySelection={handleSearchBySelection}
            onWriteHint={handleWriteHint}
            onPolishSelection={handlePolishSelection}
            chatResponse={chatResponse}
            isWriting={isWriting}
            isPolishing={isPolishing}
          />
        </AppShell.Main>

        <AppShell.Aside p="md">
          <SearchPanel
            searchKeyword={searchKeyword} setSearchKeyword={setSearchKeyword}
            searchResults={searchResults} isSearching={isSearching}
            onSearch={handleSearch}
            onSelectedResultsChange={setWriteHint}
          />
        </AppShell.Aside>
      </AppShell>

      <LLMConfigModal
        opened={showLLMConfigModal} onClose={() => setShowLLMConfigModal(false)}
        providers={providers} models={models} prompts={prompts}
        selectedProvider={selectedProvider} selectedModel={selectedModel} selectedPrompt={selectedPrompt}
        setSelectedModel={setSelectedModel}
        setProviders={setProviders} setModels={setModels} setPrompts={setPrompts} setPolishPrompts={setPolishPrompts}
      />

      <ImportModal opened={showImportModal} onClose={() => setShowImportModal(false)} onConfirm={handleConfirmImport} />
    </>
  );
}

export default App;


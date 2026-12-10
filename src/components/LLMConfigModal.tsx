import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Modal, Stack, Text, Group, ActionIcon, Tooltip, Button, Select } from "@mantine/core";
import type { Prompt } from "../types";
import ProviderFormModal from "./ProviderFormModal";
import PromptFormModal from "./PromptFormModal";

interface LLMConfigModalProps {
  opened: boolean;
  onClose: () => void;
}

export default function LLMConfigModal(props: LLMConfigModalProps) {
  const { opened, onClose } = props;

  // 内部管理的状态
  const [providers, setProviders] = useState<string[]>([]);
  const [models, setModels] = useState<string[]>([]);
  const [prompts, setPrompts] = useState<Prompt[]>([]);
  const [selectedProvider, setSelectedProvider] = useState<string | null>(null);
  const [selectedModel, setSelectedModel] = useState<string | null>(null);
  const [selectedPrompt, setSelectedPrompt] = useState<number | null>(null);

  const [showProviderForm, setShowProviderForm] = useState(false);
  const [providerFormEditMode, setProviderFormEditMode] = useState(false);
  const [providerFormInitial, setProviderFormInitial] = useState<undefined | { api_key: string; base_url: string; provider_name: string; completions_url: string; models_list_fetch_url: string }>(undefined);
  const [showDeleteProviderConfirm, setShowDeleteProviderConfirm] = useState(false);
  const [isRefreshingProviders, setIsRefreshingProviders] = useState(false);
  const [isDeletingProvider, setIsDeletingProvider] = useState(false);
  const [showPromptForm, setShowPromptForm] = useState(false);
  const [promptFormEditMode, setPromptFormEditMode] = useState(false);
  const [promptFormInitial, setPromptFormInitial] = useState<Prompt | null | undefined>(undefined);
  const [showDeletePromptConfirm, setShowDeletePromptConfirm] = useState(false);
  const [isRefreshingPrompts, setIsRefreshingPrompts] = useState(false);
  const [isDeletingPrompt, setIsDeletingPrompt] = useState(false);
  const [isRefreshingModels, setIsRefreshingModels] = useState(false);

  // 加载初始数据
  useEffect(() => {
    if (opened) {
      loadInitialData();
    }
  }, [opened]);

  const loadInitialData = async () => {
    try {
      const [providersResult, promptsResult] = await Promise.all([
        invoke<string[]>("list_ai_providers", {force: false}),
        invoke<Prompt[]>("get_all_prompts")
      ]);
      setProviders(providersResult);
      setPrompts(promptsResult);
      if (providersResult.length > 0) setSelectedProvider(providersResult[0]);
      if (promptsResult.length > 0) setSelectedPrompt(promptsResult[0].id);
    } catch (e) {
      console.error("加载初始数据失败:", e);
    }
  };

  const loadPrompts = async () => {
    try { const result = await invoke<Prompt[]>("get_all_prompts"); setPrompts(result); } catch (e) { console.error("获取 Prompts 失败:", e); }
  };

  const openAddProvider = () => { setProviderFormInitial(undefined); setProviderFormEditMode(false); setShowProviderForm(true); };

  const openEditProvider = async () => {
    if (!selectedProvider) return;
    try {
      const config = await invoke<{ api_key: string; base_url: string; provider_name: string; completions_url: string; models_list_fetch_url: string }>("get_ai_provider_config", { providerName: selectedProvider });
      setProviderFormInitial({ api_key: config.api_key, base_url: config.base_url, provider_name: config.provider_name, completions_url: config.completions_url || "", models_list_fetch_url: config.models_list_fetch_url || "" });
      setProviderFormEditMode(true); setShowProviderForm(true);
    } catch (e) { console.error("获取 Provider 配置失败:", e); }
  };

  const handleProviderSaved = async (_providerName: string, _isNew: boolean) => {
    const result = await invoke<string[]>("list_ai_providers", { force: true });
    setProviders(result);
  };

  const handleRefreshProviders = async () => {
    if (isRefreshingProviders) return; setIsRefreshingProviders(true);
    try { const result = await invoke<string[]>("list_ai_providers", { force: true }); setProviders(result); } catch (e) { console.error("刷新 Providers 失败:", e); } finally { setIsRefreshingProviders(false); }
  };

  const handleForceRefreshModels = async () => {
    if (!selectedProvider || isRefreshingModels) return; setIsRefreshingModels(true);
    try { const result = await invoke<string[]>("list_llm_by_provider", { provider: selectedProvider, forceUpdate: true }); setModels(result); if (result.length > 0) setSelectedModel(result[0]); else setSelectedModel(null); } catch (e) { console.error("从上游获取 Models 失败:", e); } finally { setIsRefreshingModels(false); }
  };

  const handleModelsFocus = async () => {
    if (!selectedProvider  || isRefreshingModels) return;
    try { 
      const result = await invoke<string[]>("list_llm_by_provider", { provider: selectedProvider, forceUpdate: false }); 
      setModels(result); 
      if (result.length > 0) setSelectedModel(result[0]); 
    } catch (e) { 
      console.error("获取 Models 失败:", e); 
    }
  };

  const handleConfirmDeleteProvider = async () => {
    if (!selectedProvider) return; setShowDeleteProviderConfirm(false); setIsDeletingProvider(true);
    try { 
      await invoke<string>("delete_ai_provider", { providerName: selectedProvider }); 
      const result = await invoke<string[]>("list_ai_providers", { force: true }); 
      setProviders(result);
      // 重置本地选中值
      setSelectedProvider(result.length > 0 ? result[0] : null);
    } catch (e) { console.error("删除 Provider 失败:", e); alert(`删除失败: ${e}`); } finally { setIsDeletingProvider(false); }
  };

  const openAddPrompt = () => { setPromptFormInitial(null); setPromptFormEditMode(false); setShowPromptForm(true); };

  const openEditPrompt = () => {
    if (selectedPrompt === null) return; const prompt = prompts.find((p) => p.id === selectedPrompt); if (!prompt) return;
    setPromptFormInitial(prompt); setPromptFormEditMode(true); setShowPromptForm(true);
  };

  const handlePromptSaved = async (_newId: number | null, _isNew: boolean) => { await loadPrompts(); };

  const handleRefreshPrompts = async () => {
    if (isRefreshingPrompts) return; setIsRefreshingPrompts(true);
    try { const result = await invoke<Prompt[]>("get_all_prompts"); setPrompts(result); } catch (e) { console.error("刷新 Prompts 失败:", e); } finally { setIsRefreshingPrompts(false); }
  };

  const handleConfirmDeletePrompt = async () => {
    if (selectedPrompt === null) return; const prompt = prompts.find((p) => p.id === selectedPrompt); if (!prompt) return;
    setShowDeletePromptConfirm(false); setIsDeletingPrompt(true);
    try { 
      await invoke<number>("delete_a_prompt", { promptPayload: prompt }); 
      const result = await invoke<Prompt[]>("get_all_prompts");
      setPrompts(result);
      // 重置本地选中值
      setSelectedPrompt(result.length > 0 ? result[0].id : null);
    } catch (e) { console.error("删除 Prompt 失败:", e); alert(`删除失败: ${e}`); } finally { setIsDeletingPrompt(false); }
  };

  return (
    <>
      <Modal opened={opened} onClose={onClose} title="大模型配置" centered size="lg">
        <Stack gap="md">
          <Stack gap={2}>
            <Group justify="space-between" align="center">
              <Text size="sm" fw={500}>Providers</Text>
              <Group gap={4}>
                <Tooltip label="添加 Provider"><ActionIcon variant="subtle" size="sm" onClick={openAddProvider}>＋</ActionIcon></Tooltip>
                <Tooltip label="修改 Provider"><ActionIcon variant="subtle" size="sm" onClick={openEditProvider} disabled={!selectedProvider}>✎</ActionIcon></Tooltip>
                <Tooltip label="删除 Provider"><ActionIcon variant="subtle" size="sm" color="red" onClick={() => setShowDeleteProviderConfirm(true)} disabled={!selectedProvider || isDeletingProvider} loading={isDeletingProvider}>✕</ActionIcon></Tooltip>
                <Tooltip label="刷新 Providers"><ActionIcon variant="subtle" size="sm" onClick={handleRefreshProviders} disabled={isRefreshingProviders} loading={isRefreshingProviders}>↻</ActionIcon></Tooltip>
              </Group>
            </Group>
            <Select placeholder="选择 AI Provider" data={providers} value={selectedProvider} onChange={setSelectedProvider} />
          </Stack>
          <Stack gap={2}>
            <Group justify="space-between" align="center">
              <Text size="sm" fw={500}>Models</Text>
              <Group gap={4}>
                <Tooltip label="从上游获取"><ActionIcon variant="subtle" size="sm" onClick={handleForceRefreshModels} disabled={!selectedProvider || isRefreshingModels} loading={isRefreshingModels}>↻</ActionIcon></Tooltip>
              </Group>
            </Group>
            <Select placeholder="选择 Model" data={models} value={selectedModel} onChange={setSelectedModel} searchable disabled={!selectedProvider} onFocus={handleModelsFocus} />
          </Stack>
          <Stack gap={2}>
            <Group justify="space-between" align="center">
              <Text size="sm" fw={500}>Prompts</Text>
              <Group gap={4}>
                <Tooltip label="添加 Prompt"><ActionIcon variant="subtle" size="sm" onClick={openAddPrompt}>＋</ActionIcon></Tooltip>
                <Tooltip label="修改 Prompt"><ActionIcon variant="subtle" size="sm" onClick={openEditPrompt} disabled={selectedPrompt === null}>✎</ActionIcon></Tooltip>
                <Tooltip label="删除 Prompt"><ActionIcon variant="subtle" size="sm" color="red" onClick={() => setShowDeletePromptConfirm(true)} disabled={selectedPrompt === null || isDeletingPrompt} loading={isDeletingPrompt}>✕</ActionIcon></Tooltip>
                <Tooltip label="刷新 Prompts"><ActionIcon variant="subtle" size="sm" onClick={handleRefreshPrompts} disabled={isRefreshingPrompts} loading={isRefreshingPrompts}>↻</ActionIcon></Tooltip>
              </Group>
            </Group>
            <Select placeholder="选择 Prompt" data={prompts.map((p) => ({ value: String(p.id), label: p.name }))} value={selectedPrompt !== null ? String(selectedPrompt) : null} onChange={(value) => setSelectedPrompt(value ? Number(value) : null)} searchable />
          </Stack>
        </Stack>
      </Modal>
      <ProviderFormModal opened={showProviderForm} onClose={() => setShowProviderForm(false)} isEditMode={providerFormEditMode} initialForm={providerFormInitial} providers={providers} onSaved={handleProviderSaved} />
      <PromptFormModal opened={showPromptForm} onClose={() => setShowPromptForm(false)} isEditMode={promptFormEditMode} initialPrompt={promptFormInitial} prompts={prompts} onSaved={handlePromptSaved} />
      <Modal opened={showDeleteProviderConfirm} onClose={() => setShowDeleteProviderConfirm(false)} title="确认删除" centered size="sm">
        <Stack gap="md">
          <Text>确定要删除 Provider "{selectedProvider}" 吗？</Text>
          <Group justify="flex-end" gap="sm">
            <Button variant="default" onClick={() => setShowDeleteProviderConfirm(false)}>取消</Button>
            <Button color="red" onClick={handleConfirmDeleteProvider}>确认删除</Button>
          </Group>
        </Stack>
      </Modal>
      <Modal opened={showDeletePromptConfirm} onClose={() => setShowDeletePromptConfirm(false)} title="确认删除" centered size="sm">
        <Stack gap="md">
          <Text>确定要删除 Prompt "{prompts.find((p) => p.id === selectedPrompt)?.name}" 吗？</Text>
          <Group justify="flex-end" gap="sm">
            <Button variant="default" onClick={() => setShowDeletePromptConfirm(false)}>取消</Button>
            <Button color="red" onClick={handleConfirmDeletePrompt} loading={isDeletingPrompt}>确认删除</Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}


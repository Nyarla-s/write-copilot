import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Modal, Stack, TextInput, Text, Paper, Button, Group } from "@mantine/core";
import type { LLMConfigIn } from "../types";

interface ProviderFormModalProps {
  opened: boolean;
  onClose: () => void;
  isEditMode: boolean;
  initialForm?: { api_key: string; base_url: string; provider_name: string; completions_url: string; models_list_fetch_url: string };
  providers: string[];
  onSaved: (providerName: string, isNew: boolean) => void;
}

export default function ProviderFormModal({ opened, onClose, isEditMode, initialForm, providers, onSaved }: ProviderFormModalProps) {
  const [form, setForm] = useState({ api_key: "", base_url: "", provider_name: "", completions_url: "", models_list_fetch_url: "" });
  const [isTesting, setIsTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; message: string } | null>(null);
  const [isTestPassed, setIsTestPassed] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [showOverwriteConfirm, setShowOverwriteConfirm] = useState(false);
  const [showTestWarning, setShowTestWarning] = useState(false);

  useEffect(() => {
    if (opened) {
      setForm(initialForm ?? { api_key: "", base_url: "", provider_name: "", completions_url: "", models_list_fetch_url: "" });
      setTestResult(null);
      setIsTestPassed(false);
    }
  }, [opened, initialForm]);

  const handleTestConnection = async () => {
    if (!form.base_url || !form.api_key) { setTestResult({ ok: false, message: "请填写 base_url 和 api_key" }); return; }
    setIsTesting(true); setTestResult(null); setIsTestPassed(false);
    try {
      const modelsPath = form.models_list_fetch_url.trim() || "/models";
      const url = form.base_url.replace(/\/+$/, "") + "/" + modelsPath.replace(/^\/+/, "");
      const response = await fetch(url, { method: "GET", headers: { "Accept": "application/json", "Authorization": `Bearer ${form.api_key}` } });
      if (response.ok) {
        const data = await response.json();
        setTestResult({ ok: true, message: `连接成功！获取到 ${data?.data?.length ?? 0} 个模型` });
        setIsTestPassed(true);
      } else {
        const text = await response.text();
        setTestResult({ ok: false, message: `请求失败 (${response.status}): ${text.slice(0, 200)}` });
      }
    } catch (e) { setTestResult({ ok: false, message: `请求异常: ${e instanceof Error ? e.message : String(e)}` }); }
    finally { setIsTesting(false); }
  };

  const doSave = async () => {
    setIsSaving(true); setTestResult(null);
    try {
      const config: LLMConfigIn = { api_key: form.api_key, base_url: form.base_url, provider_name: form.provider_name, completions_url: form.completions_url || undefined, models_list_fetch_url: form.models_list_fetch_url.trim() || "/models" };
      await invoke<string>("add_update_llm_provider", { conId: config });
      onSaved(form.provider_name, !isEditMode);
      onClose();
    } catch (e) { setTestResult({ ok: false, message: `保存失败: ${e instanceof Error ? e.message : String(e)}` }); }
    finally { setIsSaving(false); }
  };

  const handleSave = async () => {
    if (!form.api_key || !form.base_url || !form.provider_name) { setTestResult({ ok: false, message: "api_key、base_url、provider_name 为必填项" }); return; }
    if (!isEditMode && providers.includes(form.provider_name)) { setShowOverwriteConfirm(true); return; }
    if (!isTestPassed) { setShowTestWarning(true); return; }
    await doSave();
  };

  return (
    <>
      <Modal opened={opened} onClose={onClose} title={isEditMode ? "修改 AI Provider" : "添加 AI Provider"} centered size="lg">
        <Stack gap="sm">
          <TextInput label="Provider Name" placeholder="例如: qianwen" value={form.provider_name} onChange={(e) => setForm({ ...form, provider_name: e.currentTarget.value })} required disabled={isEditMode} readOnly={isEditMode} />
          <TextInput label="Base URL" placeholder="例如: https://api.openai.com/v1" value={form.base_url} onChange={(e) => setForm({ ...form, base_url: e.currentTarget.value })} required />
          <TextInput label="API Key" placeholder="sk-..." value={form.api_key} onChange={(e) => setForm({ ...form, api_key: e.currentTarget.value })} required type="password" />
          <TextInput label="Completions URL" placeholder="例如: chat/completions (选填)" value={form.completions_url} onChange={(e) => setForm({ ...form, completions_url: e.currentTarget.value })} />
          <TextInput label="Models List Fetch URL" placeholder="默认: /models" value={form.models_list_fetch_url} onChange={(e) => setForm({ ...form, models_list_fetch_url: e.currentTarget.value })} />
          {testResult && (<Paper p="xs" withBorder radius="sm" bg={testResult.ok ? "green.0" : "red.0"}><Text size="sm" c={testResult.ok ? "green" : "red"}>{testResult.message}</Text></Paper>)}
          <Group justify="flex-end" mt="md">
            <Button variant="default" onClick={handleTestConnection} loading={isTesting}>测试</Button>
            <Button variant="subtle" onClick={onClose}>取消</Button>
            <Button onClick={handleSave} loading={isSaving}>确认</Button>
          </Group>
        </Stack>
      </Modal>
      <Modal opened={showOverwriteConfirm} onClose={() => setShowOverwriteConfirm(false)} title="确认覆盖" centered size="sm">
        <Stack gap="md">
          <Text>Provider "{form.provider_name}" 已存在，旧配置将会被覆盖，是否继续？</Text>
          <Group justify="flex-end" gap="sm">
            <Button variant="default" onClick={() => setShowOverwriteConfirm(false)}>取消</Button>
            <Button color="orange" onClick={() => { setShowOverwriteConfirm(false); doSave(); }}>确认覆盖</Button>
          </Group>
        </Stack>
      </Modal>
      <Modal opened={showTestWarning} onClose={() => setShowTestWarning(false)} title="测试警告" centered size="sm">
        <Stack gap="md">
          <Text>连接测试未通过或未进行测试，是否仍要保存？</Text>
          <Group justify="flex-end" gap="sm">
            <Button variant="default" onClick={() => setShowTestWarning(false)}>取消</Button>
            <Button color="yellow" onClick={() => { setShowTestWarning(false); doSave(); }}>仍要保存</Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}

import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Modal, Stack, TextInput, Textarea, Button, Group, Text as MantineText } from "@mantine/core";
import type { Prompt } from "../types";

interface PromptFormModalProps {
  opened: boolean;
  onClose: () => void;
  isEditMode: boolean;
  initialPrompt?: Prompt | null;
  prompts: Prompt[];
  onSaved: (promptId: number | null, isNew: boolean) => void;
}

export default function PromptFormModal({ opened, onClose, isEditMode, initialPrompt, prompts, onSaved }: PromptFormModalProps) {
  const [form, setForm] = useState({ id: null as number | null, name: "", summary: "", content: "" });
  const [isSaving, setIsSaving] = useState(false);
  const [showOverwriteConfirm, setShowOverwriteConfirm] = useState(false);

  useEffect(() => {
    if (opened) {
      if (initialPrompt) {
        setForm({ id: initialPrompt.id, name: initialPrompt.name, summary: initialPrompt.summary, content: initialPrompt.content });
      } else {
        setForm({ id: null, name: "", summary: "", content: "" });
      }
    }
  }, [opened, initialPrompt]);

  const doSave = async () => {
    setIsSaving(true);
    try {
      const payload: Prompt = { id: isEditMode ? form.id : null, name: form.name.trim(), summary: form.summary.trim(), content: form.content.trim() };
      const newId = await invoke<number>("add_or_update_a_prompt", { promptPayload: payload });
      onSaved(newId, !isEditMode);
      onClose();
    } catch (e) {
      console.error("保存 Prompt 失败:", e);
      alert(`保存失败: ${e}`);
    } finally {
      setIsSaving(false);
    }
  };

  const handleSave = async () => {
    if (!form.name.trim() || !form.content.trim()) { alert("name 和 content 为必填项"); return; }
    if (!isEditMode) {
      const existing = prompts.find(p => p.name === form.name.trim());
      if (existing) { setShowOverwriteConfirm(true); return; }
    }
    await doSave();
  };

  return (
    <>
      <Modal opened={opened} onClose={onClose} title={isEditMode ? "修改 Prompt" : "添加 Prompt"} centered size="lg">
        <Stack gap="sm">
          <TextInput label="Name" placeholder="例如: 写作助手" value={form.name} onChange={(e) => setForm({ ...form, name: e.currentTarget.value })} required disabled={isEditMode} readOnly={isEditMode} />
          <TextInput label="Summary" placeholder="例如: 用于文章写作的提示词 (选填)" value={form.summary} onChange={(e) => setForm({ ...form, summary: e.currentTarget.value })} />
          <Textarea label="Content" placeholder="请输入 Prompt 内容..." value={form.content} onChange={(e) => setForm({ ...form, content: e.currentTarget.value })} required minRows={6} autosize maxRows={12} />
          <Group justify="flex-end" mt="md">
            <Button variant="subtle" onClick={onClose}>取消</Button>
            <Button onClick={handleSave} loading={isSaving}>确认</Button>
          </Group>
        </Stack>
      </Modal>
      <Modal opened={showOverwriteConfirm} onClose={() => setShowOverwriteConfirm(false)} title="确认覆盖" centered size="sm">
        <Stack gap="md">
          <MantineText>Prompt "{form.name}" 已存在，旧配置将会被覆盖，是否继续？</MantineText>
          <Group justify="flex-end" gap="sm">
            <Button variant="default" onClick={() => setShowOverwriteConfirm(false)}>取消</Button>
            <Button color="orange" onClick={() => { setShowOverwriteConfirm(false); doSave(); }}>确认覆盖</Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}

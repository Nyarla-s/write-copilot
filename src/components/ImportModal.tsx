import { useState, useEffect } from "react";
import { Modal, Stack, Text, TextInput, Button, Group, NumberInput } from "@mantine/core";
import { open } from "@tauri-apps/plugin-dialog";

interface ImportModalProps {
  opened: boolean;
  onClose: () => void;
  onConfirm: (form: { path: string; chunkSize: number | null; overlap: number | null; embedBatchSize: number | null }) => void;
}

export default function ImportModal({ opened, onClose, onConfirm }: ImportModalProps) {
  const [form, setForm] = useState({
    path: "",
    chunkSize: 500 as number | null,
    overlap: 50 as number | null,
    embedBatchSize: 10 as number | null,
  });

  // 当弹窗打开时重置表单
  useEffect(() => {
    if (opened) {
      setForm({ path: "", chunkSize: 500, overlap: 50, embedBatchSize: 10 });
    }
  }, [opened]);

  const handleSelectDirectory = async () => {
    try {
      const selected = await open({ directory: true, multiple: false, title: "选择目录" });
      if (selected) {
        setForm((prev) => ({ ...prev, path: selected as string }));
      }
    } catch (e) {
      console.error(e);
    }
  };

  return (
    <Modal opened={opened} onClose={onClose} title="导入新资料" centered size="md">
      <Stack gap="md">
        <Stack gap="xs">
          <Text size="sm" fw={500}>选择目录</Text>
          <Group gap="sm">
            <TextInput style={{ flex: 1 }} value={form.path} placeholder="请选择要导入的资料目录" readOnly />
            <Button variant="light" onClick={handleSelectDirectory}>浏览</Button>
          </Group>
        </Stack>
        <NumberInput label="Chunk Size" description="每个文本块的目标大小（字符数）" placeholder="500" value={form.chunkSize ?? ""} onChange={(value) => setForm((prev) => ({ ...prev, chunkSize: value as number }))} min={1} max={10000} step={100} />
        <NumberInput label="Overlap" description="相邻文本块的重叠大小（字符数）" placeholder="50" value={form.overlap ?? ""} onChange={(value) => setForm((prev) => ({ ...prev, overlap: value as number }))} min={1} max={10000} step={10} />
        <NumberInput label="Embed Batch Size" description="向量化处理的批次大小" placeholder="10" value={form.embedBatchSize ?? ""} onChange={(value) => setForm((prev) => ({ ...prev, embedBatchSize: value as number }))} min={1} max={8192} step={1} />
        <Group justify="flex-end" gap="sm" mt="md">
          <Button variant="default" onClick={onClose}>取消</Button>
          <Button onClick={() => onConfirm(form)}>确定</Button>
        </Group>
      </Stack>
    </Modal>
  );
}

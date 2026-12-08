import {
  Stack,
  Text,
  Select,
  Divider,
  Button,
  Paper,
  Group,
  Progress,
  ScrollArea,
} from "@mantine/core";
import type { Prompt, ProgressEvent, EmbedProgressEvent } from "../types";

interface SidebarProps {
  selectedDir: string | null;
  providers: string[];
  models: string[];
  prompts: Prompt[];
  selectedProvider: string | null;
  selectedModel: string | null;
  selectedPrompt: number | null;
  setSelectedProvider: (v: string | null) => void;
  setSelectedModel: (v: string | null) => void;
  setSelectedPrompt: (v: number | null) => void;
  polishProviders: string[];
  polishModels: string[];
  polishPrompts: Prompt[];
  selectedPolishProvider: string | null;
  selectedPolishModel: string | null;
  selectedPolishPrompt: number | null;
  setSelectedPolishProvider: (v: string | null) => void;
  setSelectedPolishModel: (v: string | null) => void;
  setSelectedPolishPrompt: (v: number | null) => void;
  isProcessing: boolean;
  progress: ProgressEvent | null;
  isEmbedding: boolean;
  embedProgress: EmbedProgressEvent | null;
  onOpenImportModal: () => void;
  onOpenLLMConfigModal: () => void;
}

export default function Sidebar(props: SidebarProps) {
  const {
    selectedDir, providers, models, prompts,
    selectedProvider, selectedModel, selectedPrompt,
    setSelectedProvider, setSelectedModel, setSelectedPrompt,
    polishProviders, polishModels, polishPrompts,
    selectedPolishProvider, selectedPolishModel, selectedPolishPrompt,
    setSelectedPolishProvider, setSelectedPolishModel, setSelectedPolishPrompt,
    isProcessing, progress, isEmbedding, embedProgress,
    onOpenImportModal, onOpenLLMConfigModal,
  } = props;

  return (
    <ScrollArea flex={1}>
      <Stack gap="sm">
        <Stack gap={2}>
          <Text size="sm" fw={500}>Providers</Text>
          <Select placeholder="选择 AI Provider" data={providers} value={selectedProvider} onChange={setSelectedProvider} />
        </Stack>
        <Stack gap={2}>
          <Text size="sm" fw={500}>Models</Text>
          <Select placeholder="选择 Model" data={models} value={selectedModel} onChange={setSelectedModel} searchable disabled={!selectedProvider || models.length === 0} />
        </Stack>
        <Stack gap={2}>
          <Text size="sm" fw={500}>Prompts</Text>
          <Select placeholder="选择 Prompt" data={prompts.map((p) => ({ value: String(p.id), label: p.name }))} value={selectedPrompt !== null ? String(selectedPrompt) : null} onChange={(value) => setSelectedPrompt(value ? Number(value) : null)} searchable />
        </Stack>
        <Divider />
        <Stack gap={2}>
          <Text size="sm" fw={500}>润色 Providers</Text>
          <Select placeholder="选择润色 AI Provider" data={polishProviders} value={selectedPolishProvider} onChange={setSelectedPolishProvider} />
        </Stack>
        <Stack gap={2}>
          <Text size="sm" fw={500}>润色 Models</Text>
          <Select placeholder="选择润色 Model" data={polishModels} value={selectedPolishModel} onChange={setSelectedPolishModel} searchable disabled={!selectedPolishProvider || polishModels.length === 0} />
        </Stack>
        <Stack gap={2}>
          <Text size="sm" fw={500}>润色 Prompt</Text>
          <Select placeholder="选择润色 Prompt" data={polishPrompts.map((p) => ({ value: String(p.id), label: p.name }))} value={selectedPolishPrompt !== null ? String(selectedPolishPrompt) : null} onChange={(value) => setSelectedPolishPrompt(value ? Number(value) : null)} searchable />
        </Stack>
        <Divider />
        <Button variant="light" fullWidth onClick={onOpenImportModal} loading={isProcessing} disabled={isProcessing}>
          {isProcessing ? "处理中..." : "导入新资料"}
        </Button>
        <Button variant="light" fullWidth onClick={onOpenLLMConfigModal}>
          大模型配置
        </Button>
        {selectedDir && (
          <Paper p="xs" withBorder radius="sm">
            <Text size="xs" c="dimmed">当前目录：</Text>
            <Text size="sm" lineClamp={2}>{selectedDir}</Text>
          </Paper>
        )}
        {isProcessing && progress && <ProgressCard title="处理进度" current={progress.current} total={progress.total} message={progress.message} color="blue" />}
        {isEmbedding && embedProgress && <ProgressCard title="向量化进度" current={embedProgress.current} total={embedProgress.total} message={embedProgress.message} color={embedProgress.phase === "error" ? "red" : "green"} />}
        <Divider my="xs" />
      </Stack>
    </ScrollArea>
  );
}

function ProgressCard({ title, current, total, message, color }: { title: string; current: number; total: number; message: string; color: string }) {
  return (
    <Paper p="xs" withBorder radius="sm">
      <Stack gap={4}>
        <Group justify="space-between">
          <Text size="xs" c="dimmed">{title}</Text>
          <Text size="xs" c={color}>{current}/{total}</Text>
        </Group>
        <Progress value={total > 0 ? (current / total) * 100 : 0} size="sm" animated color={color} />
        <Text size="xs" c="dimmed" lineClamp={2}>{message}</Text>
      </Stack>
    </Paper>
  );
}

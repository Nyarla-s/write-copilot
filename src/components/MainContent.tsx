import { Paper, Stack, Button, Group, Textarea } from "@mantine/core";
import QuillEditor, { QuillEditorRef } from "./QuillEditor";
import { RefObject } from "react";

interface MainContentProps {
  editorRef: RefObject<QuillEditorRef | null>;
  isContentSaving: boolean;
  onSaveContent: () => void;
  onSearchBySelection: () => void;
  onWriteHint: () => void;
  onPolishSelection: () => void;
  chatResponse: string;
  isWriting: boolean;
  isPolishing: boolean;
}

export default function MainContent({
  editorRef,
  isContentSaving,
  onSaveContent,
  onSearchBySelection,
  onWriteHint,
  onPolishSelection,
  chatResponse,
  isWriting,
  isPolishing,
}: MainContentProps) {
  return (
    <Paper
      shadow="xs"
      p="md"
      radius="md"
      withBorder
      style={{ 
        height: "calc(100vh - 56px - 32px)",
        display: "flex",
        flexDirection: "column"
      }}
    >
      <Stack gap="md" style={{ flex: 1, minHeight: 0 }}>
        <QuillEditor ref={editorRef} />
      </Stack>
      <Group mt="md">
        <Button onClick={onSaveContent} loading={isContentSaving}>
          保存
        </Button>
        <Button onClick={onSearchBySelection} variant="light">
          按选中片段搜索
        </Button>
        <Button onClick={onWriteHint} variant="light" color="blue" loading={isWriting} disabled={isPolishing}>
          根据参考片段续写
        </Button>
        <Button onClick={onPolishSelection} variant="light" color="green" loading={isPolishing} disabled={isWriting}>
          润色所选文本
        </Button>
      </Group>
      <Textarea
        mt="md"
        label="续写结果"
        value={chatResponse}
        readOnly
        autosize
        minRows={3}
        maxRows={10}
        placeholder="续写结果将显示在这里..."
      />
    </Paper>
  );
}

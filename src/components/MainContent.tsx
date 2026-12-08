import { Paper, Stack, Textarea, Button, Group } from "@mantine/core";
import QuillEditor, { QuillEditorRef } from "./QuillEditor";
import { RefObject } from "react";

interface MainContentProps {
  editorRef: RefObject<QuillEditorRef | null>;
  chatResponse: string;
  isContentSaving: boolean;
  isGenerating: boolean;
  onSaveContent: () => void;
  onGenerate: () => void;
}

export default function MainContent({
  editorRef,
  chatResponse,
  isContentSaving,
  isGenerating,
  onSaveContent,
  onGenerate,
}: MainContentProps) {
  return (
    <Paper
      shadow="xs"
      p="md"
      radius="md"
      withBorder
      style={{ height: "calc(100vh - 56px - 32px)" }}
    >
      <Stack gap="md" h="75%">
        <QuillEditor ref={editorRef} />
      </Stack>
      <Textarea
        value={chatResponse}
        readOnly
        autosize
        minRows={3}
        maxRows={10}
        label="AI 写作助手"
        mt="md"
        style={{ maxHeight: "300px", overflow: "auto" }}
      />
      <Group>
        <Button onClick={onSaveContent} loading={isContentSaving}>
          保存
        </Button>
        <Button onClick={onGenerate} loading={isGenerating} color="blue">
          生成
        </Button>
      </Group>
    </Paper>
  );
}

import { useState } from "react";
import {
  Stack,
  Title,
  Divider,
  TextInput,
  Button,
  Group,
  Text,
  Loader,
  ScrollArea,
  Card,
  Modal,
  Checkbox,
} from "@mantine/core";
import type { SearchResult } from "../types";

interface SearchPanelProps {
  searchKeyword: string;
  setSearchKeyword: (v: string) => void;
  searchResults: SearchResult[];
  isSearching: boolean;
  onSearch: () => void;
  onSelectedResultsChange: (writeHint: string[]) => void;
}

export default function SearchPanel({
  searchKeyword,
  setSearchKeyword,
  searchResults,
  isSearching,
  onSearch,
  onSelectedResultsChange,
}: SearchPanelProps) {
  const [selectedChunk, setSelectedChunk] = useState<SearchResult | null>(null);
  const [selectedResultIds, setSelectedResultIds] = useState<Set<number>>(new Set());

  return (
    <>
      <Stack gap="sm" h="100%">
        <Title order={5}>搜索</Title>
        <Divider />
        <form
          onSubmit={(e) => {
            e.preventDefault();
            onSearch();
          }}
        >
          <Group gap="xs">
            <TextInput
              value={searchKeyword}
              onChange={(e) => setSearchKeyword(e.currentTarget.value)}
              placeholder="输入关键词..."
              style={{ flex: 1 }}
            />
            <Button onClick={onSearch} loading={isSearching}>
              搜索
            </Button>
          </Group>
        </form>
        <Divider my="xs" />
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
                  <Group justify="space-between" align="flex-start">
                    <Checkbox
                      checked={selectedResultIds.has(chunk.chunk_id)}
                      onChange={(event) => {
                        event.stopPropagation();
                        const newSet = new Set(selectedResultIds);
                        if (event.currentTarget.checked) {
                          newSet.add(chunk.chunk_id);
                        } else {
                          newSet.delete(chunk.chunk_id);
                        }
                        setSelectedResultIds(newSet);
                        
                        // 通知父组件选中的结果变化
                        const writeHint = searchResults
                          .filter(([c]) => newSet.has(c.chunk_id))
                          .map(([c]) => c.content);
                        onSelectedResultsChange(writeHint);
                      }}
                      onClick={(e) => e.stopPropagation()}
                    />
                    <Stack gap={0} style={{ flex: 1 }}>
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
                  </Group>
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

      {/* 搜索结果详情弹窗 */}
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

import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";
import { openPath } from "@tauri-apps/plugin-opener";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AppShell,
  Burger,
  Button,
  TextInput,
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
} from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";

// 定义 ChunkMetadata 类型
interface ChunkMetadata {
  chunk_id: number;
  source_file_path: string;
  file_name: string;
  chunk_index: number;
  start_char_offset: number;
  end_char_offset: number;
  content: string;
  prev_chunk_id: number | null;
  next_chunk_id: number | null;
}

// 搜索结果类型
type SearchResult = [ChunkMetadata, number];

function App() {
  const [greetMsg, setGreetMsg] = useState("");
  const [name, setName] = useState("");
  const [selectedDir, setSelectedDir] = useState<string | null>(null);
  const [navbarOpened, { toggle: toggleNavbar }] = useDisclosure(true);
  const [asideOpened, { toggle: toggleAside }] = useDisclosure(true);

  // 搜索相关状态
  const [searchKeyword, setSearchKeyword] = useState("");
  const [searchResults, setSearchResults] = useState<SearchResult[]>([]);
  const [isSearching, setIsSearching] = useState(false);

  async function greet() {
    setGreetMsg(await invoke("greet", { name }));
  }

  // 搜索功能
  const handleSearch = async () => {
    if (!searchKeyword.trim()) return;
    setIsSearching(true);
    try {
      const results = await invoke<SearchResult[]>("search_in", {
        keyWord: searchKeyword,
      });
      setSearchResults(results);
    } catch (e) {
      console.error("搜索失败:", e);
      setSearchResults([]);
    } finally {
      setIsSearching(false);
    }
  };

  const handleOpenFile = async () => {
    try {
      await openPath("G:\\tmp.txt");
    } catch (e) {
      console.error(e);
    }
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
        const result = await invoke<string>("set_work_dir", { path: dirPath });
        console.log("set_work_dir result:", result);
      }
    } catch (e) {
      console.error(e);
    }
  };

  return (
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
            <Title order={5}>文件列表</Title>
            <Divider />
            <Button variant="light" fullWidth onClick={handleOpenFile}>
              打开文件
            </Button>
            <Button variant="light" fullWidth onClick={handleSelectDirectory}>
              选取目录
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
        <Paper shadow="xs" p="md" radius="md" withBorder h="100%">
          <Stack gap="md">
            <Title order={4}>主内容区</Title>
            <Divider />
            <Text>欢迎使用 Tauri + React + Mantine</Text>
            <Text size="sm" c="dimmed">
              在此处进行写作与编辑。
            </Text>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                greet();
              }}
            >
              <Stack gap="sm">
                <TextInput
                  value={name}
                  onChange={(e) => setName(e.currentTarget.value)}
                  placeholder="请输入名字..."
                  label="名字"
                />
                <Button type="submit">打招呼</Button>
              </Stack>
            </form>

            {greetMsg && (
              <Paper p="sm" withBorder>
                <Text>{greetMsg}</Text>
              </Paper>
            )}
          </Stack>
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
                <Card key={chunk.chunk_id} p="xs" withBorder radius="sm">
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
  );
}

export default App;

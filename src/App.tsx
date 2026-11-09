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
} from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";

function App() {
  const [greetMsg, setGreetMsg] = useState("");
  const [name, setName] = useState("");
  const [selectedDir, setSelectedDir] = useState<string | null>(null);
  const [navbarOpened, { toggle: toggleNavbar }] = useDisclosure(true);
  const [asideOpened, { toggle: toggleAside }] = useDisclosure(true);

  async function greet() {
    setGreetMsg(await invoke("greet", { name }));
  }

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

      {/* 右侧列 - 信息面板 */}
      <AppShell.Aside p="md">
        <ScrollArea flex={1}>
          <Stack gap="sm">
            <Title order={5}>信息面板</Title>
            <Divider />
            <Text size="sm" c="dimmed">
              详情、设置和帮助信息将显示在此处。
            </Text>
            <Divider my="xs" />
            <Text size="xs" c="dimmed">
              统计
            </Text>
            <Paper p="sm" withBorder>
              <Stack gap={4}>
                <Text size="sm">字数：0</Text>
                <Text size="sm">段落：0</Text>
                <Text size="sm">阅读时长：0 分钟</Text>
              </Stack>
            </Paper>
          </Stack>
        </ScrollArea>
      </AppShell.Aside>
    </AppShell>
  );
}

export default App;

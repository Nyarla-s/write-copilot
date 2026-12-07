import { useEffect, useRef, forwardRef, useImperativeHandle } from "react";
import Quill from "quill";
import type { Range } from "quill";
import "quill/dist/quill.snow.css";

// 自定义首行缩进 attributor（使用 text-indent 样式）
const Parchment = Quill.import("parchment") as any;
const IndentAttributor = new Parchment.StyleAttributor("indent", "text-indent", {
  scope: Parchment.Scope.BLOCK,
  whitelist: ["24px", "28px", "32px", "36px", "40px", "48px", "56px", "64px", "72px", "96px"],
});
Quill.register(IndentAttributor, true);

// 自定义行间距 attributor（使用 line-height 样式）
const LineHeightAttributor = new Parchment.StyleAttributor("lineHeight", "line-height", {
  scope: Parchment.Scope.BLOCK,
  whitelist: ["1", "1.5", "1.75", "2", "2.5", "3"],
});
Quill.register(LineHeightAttributor, true);

// 自定义字体大小 attributor（使用 font-size 样式）
const FontSizeAttributor = new Parchment.StyleAttributor("size", "font-size", {
  scope: Parchment.Scope.INLINE,
  whitelist: ["12px", "14px", "16px", "18px", "20px", "24px", "28px", "32px", "36px", "48px"],
});
Quill.register(FontSizeAttributor, true);

export interface QuillEditorRef {
  getText: () => string;
  getHTML: () => string;
  setContent: (html: string) => void;
}

interface QuillEditorProps {
  placeholder?: string;
  defaultValue?: string;
}

const QuillEditor = forwardRef<QuillEditorRef, QuillEditorProps>(
  ({ placeholder = "在此处进行写作与编辑...", defaultValue = "" }, ref) => {
    const containerRef = useRef<HTMLDivElement>(null);
    const quillRef = useRef<Quill | null>(null);
    const isInitializedRef = useRef(false);

    useEffect(() => {
      if (!containerRef.current || isInitializedRef.current) return;

      // 创建编辑器容器
      const editorDiv = document.createElement("div");
      containerRef.current.appendChild(editorDiv);

      // 初始化 Quill
      quillRef.current = new Quill(editorDiv, {
        theme: "snow",
        placeholder,
        modules: {
          toolbar: {
            container: [
              [{ header: [1, 2, 3, false] }],
              ["bold", "italic", "underline", "strike"],
              [{ color: [] }, { background: [] }],
              ["font-size"],
              [{ list: "ordered" }, { list: "bullet" }],
              ["first-line-indent"],
              ["line-height"],
              ["blockquote"],
              ["clean"],
            ],
            handlers: {
              "first-line-indent": function (this: { quill: Quill }) {
                const quill = this.quill;
                const range: Range | null = quill.getSelection();
                if (range) {
                  const formats = quill.getFormat(range);
                  const currentIndent = formats.indent as string;
                  
                  // 切换首行缩进：如果有缩进则取消，没有则根据字体大小设置
                  if (currentIndent) {
                    quill.format("indent", false, Quill.sources.USER);
                  } else {
                    // 获取当前字体大小
                    const fontSize = formats.size as string;
                    // 解析字体大小（去掉 px 单位）
                    const fontSizeValue = fontSize ? parseInt(fontSize) : 16;
                    // 计算两个字体大小的缩进值
                    const indentValue = `${fontSizeValue * 2}px`;
                    quill.format("indent", indentValue, Quill.sources.USER);
                  }
                }
              },
            },
          },
        },
      });

      // 设置默认内容
      if (defaultValue) {
        quillRef.current.clipboard.dangerouslyPasteHTML(defaultValue);
      }

      // 监听文本变化，修复回车换行后的缩进值
      quillRef.current.on("text-change", (delta) => {
        const quill = quillRef.current;
        if (!quill) return;

        // 检查是否有新行创建
        delta.ops.forEach((op) => {
          if (op.insert && typeof op.insert === "string" && op.insert.includes("\n")) {
            // 获取新行的格式
            const index = delta.ops.indexOf(op);
            let currentIndex = 0;
            for (let i = 0; i < index; i++) {
              const insertOp = delta.ops[i].insert;
              const opLen = typeof insertOp === "string" ? insertOp.length : 1;
              currentIndex += opLen;
            }

            // 获取新行开头的格式
            const formats = quill.getFormat(currentIndex, 1);
            if (formats.indent && formats.size) {
              // 重新计算缩进值
              const fontSizeValue = parseInt(formats.size as string);
              const correctIndent = `${fontSizeValue * 2}px`;
              if (formats.indent !== correctIndent) {
                // 找到新行的位置并修复缩进
                const lineIndex = currentIndex;
                quill.formatLine(lineIndex, 1, "indent", correctIndent, Quill.sources.API);
              }
            }
          }
        });
      });

      // 为工具栏按钮添加 tooltip
      const toolbar = containerRef.current.querySelector(".ql-toolbar");
      if (toolbar) {
        // 添加首行缩进按钮图标
        const firstLineIndentButton = toolbar.querySelector(".ql-first-line-indent");
        if (firstLineIndentButton) {
          firstLineIndentButton.innerHTML = `
            <svg viewBox="0 0 18 18">
              <line class="ql-stroke" x1="3" x2="15" y1="4" y2="4"></line>
              <line class="ql-stroke" x1="7" x2="15" y1="8" y2="8"></line>
              <line class="ql-stroke" x1="7" x2="15" y1="12" y2="12"></line>
              <line class="ql-stroke" x1="3" x2="15" y1="16" y2="16"></line>
              <polyline class="ql-fill ql-stroke" points="3 8 3 4 5 6 3 8"></polyline>
            </svg>
          `;

          // 点击按钮时切换激活状态
          firstLineIndentButton.addEventListener("click", () => {
            firstLineIndentButton.classList.toggle("ql-active");
          });
        }

        // 创建行间距下拉菜单
        const lineHeightButton = toolbar.querySelector(".ql-line-height");
        if (lineHeightButton) {
          const select = document.createElement("select");
          select.className = "ql-lineHeight";
          select.title = "行间距";
          select.innerHTML = `
            <option value="" selected>行间距</option>
            <option value="1">1 倍</option>
            <option value="1.5">1.5 倍</option>
            <option value="1.75">1.75 倍</option>
            <option value="2">2 倍</option>
            <option value="2.5">2.5 倍</option>
            <option value="3">3 倍</option>
          `;
          
          select.addEventListener("change", () => {
            if (quillRef.current) {
              const range = quillRef.current.getSelection();
              if (range) {
                const value = select.value;
                if (value) {
                  quillRef.current.format("lineHeight", value, Quill.sources.USER);
                } else {
                  quillRef.current.format("lineHeight", false, Quill.sources.USER);
                }
              }
            }
          });
          
          lineHeightButton.parentNode?.replaceChild(select, lineHeightButton);
        }

        // 创建字体大小下拉菜单
        const fontSizeButton = toolbar.querySelector(".ql-font-size");
        if (fontSizeButton) {
          const select = document.createElement("select");
          select.className = "ql-size";
          select.title = "字体大小";
          select.innerHTML = `
            <option value="" selected>字体大小</option>
            <option value="12px">12px</option>
            <option value="14px">14px</option>
            <option value="16px">16px</option>
            <option value="18px">18px</option>
            <option value="20px">20px</option>
            <option value="24px">24px</option>
            <option value="28px">28px</option>
            <option value="32px">32px</option>
            <option value="36px">36px</option>
            <option value="48px">48px</option>
          `;
          
          select.addEventListener("change", () => {
            if (quillRef.current) {
              const range = quillRef.current.getSelection();
              if (range) {
                const value = select.value;
                if (value) {
                  quillRef.current.format("size", value, Quill.sources.USER);
                } else {
                  quillRef.current.format("size", false, Quill.sources.USER);
                }
              }
            }
          });
          
          fontSizeButton.parentNode?.replaceChild(select, fontSizeButton);
        }

        const tooltipMap: Record<string, string> = {
          "ql-bold": "加粗",
          "ql-italic": "斜体",
          "ql-underline": "下划线",
          "ql-strike": "删除线",
          "ql-blockquote": "引用",
          "ql-clean": "清除格式",
          "ql-list": "列表",
          "ql-header": "标题",
          "ql-color": "字体颜色",
          "ql-background": "背景颜色",
          "ql-first-line-indent": "首行缩进",
        };

        Object.entries(tooltipMap).forEach(([className, tooltip]) => {
          const buttons = toolbar.querySelectorAll(`.${className}`);
          buttons.forEach((button) => {
            const value = button.getAttribute("value");
            if (className === "ql-list") {
              button.setAttribute("title", value === "ordered" ? "有序列表" : "无序列表");
            } else if (className === "ql-header") {
              const headerText = value ? `标题 ${value}` : "正文";
              button.setAttribute("title", headerText);
            } else {
              button.setAttribute("title", tooltip);
            }
          });
        });
      }

      isInitializedRef.current = true;

      return () => {
        // 清理 DOM 和重置状态
        if (containerRef.current) {
          containerRef.current.innerHTML = "";
        }
        quillRef.current = null;
        isInitializedRef.current = false;
      };
    }, []);

    useImperativeHandle(ref, () => ({
      getText: () => {
        return quillRef.current?.getText() || "";
      },
      getHTML: () => {
        return quillRef.current?.root.innerHTML || "";
      },
      setContent: (html: string) => {
        if (quillRef.current) {
          quillRef.current.clipboard.dangerouslyPasteHTML(html);
        }
      },
    }));

    return (
      <div
        style={{
          flex: 1,
          minHeight: 0,
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
        }}
      >
        <div
          ref={containerRef}
          style={{
            flex: 1,
            minHeight: 0,
            display: "flex",
            flexDirection: "column",
          }}
        />
      </div>
    );
  }
);

QuillEditor.displayName = "QuillEditor";

export default QuillEditor;



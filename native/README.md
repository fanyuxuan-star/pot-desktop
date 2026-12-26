# Pot Native 0.1.0 • Windows x64

单独的 Rust 应用：egui/eframe + OpenGL，原生窗口，无 Node、WebView 和 JavaScript。
从 feat/local-improvements 分出，旧版 Pot 文件、配置与数据库独立保留，未迁移旧插件或历史。
此版以 Windows 日常翻译为主，未实现旧版全部功能（如托盘、同步和自动更新）。

## 打开和使用

将整个 PotNative 文件夹放到当前用户可写的位置，双击 pot-native.exe。使用 Esc 最小化待命，点窗口 × 退出。应用只运行一个实例。

- 输入英文，Ctrl + Enter 翻译。默认 Google 翻译是联网服务（非正式接口，可用性取决于网络及服务方）。如为内部文档，请先在「服务」选择自己的内网服务。不会自动切换外部服务。
- Ctrl + Alt + Q 取选区（基于 Windows UI Automation，非所有应用都支持）。若取不到，手动 Ctrl + C 复制后按 Ctrl + Alt + V。Ctrl + Alt + W 唤起输入。默认只填入文字，「服务」中可开启自动提交。
- Win + Shift + S 截图后按 Ctrl + Alt + O 或点「识别截图」。也可拖入 PNG/JPEG/BMP。识别后检查文字，再点翻译。Windows OCR 使用系统语言包，英文优先选项没有 en-US 引擎时回退到系统识别。识别结果可能需要校对。
- 原文和译文分别有「朗读」。Windows SAPI 优先尝试匹配中英文声音，未匹配则使用当前默认声音。
- 历史、选中服务、开关以明文存于 EXE 旁的 state.json。最近 100 条，可搜索、打开、复制、清空；关闭保存不删除已有记录。
- 结果区支持选中复制。停止等待、切换翻译服务或更改输入会丢弃过期结果，不保证撤销已经送出的请求或停止已开始的播放。

## 添加内网或外网翻译

「服务 → 添加模型」，输入名称、含 /v1 的接口地址（也接受完整 /chat/completions 路径）及实际模型 ID。内网默认强制直连；外网按需取消，使用系统代理设置。流式协议为 OpenAI Chat Completions SSE，不支持时取消流式。保存后自动选中新服务，可在服务页编辑当前模型。

API 密钥只填环境变量名，例如 POT_API_KEY，实际值由启动程序的环境提供，设置后重新启动。不要把密钥写进地址、提示词或插件清单。具有当前用户权限的进程插件可以访问继承的环境，只安装可信插件。

也可以手写 plugins/my-model/plugin.json，然后点「重新扫描」：

```json
{
  "name": "内网模型",
  "kind": "translate",
  "driver": "openai",
  "url": "http://127.0.0.1:11434/v1",
  "model": "replace-with-model-id",
  "direct": true,
  "stream": true,
  "key_env": "",
  "prompt": "请翻译成 {{target}}，只输出译文。"
}
```

## 进程插件 v1

在「服务 → 打开插件目录」新建文件夹，放入 plugin.json、Windows EXE 和需要的资源。以 UTF-8 保存文件，重扫后从对应下拉框选择，无需重新编译主程序。插件只在调用时启动，不会在扫描时执行。一个目录注册一个服务，同类名称唯一。

```json
{"name":"本地识别","kind":"ocr","driver":"process","entry":"my-ocr.exe"}
```

进程工作目录为插件目录。每次调用通过 stdin 写入单行 UTF-8 JSON 后关闭输入。stdout 仅写一个 UTF-8 JSON 对象，退出码 0；不要向 stdout 打印日志。单次上限 60 秒，输出上限 2,000,000 字节。此版为一次一进程，不是模型保活运行时；重模型可在受控的本机服务中常驻，而插件作为客户端。

| kind | input | 成功响应 |
| --- | --- | --- |
| translate | 原文 | `{"text":"译文"}` |
| ocr | 本机图片绝对路径，剪贴板临时文件调用结束后清理 | `{"text":"识别结果"}` |
| tts | 待朗读文字，插件负责播放 | `{"ok":true}` |

请求示例：`{"version":1,"kind":"translate","input":"hello","target":"zh-CN"}`。target 是当前选中的译文语言代码（zh-CN、en、ja、ko、de、fr），并非对输入文本语种的判定。错误返回 `{"error":"用户可读的信息"}`。

随附示例「离线词典 · 示例」只查 words.json 中的有限词条，试试 hello 或 Please review the attached document.。源码位于 native/src/bin/glossary.rs，协议测试桩在 native/examples/probe.rs。

## 从源码构建

在仓库根目录运行 PowerShell：`./native/build.ps1`。需要 Windows x64 Rust 工具链，此版用 Windows GNU + MinGW 构建。输出 PotNative/ 和 dist/PotNative-0.1.0-windows-x64.zip；如已运行，请退出后再打包。脚本会更新内置词典示例；自定义插件请使用独立目录。

在 native 目录中：
- `cargo test --release --locked` 普通离线测试（依赖需已缓存）。
- `cargo build --release --example probe` 后可运行进程协议测试。
- 在独立测试包中运行 `pot-native.exe --smoke`，加载自带词典后输出 preview-0.png、preview-2.png 并退出。设置 POT_BENCH=1 另记 main 到首轮 egui 布局结束的毫秒数，不含操作系统加载、最终呈现或翻译时间。
- 将 POT_TEST_IMAGE 设为 preview-0.png 绝对路径后，`cargo test --release --bin pot-native -- --include-ignored --nocapture` 还测试 Windows OCR、SAPI 合成临时 WAV、进程协议和联网翻译（固定字符串 Good morning）。

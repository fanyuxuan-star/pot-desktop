# Klang 0.2.8 • Windows x64

单独的 Rust 应用：egui + winit，默认使用 CPU 绘制、Windows GDI 显示（兼容模式：启动前设置环境变量 `POT_RENDERER=gl`，使用 eframe + OpenGL），原生窗口，无 Node、WebView 和 JavaScript。
从 feat/local-improvements 分出，旧版 Pot 文件、配置与数据库独立保留，未迁移旧插件或历史。
此版以 Windows 日常翻译为主，未实现旧版全部功能（如同步和自动更新）。

## 界面与字体

设置 → 界面与阅读 → 字体：展开后从 Windows DirectWrite 获取字体家族，支持搜索中文名或英文名。按名称保存，不依赖列表顺序。选中后加载该字体的常规字面，缺少的中文字符回退至微软雅黑。符号专用字体、非本地或不兼容的字体可能无法用于正文；原设置中的微软雅黑、宋体、黑体继续有效。
悬停约半秒可查看设置、操作和服务说明。关键错误与数据发送提醒仍在相应页面显示。

## 打开和使用

将整个 Klang 文件夹放到当前用户可写的位置，双击 Klang.exe。Esc 隐藏到托盘，默认点 × 退出。在设置中可改为关闭到托盘。托盘为单实例。开启窗口时会多一个同名界面进程；回到托盘后释放整个界面及绘图资源，托盘进程保留热键、原文与译文。两者通过匿名管道传输，会话快照不写入文件。运行中的识别或翻译会先最小化等待结束再回收；仅点最小化按钮不会释放界面。

- 输入英文，Ctrl + Enter 翻译。默认 Google 翻译是联网服务（非正式接口，可用性取决于网络及服务方）。如为内部文档，请先在「服务」选择自己的内网服务。不会自动切换外部服务。
- Ctrl + Alt + Q 取选区（基于 Windows UI Automation，非所有应用都支持）。系统取词在独立短时进程里执行，不常驻托盘。可在设置开启「取不到选区时模拟 Ctrl+C」：系统取词失败或超时后等待松开修饰键，确认原窗口仍处于前台才模拟复制，会覆盖剪贴板；未检测到新文本则提示失败。也可手动 Ctrl + C 复制后按 Ctrl + Alt + V。Ctrl + Alt + I 唤起输入。划词默认自动翻译；输入等待手动确认，剪贴板快捷键沿用之前的设定。
- 按「文字识别」快捷键（Alt+1 预设，初始默认 Ctrl + Alt + O）或点「截图识别」。Klang 隐藏并定格各屏幕，左键拖出选区，松手自动调用当前 OCR；Esc 或右键取消。仅选区传给 OCR，不改剪贴板。也可点「粘贴」读取剪贴板图片（文字优先），或拖入 PNG/JPEG/BMP。截图识别成功后默认自动翻译，拖入文件、粘贴图片只识别。任一边小于 3 像素视为误点；高度不超过 64 且宽度不超过 900 像素的小截图会放大 2–4 倍并补边，深底反色，不会读取框外像素。Windows OCR 使用系统语言包，英文优先选项没有 en-US 引擎时回退到系统识别。识别结果可能需要校对。
- 设置 → 自动翻译：划词、截图识别、剪贴板快捷键独立开关。只发给当前主翻译引擎，不自动对比；内网文本请先切换到内网服务或关闭自动翻译。
- 设置 → 英文原文自动朗读：「划词后」「截图识别后」可单独启用，独立于自动翻译。朗读与翻译并行，只读原文一次。手动输入、剪贴板快捷键和文件不触发。轻量判断适用于含英文字母的拉丁文字，不是完整语种识别，其他拉丁语种也可能被朗读。新安装默认关闭；内网内容建议使用 Windows 本地语音。
- 使用 Klang.jpeg 中的 K 图标和系统标题栏，支持标题栏配色的 Windows 会同步浅色、深色或系统主题。
- 原文和译文分别有「朗读」。再点同一按钮或按 Esc 停止，另一行直接切换，切换页面或新建翻译也会停止。语音使用独立子进程，不占用翻译任务。Windows SAPI 优先尝试匹配中英文声音，未匹配则使用当前默认声音。
- 历史、选中服务、开关以明文存于 EXE 旁的 state.json。最近 100 条，可搜索、打开、复制、清空；关闭保存不删除已有记录。
- 结果区支持选中复制。停止等待、切换翻译服务或更改输入会丢弃过期结果，不保证撤销已经送出的请求或停止已开始的播放。

## 0.2 日常使用

- 唤窗：按下划词、剪贴板、输入或截图识别的全局快捷键时，记录光标所在屏幕（截图以松开时为准），在那块屏幕的工作区内显示窗口。能放下时优先向右、向下偏移 12 个逻辑像素，否则翻转或贴边。只在唤起时定位；没有鼠标悬浮图标。
- 设置 → 快捷键与唤窗：点击对应快捷键，再按组合键，松开全部按键即保存，按 Esc 或点击空白处取消。「Alt+1 / 2 / 3」按钮一键设置 Alt+1 文字识别（直接框选）、Alt+2 输入翻译、Alt+3 划词翻译，保留剪贴板快捷键。支持 Ctrl / Alt / Shift / Win 搭配字母、数字、Space、Enter、F1–F24，功能键可单独使用。若注册失败，保持原映射。取选区默认优先 UI Automation，失败后可选模拟 Ctrl+C（覆盖剪贴板，需松开组合键）。回车翻译可选，开启后 Shift+Enter 换行。
- 服务 → 对比翻译：选择最多两个额外引擎，返回翻译页勾选「对比」。每个引擎独立输出、计时、复制、朗读和保存记录。新划词、剪贴板文字、识别结果或切换主引擎会重置对比开关，防止内网文字默认发往其他服务。手动对比时会同时发送给列出的服务。
- 设置 → 界面与阅读：浅色、深色或跟随系统；微软雅黑、宋体、黑体；字号 14–28；可切换紧凑布局。
- 设置 → 后台运行：开机启动默认关闭。勾选后写入当前用户的 Windows 登录启动项，使用 --background 直接启动轻量托盘，不预加载图形界面。移动程序前请先取消勾选。托盘左键打开，右键退出。
- 服务 → 图片识别：选择「Paddle · 英文离线」使用官方 PP-OCRv5 移动检测 + 英文识别模型，仅 OCR 时启动独立 Rust 进程，退出即释放；采用系统 Windows ML，适用于水平英文截图。单次至多处理 160 个区域，中文、复杂版面或倾斜文字优先使用其他 OCR。模型版本、校验值和授权见 plugins/paddle/MODELS.txt。

## 添加内网或外网翻译

「服务 → 添加模型」，输入名称、含 /v1 的接口地址（也接受完整 /chat/completions 路径）及实际模型 ID。内网默认强制直连；外网按需取消，使用系统代理设置。流式协议为 OpenAI Chat Completions SSE，不支持时取消流式。保存后自动选中新服务，可在服务页编辑当前模型。

服务 → 翻译服务 → 千问机翻 → 编辑：使用百炼工作空间的兼容地址（以 /compatible-mode/v1 结尾），默认 qwen-mt-lite。已有 qwen-mt-* 模型会沿用原来的服务名和地址。自动识别源语言，仅传一条 user 消息，目标语种及领域通过 translation_options 指定。支持「通用」「计算机领域」或自定义英文领域说明。[阿里云使用说明](https://help.aliyun.com/zh/model-studio/machine-translation)

千问机翻和 OpenAI 兼容服务均可直接在 API Key 密码框粘贴密钥，点「保存并使用」立即生效。密钥存储于当前用户的 Windows 凭据管理器（Klang/Translation/…），插件文件只存引用。不要把密钥写进地址、提示词或插件清单。编辑时留空保留原凭据，输入新值替换，点「清除密钥」并保存会移除密钥并暂停该服务的请求。修改接口地址需重新填写密钥。更换电脑或 Windows 帐号后需要重新填写。无鉴权内网服务新建时可留空；旧版合法的 key_env 环境变量引用保留兼容。请为使用密钥的远程服务配置 HTTPS。

独立测试包可用 `Klang.exe --smoke --service-preview` 预览千问配置页，使用虚构地址和占位值。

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
| ocr | 本机图片绝对路径，框选与剪贴板临时文件调用结束后清理 | `{"text":"识别结果"}` |
| tts | 待朗读文字，插件负责播放 | `{"ok":true}` |

请求示例：`{"version":1,"kind":"translate","input":"hello","target":"zh-CN"}`。target 是当前选中的译文语言代码（zh-CN、en、ja、ko、de、fr），并非对输入文本语种的判定。错误返回 `{"error":"用户可读的信息"}`。

随附示例「离线词典 · 示例」只查 words.json 中的有限词条，试试 hello 或 Please review the attached document.。源码位于 native/src/bin/glossary.rs，协议测试桩在 native/examples/probe.rs。

## 从源码构建

在仓库根目录运行 PowerShell：`./native/build.ps1`。需要 Windows x64 Rust 工具链，此版用 Windows GNU + MinGW 构建。输出 .tools/release-028/Klang/ 和 dist/Klang-0.2.8-windows-x64.zip；如已运行，请退出后再打包。首次构建需要联网下载校验官方 ONNX 与字典，缓存位于 .tools/paddle。脚本会更新内置词典示例和 Paddle 插件；自定义插件请使用独立目录。

在 native 目录中：
- `cargo test --release --locked` 普通离线测试（依赖需已缓存）。
- `cargo build --release --example probe` 后可运行进程协议测试。
- 在独立测试包中运行 `Klang.exe --smoke`，加载自带词典后输出 preview-0.png、preview-2.png、preview-3.png 并退出。加 --compare-test 会额外将固定测试句发送给 Google 翻译。--monitor-test 在本机各显示器验证窗口位置，结果写入 monitors.txt。设置 POT_BENCH=1 另记 main 到首轮 egui 布局结束的毫秒数，不含操作系统加载、最终呈现或翻译时间。
- 将 POT_TEST_IMAGE 设为 preview-0.png 绝对路径后，`cargo test --release --bin klang -- --include-ignored --nocapture` 还测试 Paddle 进程识别、临时快捷键冲突、Windows OCR、SAPI 合成临时 WAV、进程协议和联网翻译（固定字符串 Good morning）。

- 用无个人配置的独立发布目录，设置 POT_BENCH=1 后执行 Klang.exe --background --tray-test，记录托盘就绪（tray-ready.txt）及五轮唤醒到首次布局、GDI 首帧提交和会话还原结果（startup.txt），自动退出。首轮注入固定划词事件 hello，由离线词典翻译，后续检查原文及译文是否恢复，不含系统取词时间，未测显示器最终呈现时间。

### 小米 MiMo TTS
在「服务 → 语音朗读 TTS」选「小米 MiMo TTS」。填写 API Key，点「保存密钥」，保存位置是当前用户的 Windows 凭据管理器（PotNative/MiMo），不写入 state.json。也可不保存而设置环境变量 MIMO_API_KEY 后重新启动。网络使用系统代理设置，请求固定发送至 https://api.xiaomimimo.com/v1/chat/completions 。选择此服务后，手动和自动朗读都会发送待朗读文字、风格和所选音色参数。
- 预置音色：mimo-v2.5-tts，默认 mimo_default；接收 SSE 的 PCM16，合并后本地播放。
- 音色设计：mimo-v2.5-tts-voicedesign，填写风格描述。
- 音色复刻：mimo-v2.5-tts-voiceclone，填写授权样本的本地 WAV/MP3 绝对路径（不超过 10 MB）；每次朗读会上传该样本。后两者接收 WAV。
- 内置实现参考 https://github.com/fanyuxuan-star/pot-plugins/tree/88f962e189ab4acc69d266baf1988e0b79ef8006 。不需要安装 JS 插件。
- 测试：先构建发布包和 probe 示例；POT_TEST_GLOSSARY 设为发布包 plugins/glossary 的绝对路径，shortcut_translation_flow 使用 Windows OCR、离线词典和两次短暂英文朗读。sapi_cancel 会发出短暂测试音。

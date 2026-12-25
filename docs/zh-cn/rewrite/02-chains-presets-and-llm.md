**简体中文** · [English](../../en/rewrite/02-chains-presets-and-llm.md)

# 往返翻译 — 链、预设与 LLM 跳

[← 领域概览](OVERVIEW.md) · [文档索引](../README.md)

一次往返就是一串跳。机器翻译改用词、保留句子结构；LLM 跳可以重建句子。链把两者混用，预设是测过并命名的链。

## 链怎么工作

一跳写作 `[engine:]lang`。链是逗号分隔的跳列表，引擎和语言可以任意排列：

```bash
not-a-bot rewrite "<text>" --from en --chain "opencode-cli:zh,google:ja,edge:en"
```

- 跳里没写引擎：由自动 Provider 链处理（最多 `race_width` 个 Provider 并发竞速）。
- 写了引擎：该跳优先用这个引擎（见[优先引擎与回退](#优先引擎与回退)）。
- 结果必须落在原语言。最后一跳不是原语言时，自动补一跳回到原语言。
- `<llm>:fix` 是修复跳，留在当前语言（见[修复跳](#修复跳)）。

会展开成链的快捷参数：

| 参数 | 展开为 |
| --- | --- |
| `--depth 1` | 一次机器翻译经 zh 出去再回来 |
| `--depth 2` | zh、ja、回来 |
| `--depth 3` | zh、ja、fi、回来 |
| `--pivot ja` | 一跳经 ja 出去再回来 |
| `--preset <name>` | 下表里的具名链 |

中文原文用 en 代替 zh：depth 3 为 en、ja、fi，再回到中文。

优先级，先匹配者生效：`--chain`、`--preset`、`--depth`、`--pivot`，最后是配置里的 `rewrite_preset`（默认 `standard`）。

## 预设

| 预设 | 跳（英文原文） | 输出中显示的链 | 典型延迟 |
| --- | --- | --- | --- |
| `light` | 一次往返：LLM 译到 zh，LLM 自由改写回 en，最后一跳修复（`<llm>:fix`）；3 次 LLM 调用 | `["zh","en","fix"]` | 几十秒 |
| `standard` | 两次往返：LLM 译到 zh，LLM 改写回 en，LLM 再译到 zh，LLM 再改写回 en，最后一跳修复；5 次 LLM 调用，成本约为 `light` 的 1.7 倍 | `["zh","en","zh","en","fix"]` | 比 `light` 长 |
| `strong` | 把 `standard` 的链在打分器下跑 best-of-5，保留通过[语义检查](#语义检查)的运行里得分最低的一次；25 次 LLM 调用，外加 1 到 2 次核对，成本约为 `light` 的 8.5 倍 | `["zh","en","zh","en","fix"]`（选中的那次运行） | 数分钟 |

每个 LLM 跳都"像人一样翻译并改写"。所有译回跳都拿不到原文，只有修复跳能看到。译回跳可以在段内调整句子顺序（0.4.0 之前它保持论证顺序）。没有任何预设使用机器翻译。

中文原文的出去语言是 en。`light` 是成本最低的预设，`standard` 是默认预设。

`strong` 最好配打分器（`--scorer` 或配置项 `rewrite_scorer`）。没有打分器时，英文文本由内置排序挑选，其他语言会在运行任何一跳之前返回 `INVALID_INPUT`。请求没有设置 `bestOf` 时 `strong` 用 5；显式的 `--best-of` 会覆盖它。挑选规则同[多次取优](#检测器打分多次取优与目标分)：先看没有严重语义错误的，再看没丢事实的，最后看分数最低的。仓库附带了配套打分器：

```bash
not-a-bot rewrite --from en --preset strong --scorer benches/detector/scorer-e5raid.sh < draft.md
```

`benches/detector/scorer-e5raid.sh` 和 `scorer-e5raid.cmd` 从 stdin 读文本，通过 `benches/detector/holdout.py --model e5raid --stdin`，用 e5-small RAID 检测器 `MayZhou/e5-small-lora-ai-generated-detector` 打分，与 desklib 的 `scorer.sh` 共用同一个 venv。`scorer-mean.sh` 和 `scorer-mean.cmd` 取几个检测器的平均分，默认是 e5raid、SuperAnnotate、fakespot 和 desklib，用 `NAB_DETECTORS="e5raid,fakespot"` 可以换。只用一个检测器挑出的结果，在它自己那里分数最好看，换别的检测器未必，所以内存够就用平均分。想要分数最低，给它[两个模型](#多个模型)。

每个预设都以一跳 LLM 最小语义修复（`<llm>:fix`）收尾。它能看到原文，只返回小的 JSON 片段编辑，恢复前面各跳丢失或改变的含义：缺失或被改动的名字、数字、日期、金额、ID 和代码片段；被翻转的否定；被改动的限定词或确定程度；被改动的行为主体、原因或顺序；被丢掉或凭空添加的论断。它会对照原文逐段检查有没有丢掉的论断。它还会收到事实检查列出的缺失 token。事实类编辑一律应用，其他编辑共用一份回填额度。它不会恢复被有意删掉的感受、承诺或客套句，也不会把措辞或结构往原文方向改回去。跳与跳之间也可以插入修复，例如 `--chain "google:zh,opencode-cli:fix,opencode-cli:en,opencode-cli:fix"`。

三个预设都需要 LLM 引擎（`rewrite_llm`，默认 `opencode-cli`，可选 `claude-cli`）：`rewrite_llm` 不是 LLM 引擎时返回 `INVALID_INPUT`。人性化跳会删掉只表达感受、承诺或客套的句子。

从 0.4.0 之前升级：旧的 `light`（Google 机器翻译译出、一跳修复、一次 LLM 改写译回、最后一跳修复）已移除，没有别名。新的 `light` 是旧 `standard` 的链，新的 `standard` 是两次往返的链。

目标是在较弱的检测器上降低得分，同时事实正确、文字自然。在 6 篇未参与调参的文本上，`strong` 配两个模型把留出检测器 desklib 的均分从 0.90 降到 0.43（[数据](#多个模型)），但不对任何文本或检测器作保证。输出过不了 GPTZero：送检的 8 篇 `light` 改写（原文是 AI 草稿）全部是 100% AI（[benches/external-sites](../../../benches/external-sites/README.md)）。`--depth 1-3` 和 `--chain` 可以手动搭出其他链；只用机器翻译的 depth 路径没有修复跳，除非链里加上 `<llm>:fix`。其他预设名会返回 `INVALID_INPUT`，并列出 `light, standard, strong`。

0.4.0 之前的真实二进制实测（30 段英文 x 2 次采样、desklib 检测器、原文 0.999，`benches/prompt-lab`）：“LLM 译出，LLM 自由译回，修复”这条链（0.4.0 之前叫 `standard`，现在是 `light`）平均 `p_ai` 0.364，30 段中平均 0.5 段丢事实片段，98% 的文本没有严重语义错误；“Google 译出，修复，LLM 译回，修复”（0.4.0 之前的 `light`，已移除）为 0.489、0、97%。机器翻译只换词、保留句子结构，所以纯机器翻译的链即使加上修复，得分也接近原文；得分下降来自 LLM 改写跳。在那次测试中，成本高于“LLM 译出、LLM 译回、修复”这条链的链没有一条得分更低；下面的 0.4.0 表格会再测一次。

0.4.0 的实测，平均 P(AI) 来自 `desklib/ai-text-detector-v1.01`（越低越像人写的）。corpus30 是 `benches/prompt-lab` 的 30 篇文本，hb40 是 40 篇 AI 写的职场文本，aeslc30 是 30 封人写的 Enron 邮件。范围来自多次重复运行。`strong` 用 e5raid 打分器择优，所以对它来说 desklib 是留出（held-out）检测器。

| 预设 | corpus30 | hb40 | aeslc30 | 相对成本 |
| --- | --- | --- | --- | --- |
| `light` | ~0.54 | ~0.88 | ~0.24 | 1x |
| `standard` | 0.48-0.54 | 0.86-0.89 | 0.18-0.24 | ~1.7x |
| `strong` | 0.37-0.41 | 0.80-0.86 | 0.15-0.17 | ~8.5x |

`standard` 与 `light` 在每组数据上都落在重复运行的波动范围内。`strong` 在三组上都更低，corpus30 差距最大，hb40 差距较小。

默认值写在 `config.toml`：

```toml
rewrite_preset = "standard"  # light, standard, strong；默认：standard
rewrite_llm = "claude-cli"   # 默认：opencode-cli
rewrite_scorer = "benches/detector/scorer-mean.sh"  # 给 strong 挑选最好的一次
```

环境变量：`NOT_A_BOT_REWRITE_PRESET`、`NOT_A_BOT_REWRITE_LLM`。

### 短而直白

译回原语言的跳要求大幅压短、用日常大白话：问候、铺垫、收尾、重复和读者推得出的内容都删；数字、人名、日期、金额、截止时间、条件、限制、否定和必做动作都留。修复跳知道文本是有意压短的，只补回读者推不出的内容。多次取优时，得分相差 0.01 以内算打平，取更短的。英文结果最后再过一遍 [`plain` 规则](../cli/01-commands.md#plain)。

## LLM Provider 与额度

两个 Provider 调用本机的 agent CLI，不需要 API key，用的是你已经在付费的订阅：

| Provider | 执行 | 额度 | 默认模型 |
| --- | --- | --- | --- |
| `claude-cli` | `claude -p` | 你的 Claude 订阅 | haiku |
| `opencode-cli` | `opencode run` | 你的 OpenCode 额度 | `opencode-go/deepseek-v4.1-flash` |

```toml
[provider.claude-cli]
model = "haiku"
bin = "claude"

[provider.opencode-cli]
model = "opencode-go/deepseek-v4.1-flash"
bin = "opencode"
```

它们比网页端点慢（每跳几秒），每跳会花一点额度。`auto` 从不选它们：只有被点名时才运行，即出现在链的某一跳、预设或 `--provider` 里。

### 多个模型

`models` 用一个列表代替 `model`。`--best-of` 和 `strong` 的多次运行轮流使用：第 1 次的所有跳都用第一个模型，第 2 次用第二个，依此类推。其他场合用第一个。某次调用失败时（例如被限速或额度用完），换列表里的下一个模型，结果里会写明：`opencode-cli: <model> failed (RATE_LIMITED), served by <other>`。

```toml
[provider.opencode-cli]
models = ["opencode-go/deepseek-v4.1-flash", "<provider/another-model>"]
```

选对模型比混用更重要。如果某个模型的得分明显更低，就把它放在第一个，再列一个备用，第一个被限速时改写仍能继续。OpenCode 或 Claude Code 能调用的模型都可以，例如：

```toml
[provider.opencode-cli]
models = ["<provider>/agnes-3.0-flash", "opencode-go/deepseek-v4.1-flash"]
```

`opencode run` 每次调用都会带上编程用的提示词和全部工具。改写文字用不到这些，有些免费模型还会拒绝带工具的请求。在 `opencode.json` 里加一个没有工具的 agent，再在 `[provider.opencode-cli]` 下写 `agent = "plain-text"`。在我们的环境里，一次调用的输入从约 22,000 token 降到 6,600。

```json
{
  "agent": {
    "plain-text": {
      "mode": "primary",
      "prompt": "You write and edit text. Output only the text asked for.",
      "permission": { "*": "deny" }
    }
  }
}
```

本地实测的平均 P(AI)。`standard` 各行是五次运行的平均；5 选 1 各行由三个检测器挑选、第四个评分：

| 30 篇未参与调参的短文 | e5raid | SuperAnnotate | fakespot | desklib |
| --- | --- | --- | --- | --- |
| 原文 | 0.799 | 0.499 | 0.344 | 0.718 |
| `standard`，DeepSeek V4.1 Flash | 0.642 | 0.127 | 0.073 | 0.324 |
| `standard`，Agnes 3.0 Flash | **0.515** | **0.050** | **0.015** | **0.196** |
| 5 选 1，DeepSeek | 0.631 | 0.111 | 0.078 | 0.278 |
| 5 选 1，3 次 DeepSeek 加 2 次 Agnes | 0.534 | 0.095 | 0.027 | 0.182 |
| 5 选 1，Agnes | **0.492** | **0.036** | **0.013** | **0.134** |

好模型要靠实测找出来：另外九个模型各在最多 12 篇文本上试过，小模型和老模型的得分比 DeepSeek 还高。Agnes 能保住事实，语气很随意，偶尔会自己添一个小细节，所以要对照原文读一遍结果。

更早的一次测试只有 6 篇文本，用的是不同家族、水平相近的模型，混用有收益。下表是 3 次 DeepSeek V4 Flash 加 2 次 gpt-oss-120b 与 5 次 DeepSeek 的对比，由 e5raid 挑选，6 篇文本的平均 P(AI)：

| 检测器 | 未参与调参，一个模型 | 两个模型 | 调参文本，一个模型 | 两个模型 |
| --- | --- | --- | --- | --- |
| desklib（留出） | 0.529 | 0.429 | 0.521 | 0.517 |
| SuperAnnotate（留出） | 0.411 | 0.305 | 0.521 | 0.372 |
| fakespot（留出） | 0.033 | 0.103 | 0.080 | 0.020 |
| e5raid（负责挑选） | 0.826 | 0.737 | 0.881 | 0.843 |

gpt-oss-120b 的草稿得分更低，也更常改坏意思：语义检查在它的 48 次运行里否决了 16 次，DeepSeek 的 57 次里否决 2 次。它的措辞也更粗糙。多跑几次还能再降一点：各 4 次（`--best-of 8`，40 次调用）在未参与调参的文本上，desklib 为 0.374，SuperAnnotate 为 0.269。

## LLM 跳收到什么

- 这一跳的指令：翻译，并像人一样改写。
- 原文：只有 `fix` 跳会收到。预设的返回跳拿不到原文，自由改写，并且可以在段内调整句子顺序；最后的修复跳会对照原文逐段检查有没有丢掉的论断。
- 后面的 LLM 跳还会收到上一个 LLM 跳的结果作为历史。
- 受保护片段原样传入。LLM 跳不使用占位符：提示词里列出要保留的片段，翻译完由 not-a-bot 检查输出。片段丢了会加一条 `preserve: <provider> dropped <span>` 警告。机器翻译跳仍然用占位符遮蔽。

直接引语不用加参数就受保护。五个词以上（中文十个字以上）的引语，或更短但以句末标点收尾、旁边有“说”一类动词的引语，会作为受保护片段传过每一跳；某一跳改了它，最后会放回原话。改写后完全不再引用时，`warnings` 里有 `quote check: no longer quoted verbatim: "..."`。带引号的单词和短术语可以改。

说明谁做了什么的感谢句算论断：“感谢”可以删，人和他做的事要留下。“我们致力于 X”不能变成“我们保证 X”。

不用自己写正则，直接用具名模式：`--preserve @code`（行内和围栏代码）和 `--preserve @url`。在 Windows 上，npm 的 `.cmd` 外壳经 cmd.exe 运行；Python 或 Node 不经 shell 启动 not-a-bot 时，cmd.exe 会吞掉 `` `[^`]*` `` 这类正则里的 `^`。具名模式避开这个问题。

## 修复跳

`<llm>:fix`（如 `opencode-cli:fix`，或每个预设的最后一跳）让文本留在当前语言，只请 LLM 返回一个 JSON 小编辑列表，而不是一份新文本。它对照原文修复语义：名字、地点、产品、数字、日期、金额、币种、ID、版本、路径、代码片段、否定、限定词和确定程度、行为主体、原因和顺序，以及被丢掉或凭空添加的论断；会拿到事实检查列出的缺失片段；从不恢复被人性化跳删掉的、只表达感受、承诺或客套的句子，其中的事实并入最近保留的句子：

```json
[{"from": "Aloha's team", "to": "Aroha's team", "why": "name respelled"}]
```

not-a-bot 只应用精确且很小的编辑：

- `from` 必须在当前文本里恰好出现一次，不能为空，长度至多取 40 个字符与文本 25% 中较大者。
- `to` 至多是 `from` 长度的三倍再加 80 个字符。
- 补回丢失事实（名字、数字或其他被检查列出的片段）的编辑一律应用，不占预算。
- 其余编辑（`kind: meaning`）共用一份预算：与原文的实词重合度，相对做完事实编辑后的文本，至多升高 0.10。许多小编辑加起来也无法把原文抄回来。

每一跳会报告每条编辑的结果：

```json
"edits": [
  {"from": "Aloha's team", "to": "Aroha's team", "why": "name respelled", "kind": "fact", "applied": true},
  {"from": "…", "to": "…", "why": "…", "kind": "meaning", "applied": false, "reason": "copies the original back"}
]
```

跳过的原因包括 `from not found`、`from not unique`、`no change`、`to too long for from` 和 `copies the original back`。

在下面的语料上，修复跳减少了没有它的同一条链的事实丢失，并保留了大部分改写。

## 事实检查

每次往返，不论哪种链，都会拿结果与原文比对，并把缺失的片段列在 `missingFacts`：

- 代码片段、URL、路径、工单 ID、@提及和数字：总是检查。数字按数位比较，`18,900` 与 `18900` 相同，`4:50pm` 与 `4:50 PM` 相同。`SAVE15` 这样的代码不能证明单独的“15%”还在。
- 大写开头的人名：仅在两段文本都是拉丁字母时检查，按整词匹配，所以 `Tomi` 不能证明 `Tom` 还在。句中人名区分大小写；句首人名按不区分大小写检查，但若它是常见句首词，或在原文别处以小写出现，则不检查，所以与这类词同形的人名可能漏检。

列表非空时还会加一条 `fact check: missing <list>` 警告。事实检查只报告，不修复。读完后再用修复跳重跑，或手动补回。

## 优先引擎与回退

链里点名的机器翻译引擎是"优先"，不是"钉死"。遇到可重试错误（`RATE_LIMITED`、`TIMEOUT`、`NETWORK_ERROR`、`QUOTA_EXHAUSTED`），这一跳会改用自动链里的另一个引擎，并避开相邻两跳用过的引擎，同时加一条警告：

```
hop 2: edge failed (RATE_LIMITED), served by google
```

LLM 跳从不回退：换一个模型会改变结果，所以失败时直接返回错误。

## 检测器打分、多次取优与目标分

LLM 跳每次输出都不一样，所以再跑一次可能读起来不同。配上打分器后，not-a-bot 按检测器分数在多次运行之间挑选，但有一条硬规则：意思没变、事实齐全的运行永远胜过做不到的运行，分数再低也不行。它用来做 benchmark 和调 preset；本地检测器每次调用都要加载模型，放在实时请求里太慢太重。

```bash
not-a-bot rewrite "<text>" --from en --preset standard --best-of 3 --scorer "python score.py" --format json
not-a-bot rewrite "<text>" --from en --preset strong --scorer benches/detector/scorer-e5raid.sh --format json
not-a-bot rewrite "<text>" --from en --target-score 0.4 --scorer "python score.py" --format json
```

- `--scorer "<command>"`（配置项 `rewrite_scorer`）：not-a-bot 把每个结果写进该命令的 stdin，从 stdout 最后一个非空行读一个 0 到 1 的分数（越高越像 AI）。命令按词切分（引号成组，反斜杠保持原样），不经过 shell；`PATH` 上的程序按 CLI provider 的同一套规则解析，包括 `.cmd` 包装脚本。每次调用的时限是 `--timeout-ms`，但不少于 120 秒，因为本地检测器每次调用都要加载模型。
- 多次运行时，命令还会收到环境变量 `NOT_A_BOT_SCORER_BATCH`：一个 JSON Lines 文件的路径（每行 `{"text": ...}`），用完即删。读它的打分器先输出 `not-a-bot-batch <数量>`，再每行一个分数，全程只加载一次模型；仓库自带的打分器都支持。不认识它的打分器照旧给 stdin 里的第一篇打分，其余各篇再逐次调用。
- `--best-of` 的多次运行同时跑 `rewrite_parallel` 个（配置项，默认 5，每个占一个 CLI 进程）。挑选按运行编号，与谁先跑完无关。
- 打分器失败、超时，或输出的不是 [0, 1] 内的数字时，加一条 `scorer: run <n> (<preset>) unscored: <reason>` 警告，这次运行记为未打分。所有运行都没有分数时，结果与不配打分器相同。
- `--best-of N`（1-10，默认 1；`strong` 预设默认 5）把规划好的链独立跑 N 次。挑选顺序：先看通过[语义检查](#语义检查)的，再看没有丢事实的（都丢了就看丢得最少的），最后看分数最低的，未打分的排在已打分的后面。多次运行轮流用[多个模型](#多个模型)，可挑的余地更大。
- 没有打分器时，英文文本由内置排序在多次运行之间挑选，`scorer` 为 `"built-in"`。它数的是照抄原文的词句、句号、括号和几类常用词。这个数字只能给同一篇文本的几次运行排名，不是概率。其他语言跑多次必须配打分器，否则返回 `INVALID_INPUT`。
- `--target-score X`（0-1，需要打分器）：先跑请求的链（带上 `--best-of`），再依次跑 `rewrite_ladder`（默认 `["light", "standard"]`）里还没试过的预设。只要目前最好的运行分数不高于 X 就停下；全部试完仍未达到，就返回总体最好的运行，并加一条 `target score not met` 警告。

响应新增 `score`（选中运行的分数，没有可用打分器时为 `null`）、`scorer`（程序名，不含参数），运行多于一次时还有 `candidates`：每次运行一条 `{presetOrChain, score, missingFacts, rejected}`，其中 `missingFacts` 是个数，`rejected` 见下文。只返回选中运行的文本和各跳。

```toml
rewrite_scorer = "python score.py"
rewrite_ladder = ["light", "standard"]
```

分数只是某一个检测器对某一段文本的测量结果。汇报时注明检测器名称；换一个检测器结论可能不同，分数低也不代表文本无法被检测出来。

### 语义检查

`--best-of` 或 `--target-score` 有多次运行可挑时，由该次运行最后一个 LLM 跳所用的 LLM，拿最优的一次与原文核对，列出矛盾、丢掉的条件和凭空添加的论断。有严重问题就否决这一次，再核对下一个最优的，直到有一次通过。它指出的问题必须引用文本里确实有的词句，其余忽略。每核对一次是一次 LLM 调用，用两个模型时平均每篇 1.4 次。

- 候选的 `rejected`：否决原因；通过时为 `[]`，没核对过时为 `null`。
- `meaning check: run <n> (<preset>) not checked: <reason>`：核对失败；有通过的运行时优先用通过的。
- `meaning check: every run was rejected; returning run <n>, the safest: <reasons>`：使用前请先读一遍。
- 没有 LLM 跳的链不做这项检查。

核对结果是 LLM 的判断，可能漏掉错误，也可能误伤没问题的运行。内容重要时，请自己对照原文再读一遍。

## 怎么选

| 场景 | 选择 |
| --- | --- |
| 把 AI 味的文字改得像人写的 | `--preset standard`（默认） |
| 成本最低，3 次 LLM 调用 | `--preset light` |
| 检测器得分最低，且能运行打分器 | `--preset strong --scorer benches/detector/scorer-e5raid.sh`（best-of-5；`models` 里写两个模型） |
| 只用机器翻译，不用 LLM | `--depth 1-3`；得分接近原文，事实丢失随深度上升 |
| 带代码或 URL 的文本 | 任何预设都加 `--preserve @code --preserve @url` |
| 合同、法律、读者要核对的数字 | 不要往返 |

每次运行后读 `missingFacts` 和 `warnings`，并如实报告。

## 导航

- ← [往返翻译概览](OVERVIEW.md)
- → [选择中转语言和跳数](01-pivot-choice.md)
- ↑ [文档索引](../README.md)

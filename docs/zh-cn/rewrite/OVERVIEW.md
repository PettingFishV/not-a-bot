**简体中文** · [English](../../en/rewrite/OVERVIEW.md)

# 往返翻译 — 概览

[← 文档索引](../README.md)

`rewrite` 把文本经一跳或多跳翻译出去，再翻回原语言：

```
原文 ──▶ 第 1 跳 ──▶ 第 2 跳 ──▶ … ──▶ 原语言
```

起作用的是翻回来这一步。翻译到语法结构不同的语言后，原文的措辞无法照搬，翻回来必然是新句子。机器翻译跳的改写是副产品；LLM 跳的改写就是指令：每一跳都按"像人一样翻译并改写"来做。结果读起来更不像生成的文本，人名、数字和代码会拿原文逐项核对。

## 各类跳的作用

| 跳 | 改变 | 保留 | 成本 |
| --- | --- | --- | --- |
| 机器翻译（`--depth`，或自定义链里点名的引擎；没有任何预设使用它） | 用词 | 句子结构，"not just X, it's Y" 之类句式会留下 | 免费 |
| LLM（`light`、`standard`、`strong` 的往返跳） | 用词和句子结构，去掉结构性的 AI 腔 | 事实，由事实检查核对 | 用你自己的 Claude 或 OpenCode 订阅，每跳几秒 |
| 修复（`<llm>:fix`，每个预设的最后一跳） | 少量精确编辑，补回丢掉的含义（名字、数字、日期、ID、代码、否定、确定程度、行为主体、原因、被丢掉或凭空添加的论断）；不恢复被删的感受和承诺句 | 改写结果 | 多一次 LLM 调用 |

实测 10 段文本、各跑一次：两跳机器翻译链还剩 5 段带 AI 腔句式、丢了 5 个事实；“LLM 出去、LLM 自由回来”这条链（0.4.0 之前叫 `standard`，现在是 `light`）剩 0 段、丢 0 个事实。完整表格见 [01-pivot-choice.md](01-pivot-choice.md#选择跳数)。

目标是在较弱的检测器上降低得分，同时事实正确、文字自然。在 6 篇未参与调参的文本上，`strong` 配两个模型，把不参与挑选的检测器 desklib 的均分从 0.90 降到 0.43（[数据](02-chains-presets-and-llm.md#多个模型)），但不对任何文本或检测器作保证。输出过不了 GPTZero：送检的 8 篇 `light` 改写（原文是 AI 草稿）全部是 100% AI（[benches/external-sites](../../../benches/external-sites/README.md)）。

## 与翻译的先后

`rewrite` 返回的是起始语言的文本，目标语言不同时要先翻译：

```bash
not-a-bot translate "<text>" -t zh --format json          # 先译成中文
not-a-bot rewrite "<中文文本>" --from zh --format json   # 再对中文做人性化改写
```

## 不适合

往返会改写，任何需要精确的地方都可能漂移：

| 内容 | 是否适用 |
| --- | --- |
| 营销文案、公告、博客正文 | 适合 |
| 带少量人名和数字的正文 | 适合，并检查 `missingFacts` |
| 合同、法律、政策 | 不适合 |
| API 文档、配置示例、报错文本 | 不适合 |
| 读者会逐项核对的数字、日期、人名、版本号 | 不适合 |
| 代码、标识符、路径 | 永远不适合，用 `--preserve @code` 保护 |

事实检查列出结果里丢了什么，但它不能让读者要核对的文本变得可以往返。响应里的 `hops` 带每一跳的输出，可以核对中间结果。

## 接口

```bash
not-a-bot rewrite "In today's fast-paced landscape, …" --from en --format json
not-a-bot rewrite "…" --from en --preset standard              # 两次 LLM 往返，再做语义修复（5 次 LLM 调用；需要 claude-cli 或 opencode-cli）
not-a-bot rewrite "…" --from en --preset light         # 一次 LLM 往返，再做语义修复（3 次 LLM 调用）：成本最低
not-a-bot rewrite "…" --from en --preset strong --scorer benches/detector/scorer-e5raid.sh   # standard 的链，打分器择优 best-of-5
not-a-bot rewrite "…" --from en --depth 3                 # zh -> ja -> fi -> en，只用机器翻译
not-a-bot rewrite "…" --from en --chain "opencode-cli:zh,edge:en,opencode-cli:fix"
not-a-bot rewrite --from en --pivot ja < draft.md         # 别名：not-a-bot polish
not-a-bot rewrite "Run \`make test\`" --from en --preset standard --preserve @code
```

选跳规则，先匹配者生效：`--chain`、`--preset`、`--depth`、`--pivot`，最后是配置里的 `rewrite_preset`（默认 `standard`）。

| 参数 | 含义 |
| --- | --- |
| `--chain "<[engine:]lang,...>"` | 显式指定每一跳；末尾没回到原语言时自动补一跳 |
| `--preset <name>` | `light`、`standard`、`strong`（`strong` 需要 `--scorer`） |
| `--depth 1-3` | 只用机器翻译，依次经过 zh、ja、fi（中文原文为 en、ja、fi） |
| `--pivot <lang>` | 单个中转语言，或 `auto` |
| `--preserve <pattern>` | 正则，或具名模式 `@code`、`@url` |

链、预设、LLM Provider、修复跳和事实检查见 [02-chains-presets-and-llm.md](02-chains-presets-and-llm.md)。

```json
{
  "text": "…",
  "detectedSource": "en",
  "chain": ["zh", "en"],
  "hops": [
    {"from": "en", "to": "zh", "provider": "opencode-cli", "text": "……", "latencyMs": 11027},
    {"from": "zh", "to": "en", "provider": "opencode-cli", "text": "…", "latencyMs": 20508}
  ],
  "provider": "opencode-cli",
  "missingFacts": [],
  "latencyMs": 31544,
  "requestId": "…",
  "chars": 297
}
```

| 字段 | 含义 |
| --- | --- |
| `text` | 最终结果，已回到原语言 |
| `detectedSource` | 第一跳检测到的语言 |
| `chain` | 依次经过的语言（不含源语言）；修复跳记为 `fix` |
| `hops` | 每一跳的 `from`、`to`、`provider`、输出 `text`、`latencyMs`；修复跳多一个 `edits` |
| `hops[].edits` | 每条编辑的 `from`、`to`、`why`、`kind`（`fact` 或 `meaning`）、`applied`，被跳过时有 `reason` |
| `provider` | 完成最后一跳的 Provider |
| `missingFacts` | 输出中缺失的原文事实（人名、数字、ID、URL、代码） |
| `warnings` | 非空时出现：`fact check:`、`preserve:` 和引擎回退提示 |
| `latencyMs`、`requestId`、`chars` | 总耗时、关联 id、输入长度 |

`not-a-bot polish` 是 `rewrite` 的别名。

## 中转语言怎么选

`pivot: "auto"` 对非中文用中文、对中文用英文，是所有预设的出去语言。依据与例外见 [01-pivot-choice.md](01-pivot-choice.md)。

单次覆盖用 `--pivot` / `"pivot"`，全局默认用 `config.toml` 的 `rewrite_pivot`。

## 成本

一次往返的 Provider 调用数等于跳数：`light` 是三次，`standard` 五次，`strong` 25 次再加每次语义核对一次（中文输入在 auto 下偶尔更多，见 [01-pivot-choice.md](01-pivot-choice.md#auto-中转的重试逻辑)）。延迟约等于各跳之和，不是最大值。LLM 跳每跳几秒，并消耗订阅额度。

## 导航

- ← [文档索引](../README.md)
- → [选择中转语言和跳数](01-pivot-choice.md)
- → [链、预设与 LLM 跳](02-chains-presets-and-llm.md)

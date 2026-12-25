<div align="center">

<img src="./repo-assets/logo.svg" width="96" alt="not-a-bot logo">

# not-a-bot

**降低草稿在较弱 AI 检测器上的得分，同时事实正确、文字自然。**

[快速开始](#快速开始) · [实测结果](#实测结果) · [Agent skill](#安装) · [文档](./docs/README.md) · [English](./README.md) | 简体中文

[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg?style=flat)](#许可)
[![npm](https://img.shields.io/npm/v/not-a-bot-cli.svg?style=flat)](https://www.npmjs.com/package/not-a-bot-cli)
[![CI](https://img.shields.io/github/actions/workflow/status/PettingFishV/not-a-bot/ci.yml?branch=main&style=flat&label=CI)](https://github.com/PettingFishV/not-a-bot/actions/workflows/ci.yml)
[![Stars](https://img.shields.io/github/stars/PettingFishV/not-a-bot.svg?style=flat)](https://github.com/PettingFishV/not-a-bot/stargazers)

</div>

not-a-bot 把 AI 辅助写出的文字改到读起来像同一个人写的，再核对每个人名、数字和路径是否还在。它用你自己的 Claude Code 或 OpenCode 订阅，不需要 API Key，也没有额外账单。离线 lint 和 agent skill 负责在读者发现之前把 AI 味挑出来。

> **能做到什么。** 在 6 篇没参与调参的文本上，`strong` 配两个模型，把两个不参与挑选的开源检测器的均分从 0.90 降到 0.43（desklib）、从 0.60 降到 0.31（SuperAnnotate）。单篇在 desklib 上仍从 0.09 到 0.75 不等，所以不对任何文本或检测器作保证。输出过不了 GPTZero：我们送检的 AI 草稿改写，`light` 的 8 篇和 skill 的 8 篇全部是 100% AI，其他模型和网站改写的 25 篇也一样（[数据](./benches/external-sites/README.md)）。

## 改写前后

一段典型的 AI 味营销文案（`nab lint`：3 处命中）：

```text
CropSense Pro is the smart irrigation platform built for Waikato growers who want to do more with every drop. In the 2025-26 growing season, farms using CropSense Pro reduced water use by 27% while maintaining consistent yields, and the dashboard integrates seamlessly with the tools you already use. Our goal is to empower growers to unlock their full potential.
```

```bash
nab rewrite --from en --format json --quiet --preserve @code < draft.txt
```

```json
{
  "text": "CropSense Pro is a smart irrigation platform made for Waikato growers who want more out of every drop. In the 2025-26 growing season, farms using it cut their water use by 27% and held yields steady. The dashboard plugs straight into the tools you already use.",
  "chain": ["zh", "en", "fix"],
  "missingFacts": [],
  "provider": "opencode-cli",
  "latencyMs": 38844
}
```

三个套话词没了，结尾那句对读者没有用的表态也删掉了。CropSense Pro、Waikato、2025-26 和 27% 都还在，结果再跑 `nab lint` 是 0 处命中。

<table>
<tr>
<td align="center" width="25%"><a href="#从-030-到-040"><b>0.985 → 0.39</b><br/><sub>单个开源检测器（desklib）的平均得分，30 篇文本，<code>strong</code> 对比 0.3.0</sub></a></td>
<td align="center" width="25%"><a href="#实测结果"><b>98%</b><br/><sub>的文本没有严重语义错误</sub></a></td>
<td align="center" width="25%"><a href="#lint离线且结果确定"><b>0</b><br/><sub><code>nab lint</code> 的网络请求数</sub></a></td>
<td align="center" width="25%"><a href="#安装"><b>1</b><br/><sub>个二进制，无运行时依赖</sub></a></td>
</tr>
</table>

## 安装

```bash
npm install -g not-a-bot-cli
```

装完 PATH 上有 `not-a-bot` 和 `nab`，两者是同一个二进制。不用 npm 的话：`cargo install --git https://github.com/PettingFishV/not-a-bot`（Rust 1.89 以上），或者到 [GitHub Releases](https://github.com/PettingFishV/not-a-bot/releases/latest) 下载预编译二进制。`nab rewrite` 默认调用 `opencode run`；设置 `NOT_A_BOT_REWRITE_LLM=claude-cli` 就改用 `claude -p`。两个 CLI 之一需要已安装并登录。

agent skill 把写作方法教给你的编程 agent，让它起草的文字少改几轮：

```text
# Claude Code（plugin marketplace）
/plugin marketplace add PettingFishV/not-a-bot
/plugin install not-a-bot@not-a-bot
```

```bash
# Claude Code、Codex、Cursor、Gemini CLI、OpenCode 等能读 skill 的 agent
npx skills add PettingFishV/not-a-bot

# 或者自己复制目录
mkdir -p ~/.claude/skills/not-a-bot && cp -r integrations/skill/not-a-bot/. ~/.claude/skills/not-a-bot/
```

各 agent 的具体路径见 [integrations/README.md](./integrations/README.md)。

## 快速开始

```bash
# 改写草稿（默认预设 standard）
nab rewrite --from en --preserve @code < draft.md

# 成本最低：一次往返（3 次 LLM 调用）
nab rewrite --from en --preset light < draft.md

# 检测器得分最低：standard 跑 5 次，由打分器择优（必须提供打分器）
nab rewrite --from en --preset strong --scorer benches/detector/scorer-e5raid.sh < draft.md

# 拿改写结果对照原文检查；有 AI 味、丢事实或改了引语就以退出码 1 结束
nab lint rewrite.md --source draft.md --strict

# 翻译，不需要 Key
nab translate "Deploy failed" -t ja
```

想让提交或 CI 卡住 AI 味：

```bash
# .git/hooks/pre-commit
for f in $(git diff --cached --name-only -- '*.md'); do nab lint "$f" --strict || exit 1; done
```

```yaml
# GitHub Actions 步骤
- run: npm install -g not-a-bot-cli && nab lint README.md --strict
```

| 预设 | 执行内容 | 适用场景 |
| --- | --- | --- |
| `light` | 一次往返：LLM 译出到另一种语言，LLM 自由改写译回，最后一跳最小语义修复。3 次 LLM 调用 | 短文本或低风险文本，成本最低 |
| `standard`（默认） | 两次往返：LLM 译出、LLM 译回、LLM 译出、LLM 译回，最后一跳修复。5 次 LLM 调用，成本约为 `light` 的 1.7 倍 | 大多数文本 |
| `strong` | 把 `standard` 的链跑 5 次，由 LLM 拿得分最低的一次与原文核对；发现严重语义错误就换下一个再核对。约 25 次 LLM 调用，外加 1 到 2 次核对，成本约为 `light` 的 8.5 倍。必须提供打分器（`--scorer` 或配置 `rewrite_scorer`），否则在运行前就以 `INVALID_INPUT` 失败 | 检测器得分最重要、且能运行打分器的文本 |

三个预设都需要 LLM（`rewrite_llm`，默认 `opencode-cli`，可选 `claude-cli`），共调用数次 LLM，总计几十秒到数分钟。所有译回跳都看不到原文，只有修复跳能看到。没有任何预设使用机器翻译。`--best-of`（1-10）可以覆盖 `strong` 默认的 5 次。

改写模型的影响最大。在 30 篇未参与调参的短文上，用 Agnes 3.0 Flash 跑一次 `standard`，四个检测器的得分都低于 DeepSeek V4.1 Flash 的 5 选 1（[数据和配置](./docs/zh-cn/rewrite/02-chains-presets-and-llm.md#多个模型)）。把最好的模型写在 `models` 的第一个（见[配置](#配置)）；`strong` 的多次运行轮流使用，第一个被限速时由第二个顶上。仓库附带 `benches/detector/scorer-e5raid.sh` 和 `scorer-e5raid.cmd`：基于 e5-small RAID 检测器 `MayZhou/e5-small-lora-ai-generated-detector` 的 stdin 打分器，与 desklib 的 `scorer.sh` 共用同一个 venv。`scorer-tropa.sh` 和 `scorer-tropa.cmd` 改用 tropa-mini（约 1.6 GB）择优；推荐的仍是 e5raid，因为在 6 篇文本的对比里，e5raid 挑出的结果 desklib 均分 0.55，tropa 挑出的是 0.72，事实丢失相同（[详情](./benches/detector/README.md#tropa-mini-as-selector)）。0.4.0 之前的预设定义不同，见[更新日志](./docs/zh-cn/CHANGELOG.md)。

`--preserve @code` 和 `--preserve @url` 让代码片段和链接原样保留。法律文本、API 参考，以及读者会逐行核对的数字，不要做往返改写。

## 原理

译成另一种语言再译回来，句子会被重新组织，所以生成文本的套话不会原样回来。`standard` 做两次往返，每一跳都是 LLM 调用，要求它们像人一样改写。译回跳看不到原文，并且可以在段内调整句子顺序。它们同时删掉只表达感受、表态或客套的句子，AI 味有不少就藏在这些句子里。

```mermaid
flowchart LR
    A[AI 味草稿] --> B[LLM 跳：改写成 zh]
    B --> C[LLM 跳：改写回 en]
    C --> C2[LLM 跳：再次改写成 zh]
    C2 --> C3[LLM 跳：再次改写回 en]
    C3 --> D[修复跳：对照草稿做最小语义修复]
    D --> E{对照草稿核对事实}
    E -->|全部在| F[结果]
    E -->|有 token 丢失| G[列入 missingFacts]
```

`light` 省掉第二次往返。`strong` 把整条链跑五次，保留通过语义检查的运行里得分最低的一次。

每个预设都以修复跳收尾：LLM 能看到原文，只返回小的 JSON 片段编辑，恢复前面各跳丢失或改变的含义（人名、数字、日期、金额、ID、代码片段，被翻转的否定，被改动的限定词或确定程度，被改动的行为主体、原因或顺序，被丢掉或凭空添加的论断）。它会对照原文逐段检查有没有丢掉的论断。事实类编辑一律应用，其他编辑共用一份回填额度。它不会恢复被有意删掉的感受、表态或客套句，也不会把措辞往原文方向改回去。它还会收到事实核对给出的缺失 token 列表。

事实核对会拿人名、数字、版本号、路径、ID 和代码片段与原文比对。最后仍然缺的会出现在 `missingFacts` 里，丢了什么是明确报告的，不会悄悄交付。

### Lint：离线且结果确定

`nab lint` 不联网，也不调用模型。它标出 AI 常用词、套话、刻意的对比句式（"不仅……更是……"、"not just X, it's Y"）、破折号、加粗标签式列表和美式拼写，中文有单独的规则。人也常写的句式标为弱命中，单独一个不会让 `--strict` 失败。加上 `--source` 后，还会列出草稿丢掉、改动或新增的人名、数字、路径、ID 和直接引语。同样的输入永远得到同样的输出，所以适合放进 pre-commit 或 CI。

## 实测结果

`benches/prompt-lab`：30 篇合成的 AI 味英文职场文本（客户邮件、Slack 更新、营销文案、文档、LinkedIn 帖子），用真实二进制跑，每种配置 2 个样本。每条输出由 `desklib/ai-text-detector-v1.01` 打分，分数是 P(AI)，越高越像 AI。事实丢失指 30 篇中至少缺一个精确（区分大小写）事实 token 的文本数。语义由 Claude Sonnet 逐篇判定：没有严重语义错误的文本占比。

| 配置 | 平均 P(AI) | 事实丢失（共 30） | 无严重语义错误 |
| --- | --- | --- | --- |
| 原文 | 0.999 | 无 | 无 |
| `light`（LLM 译出，LLM 自由译回，修复；0.4.0 之前叫 `standard`） | 0.364 | 0.5 | 98% |
| Google 译出，修复，LLM 译回，修复（0.4.0 之前的 `light`，已移除） | 0.489 | 0 | 97% |
| Google 译出，LLM 译回，只做最后一次修复 | 0.515 | 0 | 87% |
| 两跳机器翻译加最后一次修复 | 0.930 | 5.0 | 80% |

机器翻译只换词、保留句子结构，所以纯机器翻译的链即使加上修复，得分也接近原文；得分下降来自 LLM 改写跳。在这次测试中，成本高于“LLM 译出、LLM 译回、修复”这条链的链没有一条得分更低；下面的 0.4.0 预设会再测一次。方法、完整表格和失败的实验见 [benches/prompt-lab](./benches/prompt-lab/README.md)。另有一个 8 篇文本的测试在 [benches/rewrite-depth](./benches/rewrite-depth/README.md)。

### 短消息

0.7.0 对比 0.6.0：30 篇 AI 写的短工作消息，每篇跑一次 `light`，两边用同一个模型。没有按分数挑选，所以 4 个检测器都是留出的。数字是平均 P(AI)，越低越像人写。

| 30 篇，平均 461 字符 | 字符数 | desklib | SuperAnnotate | fakespot | e5raid |
| --- | --- | --- | --- | --- | --- |
| 原文 | 461 | 0.944 | 0.697 | 0.889 | 0.900 |
| 0.6.0，DeepSeek V4.1 Flash | 377 | 0.578 | 0.276 | 0.229 | 0.855 |
| 0.7.0，DeepSeek V4.1 Flash | 320 | **0.392** | **0.167** | **0.069** | **0.804** |
| 0.6.0，Gemini helium | 386 | 0.465 | 0.225 | 0.274 | 0.796 |
| 0.7.0，Gemini helium | 238 | **0.220** | **0.017** | **0.030** | **0.701** |
| 截到相近长度的真人文字（12 段） | - | 0.365 | 0.017 | 0.066 | 0.814 |

降分主要来自压短。Gemini 在 0.7.0 的 30 篇里有 21 篇不到 50 词，很多公开检测器不收这么短的文本，“太短，不打分”不等于判为真人。只看两版都有 50 词以上的文本，分数一样下降（DeepSeek 24 篇：desklib 从 0.575 降到 0.384）。单篇仍有升有降。`strong` 用 DeepSeek V4.1 Flash 加 Gemini helium，只比了其中 3 篇，desklib 从 0.657 降到 0.111。其他模型以及每篇文本和分数见 [benches/detector](./benches/detector/README.md#plain-short-english)。

### `strong` 配两个模型

12 篇 AI 写的职场文本（[benches/external-sites](./benches/external-sites/README.md) 的 `src/*`）：6 篇用来调参，6 篇不参与调参。平均 P(AI)，越低越像人写的，对候选里能抽出的每一组 5 次运行取平均。由 e5raid 挑选，另外三个检测器都是留出的。

| 6 篇未参与调参的文本 | desklib | SuperAnnotate | fakespot | e5raid（负责挑选） |
| --- | --- | --- | --- | --- |
| 原文 | 0.900 | 0.603 | 0.240 | 0.837 |
| 一次 `standard` | 0.652 | 0.435 | 0.055 | 0.825 |
| 0.5.1 的 `strong`，一个模型 | 0.529 | 0.411 | 0.033 | 0.826 |
| `strong`，两个模型加语义检查 | **0.429** | **0.305** | 0.103 | **0.737** |

改写仍是 25 次调用，另加平均约 1.4 次核对。在 6 篇调参文本上，SuperAnnotate 从 0.521 降到 0.372，fakespot 从 0.080 降到 0.020，desklib 基本不变（0.521 和 0.517）。fakespot 在未参与调参的文本上反而升高。把最终 6 篇输出逐一对照原文读过：没有严重错误，约五处小偏差，例如“within 60 seconds”变成“in roughly 60 seconds”；措辞比只用一个模型时粗糙，发出去之前请先读一遍。两个模型是 DeepSeek V4 Flash 和 gpt-oss-120b。方法和没有效果的尝试见 [benches/detector](./benches/detector/README.md#two-models-and-a-meaning-check)。

### 0.4.0 预设

平均 P(AI)，来自 `desklib/ai-text-detector-v1.01`，越低越像人写的。三组数据：corpus30 是 `benches/prompt-lab` 的 30 篇文本，hb40 是 40 篇 AI 写的职场文本，aeslc30 是 30 封人写的 Enron 邮件。范围来自多次重复运行。`strong` 用 e5raid 打分器择优，所以对它来说 desklib 是留出（held-out）检测器。

| 预设 | corpus30 | hb40 | aeslc30 | 相对成本 |
| --- | --- | --- | --- | --- |
| `light` | ~0.54 | ~0.88 | ~0.24 | 1x |
| `standard` | 0.48-0.54 | 0.86-0.89 | 0.18-0.24 | ~1.7x |
| `strong` | 0.37-0.41 | 0.80-0.86 | 0.15-0.17 | ~8.5x |

`standard` 与 `light` 在每组数据上都落在重复运行的波动范围内。`strong` 在三组上都更低，corpus30 差距最大，hb40 差距较小。

### 从 0.3.0 到 0.4.0

0.3.0 到 0.4.0 之间，在这三组数据上跑了约 60 个候选，每个只改一处，都和同一天的基线、一个留出检测器以及语义核对比过。降了分又没有新增语义错误的，作为 0.3.1 到 0.3.9 和 0.4.0 的预设发布。下表是多次重复运行的均值（每行 2 到 4 次）：

| 版本 | desklib corpus30 | desklib hb40 | desklib aeslc30 | 留出 corpus30 | 留出 hb40 | 留出 aeslc30 |
| --- | --- | --- | --- | --- | --- | --- |
| 0.3.0 `standard` | 0.985 | 0.998 | 0.319 | - | - | - |
| 0.3.8 `standard` | - | 0.88 | - | 0.573 | 0.681 | 0.127 |
| 0.3.9 `standard`（现在的 `light`） | 0.536 | 0.882 | 0.241 | - | - | - |
| 0.4.0 `standard` | **0.509** | **0.877** | **0.208** | **0.504** | **0.672** | **0.064** |
| 0.4.0 `strong` | **0.387** | **0.831** | **0.160** | **0.467** | **0.651** | **0.054** |

在 desklib 上和 0.3.0 比，`standard` 的 corpus30 降 48%，aeslc30 降 35%，hb40 降 12%；`strong` 分别降 61%、50%、17%。留出检测器（`SuperAnnotate/ai-detector`，从不参与挑选输出）上 `standard` 同方向下降，说明它的改进不是针对 desklib 调出来的。两档在每组数据上丢失的核心事实（客套句之外）都是 0。

0.3.0 的分数接近未改写的原文，因为它的 drift guard 只要觉得少了一个大写词，就把整段原文放回去。0.3.x 的进步大多来自收窄这个 guard：句首动词和位置性大写不再算作丢失的名字，只放回漂移的那组句子。0.4.0 加了第二轮往返、段内换序，以及 fix 跳里逐段核对漏掉的论点。

这些数据没有说明的事：

- 这些都是开源检测器。检测器之间会有分歧，版本之间也会变，在这里低于 0.5 说明不了别的检测器：desklib 得分低的改写，在 GPTZero 上仍是 100% AI（[数据](./benches/external-sites/README.md)）。
- 语料是合成的，只有英文。LLM 跳会缩短文本，因为它们删掉了客套和表态。
- 延迟取决于你的模型和套餐。`light` 调用 3 次 LLM，`standard` 5 次，`strong` 约 27 次，所以 `strong` 可能要数分钟。

## 横向对比

| | not-a-bot | [blader/humanizer](https://github.com/blader/humanizer) | AI 改写网站 |
| --- | --- | --- | --- |
| 形态 | CLI 加 agent skill | 只有 prompt 的 agent skill | 在线网站，部分提供付费 API |
| 核对事实是否保留 | 有：`missingFacts`、`lint --source` | 无 | 无 |
| 离线 AI 味检查 | 有 | 无 | 无 |
| 可脚本化，带 CI 退出码 | 有 | 无 | 很少 |
| 用你自己的订阅跑 | 是 | 是，在你的 agent 里 | 否，用他们的服务和额度 |
| 开源 | 是 | 是（MIT） | 多数不是 |
| 带方法的检测器数据 | 有，四个开源检测器，测试在仓库里 | 没有；它的 README 说明不针对检测器 | 厂商自述 |

blader/humanizer 只要一个 skill 文件，不需要额外安装，对 AI 文风的描述也更细，本项目的 AI 味清单有不少改编自它。只想要一份 prompt 的话选它。脚本或评审需要看到事实没丢的话选 not-a-bot。

## Agent 集成

<div align="center">
<table>
<tr>
<td align="center" width="150"><img src="repo-assets/agents/claude-code.png" width="44" alt="Claude Code"><br/><b>Claude Code</b><br/><sub>skill · plugin</sub></td>
<td align="center" width="150"><img src="repo-assets/agents/codex.png" width="44" alt="Codex CLI"><br/><b>Codex CLI</b><br/><sub>skill · AGENTS.md</sub></td>
<td align="center" width="150"><img src="repo-assets/agents/cursor.png" width="44" alt="Cursor"><br/><b>Cursor</b><br/><sub>.cursor/rules</sub></td>
<td align="center" width="150"><img src="repo-assets/agents/gemini-cli.png" width="44" alt="Gemini CLI"><br/><b>Gemini CLI</b><br/><sub>skill · GEMINI.md</sub></td>
</tr>
<tr>
<td align="center"><img src="repo-assets/agents/opencode.png" width="44" alt="OpenCode"><br/><b>OpenCode</b><br/><sub>skill · AGENTS.md</sub></td>
<td align="center"><img src="repo-assets/agents/cline.png" width="44" alt="Cline"><br/><b>Cline</b><br/><sub>.clinerules</sub></td>
<td align="center"><img src="repo-assets/agents/zed.png" width="44" alt="Zed"><br/><b>Zed</b><br/><sub>.rules</sub></td>
<td align="center"><img src="repo-assets/agents/aider.png" width="44" alt="Aider"><br/><b>Aider</b><br/><sub>CONVENTIONS.md</sub></td>
</tr>
</table>
</div>

另外还有 Roo Code、Kilo Code、Continue、JetBrains AI、Qwen Code、Crush、Goose 等 9 个，一共 24 个 harness，各自的文件路径都在 [integrations/README.md](./integrations/README.md)。能跑 shell 的工具也可以直接调用 CLI。集成方式就是一条命令加一份文档，没有 server，也没有协议。

给 agent 用时，每条命令都支持 `--format json`，每个失败都带 `code`、`retryable` 和 `suggestedAction`。退出码：`0` 成功，`1` 请求错误，`2` 配置错误，`3` 链路耗尽，`4` 网络错误。契约见 [AGENTS.md](./AGENTS.md) 和 [docs/zh-cn/api](./docs/zh-cn/api/OVERVIEW.md)；`nab schema` 会输出 JSON Schema。

## 配置

`~/.config/not-a-bot/config.toml`，或用 `NOT_A_BOT_CONFIG` 指定：

```toml
rewrite_preset = "standard"     # light, standard, strong
rewrite_llm = "opencode-cli"    # 或 "claude-cli"
# rewrite_scorer = "benches/detector/scorer-e5raid.sh"   # strong 预设必须配置

# [provider.opencode-cli]
# models = ["opencode-go/deepseek-v4.1-flash", "<provider/another-model>"]   # 最好的写在最前：调用失败时换下一个，strong 的多次运行轮流使用
```

环境变量 `NOT_A_BOT_REWRITE_PRESET` 和 `NOT_A_BOT_REWRITE_LLM` 会覆盖前两项。更多见[配置文件](./docs/zh-cn/cli/02-config-files.md)和[环境变量](./docs/zh-cn/env/01-variables.md)。

## 也能翻译

`nab translate` 是不需要 Key 的翻译器：28 个引擎，其中 14 个是免费网页接口（Google、Edge、Papago、搜狗等），每次三个并发竞速，输出 JSON，错误带类型。改写预设不使用这些引擎，只用 LLM。Provider、优先级和实测状态见 [docs/zh-cn/providers](./docs/zh-cn/providers/01-supported-providers.md)。

## 文档

| 主题 | 位置 |
| --- | --- |
| 改写链路、预设、修复跳 | [docs/zh-cn/rewrite/OVERVIEW.md](./docs/zh-cn/rewrite/OVERVIEW.md) |
| CLI 命令 | [docs/zh-cn/cli/01-commands.md](./docs/zh-cn/cli/01-commands.md) |
| JSON 与错误 | [docs/zh-cn/api/OVERVIEW.md](./docs/zh-cn/api/OVERVIEW.md) |
| Provider | [docs/zh-cn/providers/OVERVIEW.md](./docs/zh-cn/providers/OVERVIEW.md) |
| 故障排查 | [docs/zh-cn/troubleshooting/OVERVIEW.md](./docs/zh-cn/troubleshooting/OVERVIEW.md) |
| 更新日志 | [docs/zh-cn/CHANGELOG.md](./docs/zh-cn/CHANGELOG.md) |

## 参与贡献

欢迎提 issue 和 pull request。提交前运行 `cargo test` 和 `cargo clippy --all-targets`。新增翻译 provider 请按 [docs/zh-cn/providers/03-adding-a-provider.md](./docs/zh-cn/providers/03-adding-a-provider.md) 做。改动改写逻辑时，请加一个 prompt-lab 变体，并连同方法一起报告检测器数据。

## 许可

任选其一：[Apache License 2.0](./LICENSE-APACHE) 或 [MIT](./LICENSE-MIT)。

## 致谢

AI 味清单参考了 [blader/humanizer](https://github.com/blader/humanizer)（MIT，Siqi Chen）和维基百科的 [Signs of AI writing](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing)。检测器得分来自 [desklib/ai-text-detector-v1.01](https://huggingface.co/desklib/ai-text-detector-v1.01)。not-a-bot 是 translatex 0.3.0 换名后的延续。Logo 归各自项目所有。

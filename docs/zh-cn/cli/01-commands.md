**简体中文** · [English](../../en/cli/01-commands.md)

# CLI — 命令参考

[← 领域概览](OVERVIEW.md) · [文档索引](../README.md)

## `translate`

```bash
not-a-bot translate "Hello world" -t zh
not-a-bot translate -t zh --json '{"text":"Hello","sourceLang":"en"}'
echo "Hello" | not-a-bot translate -t ja
```

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `TEXT` | stdin | 待翻译文本 |
| `-t, --to` | 必填 | 目标语言码 |
| `-s, --from` | `auto` | 源语言或 `auto` |
| `-p, --provider` | `auto` | 指定一个 Provider，或走整条链 |
| `--fallback` | 空 | 逗号分隔，指定 Provider 之后尝试的列表 |
| `--preserve` | 空 | 需要原样保留的正则，可重复 |
| `--timeout-ms` | 配置值 | 单次请求预算（毫秒） |
| `--request-id` | 自动生成 | 关联 id，回显并用于冷却 |
| `--json` | — | 完整请求对象，覆盖上面的参数 |

需要知道的语义：

- `--provider deepl --fallback google,edge` 依次尝试 DeepL、Google、Edge。若指定 Provider 无法处理该请求（不支持自动检测、语言对不支持），会交给 fallback 列表而不是直接报错。
- `--preserve` 在链之前执行。还原失败记为一次失败尝试，继续下一个 Provider。
- `--from auto` 要求 Provider 支持检测。`autoDetect: false` 的 Provider 会被跳过；强行指定则返回 `AUTO_DETECT_UNSUPPORTED`。

## `rewrite`

```bash
not-a-bot rewrite "In today's fast-paced landscape, …" --from en --format json
not-a-bot polish draft.md --pivot ja
not-a-bot rewrite "…" --from en --preset standard --preserve @code
not-a-bot rewrite "…" --from en --chain "opencode-cli:zh,edge:en,opencode-cli:fix"
```

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `TEXT` | stdin | 待往返的文本 |
| `-s, --from` | `auto` | 源语言 |
| `--pivot` | `auto` | 中转语言 |
| `--chain` | — | 逗号分隔的跳 `[engine:]lang`；末尾没回到源语言时自动补一跳；`<llm>:fix` 为对照原文、以小片段编辑修复语义的修复跳 |
| `--preset` | 配置 `rewrite_preset`（`standard`） | `light`（LLM 出去，LLM 自由回来，修复；3 次 LLM 调用）、`standard`（两次这样的往返，再修复；5 次调用）、`strong`（`standard` 的链由打分器择优 best-of-5 并做语义检查，约 27 次调用；没有打分器时用内置排序挑选，仅限英文）；每个预设都以修复跳收尾，并要求 `rewrite_llm` 是 LLM 引擎，否则 `INVALID_INPUT` |
| `--scorer` | 配置 `rewrite_scorer` | 检测器命令：从 stdin 读文本，最后一个 stdout 行输出 0-1 的分数（越高越像 AI）。仓库附带 `benches/detector/scorer-mean.sh`（四个检测器取平均）和 `scorer-e5raid.sh`（Windows 用 `.cmd`） |
| `--best-of` | 1（`strong` 为 5） | 把链跑 N 次（1-10），保留通过语义检查、事实齐全的运行里得分最低的一次；没有打分器时用内置排序挑选，仅限英文 |
| `--plain` | 配置 `rewrite_plain`（`default`） | 英文结果用的[大白话规则](#plain)：规则名、`default`、`all` 或 `none` |
| `--depth` | — | 1-3 跳机器翻译，依次经 zh、ja、fi（中文原文为 en、ja、fi） |
| `-p, --provider` | `auto` | 两跳都用指定 Provider |
| `--fallback` | 空 | 指定 Provider 之后尝试的列表 |
| `--preserve` | 空 | 需要原样保留的正则，或具名模式 `@code`、`@url`；可重复 |
| `--timeout-ms` | 配置值 | 每跳预算 |
| `--request-id` | 自动生成 | 关联 id |
| `--json` | — | 完整 `RewriteRequest`，覆盖其它参数 |

选跳规则，先匹配者生效：`--chain`、`--preset`、`--depth`、`--pivot`，最后是配置里的 `rewrite_preset`（默认 `standard`）。`claude-cli` 和 `opencode-cli` 只在某一跳、预设或 `--provider` 点名时运行。响应带 `chain`、`hops`、`missingFacts` 和 `warnings`；每次运行后都要读 `missingFacts`。链、预设与修复跳见 [rewrite/02-chains-presets-and-llm.md](../rewrite/02-chains-presets-and-llm.md)。

结果永远回到源语言。`pivot: auto` 对非中文用中文、对中文用英文；技术类英文的官方备选是 `--pivot ja`，见 [rewrite/01-pivot-choice.md](../rewrite/01-pivot-choice.md)。

中转语言等于源语言时会自动换成另一侧，因此 `--from en --pivot en` 实际是 `en -> zh -> en`，不会变成空操作。

## `plain`

```bash
nab plain "We utilized three servers on 1 May." --format text   # We used 3 servers on May 1.
nab plain --rules default,marks < draft.md
```

按固定规则把英文换成大白话：不联网，不用模型。每次 `rewrite` 得到英文结果后，在事实和引文检查之后也会跑同一套规则；用 `rewrite --plain` 或配置项 `rewrite_plain` 选择。非英文文本原样返回。

| 规则 | 默认 | 作用 |
| --- | --- | --- |
| `cliches` | 开 | 删掉 "It is worth noting that"、"In conclusion," 之类 |
| `dashes` | 开 | 长破折号换成逗号或冒号；"and" 前的插入语改放进括号 |
| `dates` | 开 | "1 January" 换成 "January 1" |
| `numbers` | 开 | "three" 换成 "3" |
| `contractions` | 开 | "$90's a lot" 换成 "$90 is a lot"，"3.2'll" 换成 "3.2 will"，"the fridge's unplugged" 换成 "the fridge is unplugged" |
| `joins` | 开 | 把短句连着说："it opens at 9; call Dana. It's free, and warm" 换成 "it opens at 9, call Dana, it's free and warm"。以 "if"、"when"、"on"、"before" 开头的句子用 "and" 接上。条件（"if"、"until"）后面的分句、首词可能是人名的句子和用分号隔开的清单不动 |
| `expand` | 开 | "it's" 换成 "it is"，"don't" 换成 "do not"，"we'll" 换成 "we will" |
| `times` | 开 | "9:00 p.m." 换成 "9pm" |
| `days` | 开 | "Monday" 换成 "Mon" |
| `splices` | 关 | 用逗号硬连的两句改用分号："it opens at 9, call Dana" 换成 "it opens at 9; call Dana" |
| `words` | 开 | "obtain assistance" 换成 "get help" |
| `stops` | 开 | 150 词以内的文本：段落和列表项末尾不加句号 |
| `marks` | 关 | 弯引号换成直引号，去掉加粗标记和分隔线 |
| `repeats` | 关 | 删掉与前文逐字相同的行 |
| `count` | 关 | "Run 1, Run 2 and Run 3" 换成 "3 Run" |
| `commas` | 关 | "2,400" 换成 "2400" |
| `plus` | 开 | "and" 换成 "+"，每个分句只换一处；在 e5raid 和 desklib 上有帮助，在 rasbt 上略差 |

`--rules` 和 `--plain` 接受规则名、`default`、`all` 或 `none`。直接引语、代码、URL、路径、ID、人名、标题、法律用语和 `--preserve` 命中的内容不会改。输出：`{"text": "...", "changed": true, "rules": ["cliches", ...]}`。

## `lint`

```bash
not-a-bot lint draft.md
not-a-bot lint draft.md --source original.md --format json
cat draft.md | not-a-bot lint - --source original.md --strict
```

离线检查 AI 味和丢失的事实：不联网、不调模型、不读配置和凭据。命中只是提示你去看一眼，所以除非加 `--strict`，退出码恒为 `0`。

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `DRAFT` | 必填 | 草稿文件，`-` 表示 stdin |
| `--source FILE` | — | 原文；启用事实比对 |
| `--strict` | 关 | `dirty` 为 true 时退出 `1`：有任何 `missingFromDraft` 条目、任何非弱 tell，或弱 tell 成簇（CI、pre-commit） |

tell 带 `kind`：`vocab`（词及其平实替换）、短语族（`deep saying`、`run-up`、`arguing with no one`、`dramatic closer`、`about the document`、`chatbot residue`、`meta wrapper`、`knowledge-limit`）、`staged-contrast`、`us-spelling`、`bold-label-bullet`、`horizontal-rule`、`repeated-openings`（行号 0）、`punctuation`（破折号、带空格的 en dash、带空格的 `--`、弯双引号）、`fragment-question`、`significance clause`、`metaphor`、`defensive caveat`，中文另有 `landscape opener`、`filler`、`closer`、`scaffold`、`nominalised verb`、`four-character run`，加 `--source` 时还有 `introduced-script`。

带 `"weak": true` 的 tell（文本格式显示 `(weak alone)`）是人也会写的句式，比如“不是……而是”“进行了分析”。它总会列出来，但弱 tell 至少有两个、且平均每 150 词至少一个时，`--strict` 才失败。中文每个字算一个词；破折号在中文里是标准标点，只算弱 tell，弯引号不报。

在人写文本上的误报率：用 [HC3](https://huggingface.co/datasets/Hello-SimpleAI/HC3-Chinese) 的人类回答测，设问碎片、拆成两句的对比、意义从句、比喻和防御性声明这几条英文规则在 750 篇里命中 0 篇。英文规则合计命中 29%，主要是美式拼写（20%）和破折号（7%）；ChatGPT 回答为 45%。中文 945 篇人类回答里 12% 有命中，3% 会让 `--strict` 失败；1050 篇 ChatGPT 回答是 24% 和 8%。四字词排比在人类回答里反而更多（3.6% 对 0.5%），所以只算弱 tell。语料是 2023 年的网络问答，换体裁数字会变。

事实比对覆盖代码片段、URL、路径、工单号、`@提及`、数字和人名：`missingFromDraft` 是原文有而草稿没有的 `kind:value`，`newInDraft` 反过来（人名不算新增）。直接引语被改写时，`missingFromDraft` 里有 `quote:<原话>`，`newInDraft` 里有 `quote:<新话>`。数字改写成单词（`3` 变 `three`）算丢失。

`--format json`（全局默认）输出 `LintResponse`：

```json
{"tells":[{"kind":"vocab","line":1,"match":"delve","hint":"look at / dig into"}],"missingFromDraft":["number:5"],"newInDraft":[]}
```

`--format text` 输出与 humanizer `lint.py` 相同的行：每个 tell 一行 `N: kind: detail`，随后是 `missing-from-draft:`、`new-in-draft:` 行、`-- source ...` 汇总（词召回、长度比）和 `-- N words, ... N hits` 页脚。草稿或原文文件不存在时返回 `INVALID_INPUT`（退出 `1`）。

## `batch`

```bash
not-a-bot batch --file jobs.ndjson --parallel 4
cat jobs.ndjson | not-a-bot batch --parallel 8
```

```bash
cat texts.ndjson | not-a-bot batch --kind rewrite --from en --preset standard --preserve @code --parallel 6
cat drafts.ndjson | not-a-bot batch --kind lint
```

`--kind` 决定每行的请求类型：`translate`（默认，一个 `TranslateRequest`）、`rewrite`（一个 `RewriteRequest`）或 `lint`（`{"text": "...", "source": "..."}`，`source` 可选；离线运行，每条单独检查，tell 不会跨条目）。每行可带任意 JSON 类型的 `id`，原样回传。`--to`、`--from`、`--preset`、`--pivot`、`--chain`、`--depth`、`--provider`、`--fallback`、`--preserve`、`--timeout-ms` 为 `translate`/`rewrite` 行设默认值，行内字段优先。`--parallel` 限制并发请求数（`lint` 离线，忽略该项）。

输出每行一个对象，虽然并发执行，但会按输入顺序排好；`index` 为输入行号（从 0 起，空行也计数）：

```json
{"index":0,"id":"a","ok":true,"result":{…}}
{"index":1,"id":"b","ok":false,"error":{"code":"RATE_LIMITED",…}}
```

非法 JSON、非对象或含未知字段的行会产生该行的 `INVALID_INPUT` 错误对象，批次继续并以 `0` 退出。输入没有任何行时退出 `1`。

## `providers`

```bash
not-a-bot providers --format json
not-a-bot providers --format text
```

JSON 形式为 `{providers: ProviderInfo[]}`；文本形式为 `name<TAB>status`，方便 shell 处理。

## `languages`

```bash
not-a-bot languages                       # 全部规范语言码
not-a-bot languages --provider google     # 该 Provider 声明的集合
```

Provider 集合里的 `*` 表示接受任意规范语言码。未知名字返回 `PROVIDER_NOT_FOUND`；已实现但未配置返回 `PROVIDER_NOT_CONFIGURED`。

## `keys`

```bash
not-a-bot keys                    # 已配置 Provider 的冷却与失败状态
not-a-bot keys deepl              # 单个 Provider
not-a-bot keys --reset            # 清空全部冷却文件
```

## `health`

```bash
not-a-bot health --format json
```

用真实接口探测每个已注册 Provider，返回 `{healthy, providers: HealthRecord[]}`；有已配置 Provider 不健康时进程以非零退出。

## `schema`、`manifest`、`init`、`completions`

```bash
not-a-bot schema      > schema.json
not-a-bot manifest    > manifest.json
not-a-bot init --path ~/.config/not-a-bot/config.toml
not-a-bot completions bash
```

`schema` 输出 draft 2020-12 定义：`TranslateRequest`、`TranslateResponse`、`ErrorResponse`、`ProviderInfo`、`HealthRecord`、`AttemptRecord`、`RewriteRequest`、`RewriteResponse`、`LintResponse`。

`manifest` 输出 `{interface: "cli", commands: [{name, command, description, inputSchema?}], skill, install}`，Agent 不必解析 `--help` 就能发现操作。

## 导航

- ← [CLI 概览](OVERVIEW.md)
- → [配置文件](02-config-files.md)

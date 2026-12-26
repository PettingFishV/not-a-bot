# 变更记录

文档修订历史。1.0 之前，应用变更也记录在此。

## 0.7.10 — 2026-12-27

这一版只修复毛病，分数没有下降：普通散文和上一版相同，差别在噪声以内；列表现在保持列表，分数略差。

### 变更

- 30 篇新的短文，DeepSeek V4.1 Flash 每篇跑两次 `standard`，这一版在 e5raid、SuperAnnotate、fakespot、desklib 上得分为 0.582、0.168、0.023、0.292（0.7.9：0.567、0.160、0.020、0.268；原文：0.830、0.524、0.322、0.602），越低越好。这次打分只检查有没有变差，不是盲测：为了找出下面的部分毛病，这些短文之前已经读过。
- 保留列表要付出分数代价。和 0.7.9 相比，这批短文里带格式的 10 篇，desklib 升高 0.067 ± 0.023，四个检测器的平均分升高 0.033 ± 0.014。20 篇散文的平均分只变了 0.002 ± 0.002，普通散文的提示词没有变。

### 修复

- 回信下面引用的旧邮件（"On ... wrote:" 和 `>` 开头的行）不再交给模型，原样保留。其他位置的 `>` 行也会恢复原样。
- 列表，以及每行都以标签开头的文本，保持一项一行。0.7.9 会把其中约一半并成一段。
- 原文在钟点之后另起一句、以星期几开头时，保留钟点后的停顿（句号或逗号），前后两天的营业时间不再连在一起。
- 句首的数字词或副词（"Forty"、"Afterward"）不再被当成人名，也就不会带着大写出现在句子中间。

## 0.7.9 — 2026-12-27

这一版以修复毛病为主。分数和 0.7.8 相同，差别在噪声以内。

### 变更

- `plus`（"and" 改成 "+"）保持默认开启。在 30 篇新的短文上，去掉它会让 e5raid 高 0.022 ± 0.009，desklib 高 0.033 ± 0.009（更差）。它在 rasbt 上略差，这个检测器只用于报告。可用 `--rules` 或 `rewrite_plain` 选一组不含它的规则。
- 用同一批短文，DeepSeek V4.1 Flash 每篇跑两次 `standard`，这一版在 e5raid、SuperAnnotate、fakespot、desklib 上得分为 0.506、0.110、0.050、0.180（0.7.8 用同一批模型回答：0.508、0.111、0.050、0.179；原文：0.807、0.515、0.219、0.572），越低越好。这次打分只检查有没有变差，不是新的盲测：为了找出下面修复的毛病，这些短文之前已经读过。
- `cookie` 更新到 0.18.3，修复了一个中等级别的安全公告。
- lock 文件更新了依赖的小版本和补丁版本。
- 发版时，等 npm 上五个平台包都能下载之后，才发布主包。

### 修复

- 禁令（"Do not run"）后面的要求不再用 "+" 或 "and" 和禁令连在一起，", and" 也不再变成 ", +"。
- 原文里一直带着的称谓（"Ms."、"Dr"）在改写里丢了时，会补回来。
- 原文的主语和动词之间没有逗号时，改写里多出来的逗号会去掉。
- 讲 "something to look forward to" 的句子不再被当成客套话，漂移检查也就不会把原句放回来，和改写过的句子重复。
- 人名前的角色词被改掉时（"plumber" 变成 "manager"），算作事实错误，一定会改回来。
- 改写把整封信都并进 "Subject:" 那一行时，恢复原文的主题行，正文放在下面。
- "Any air that's left" 改成 "that is left"，不再写成 "that has left"。
- 右引号前多余的空格会去掉，`fix` 步骤删词后也不再留下两个空格。

## 0.7.8 — 2026-12-27

### 新增

- `plain` 新增三条规则，默认开启：`expand` 把缩写写全（"it's" 改成 "it is"），`times` 缩短钟点（"9:00 p.m." 改成 "9pm"），`days` 缩短星期（"Monday" 改成 "Mon"）。
- 用 30 篇新的、没见过的短文测试，DeepSeek V4.1 Flash 每篇跑两次 `standard`，e5raid、SuperAnnotate、fakespot、desklib 得分为 0.517、0.108、0.044、0.170（0.7.7 用同一批模型回答：0.607、0.100、0.059、0.221；原文：0.808、0.473、0.175、0.553），越低越好。SuperAnnotate 的变化在噪声以内。下降来自 `plain` 规则，与模型无关。

### 变更

- `plus`（"and" 改成 "+"）改为默认开启，每个分句只改一处。
- `joins` 连得更多：以 "if"、"when"、"on"、"before" 开头的句子用 "and" 接上，其他普通开头的句子用逗号接上。首词可能是人名的句子仍然分开。
- 这些规则用文字的规整换更低的分数。想少用几条，可以在 `--plain` 或 `rewrite_plain` 里列出要用的规则名。

### 修复

- 对比 "Response A" 和 "Response B" 的文章里，"It checks the lifts, while Response A ..." 的 "It" 不再被换成错误的一方。
- 两个破折号之间的插入语后面接 "and" 时，插入语改放进括号。以前改成逗号，后面的动词看起来像是插入语的。
- 更多单词在句子中间不再残留句首大写（"then Choose"、"by hand, Refit the wheel"）。
- "Library'll" 改成 "Library will"。

## 0.7.7 — 2026-12-26

### 新增

- `plain` 新规则 `joins` 按人打字的习惯把句子连起来：分号改成逗号，". It" 等代词开头的句子用逗号接上，"and"、"but"、"so"、"or" 前的逗号去掉。条件句、离不开分号的列表、缩写、引文和代码不动，用来界定 "or" 或 "if" 管到哪里的逗号也保留。默认开启。
- 用 30 篇新的、没见过的短文测试，DeepSeek V4.1 Flash 每篇跑两次 `standard`，e5raid、SuperAnnotate、fakespot、desklib 得分为 0.559、0.135、0.033、0.235（0.7.6 用同一批模型回答：0.616、0.178、0.063、0.263；原文：0.785、0.425、0.212、0.514），越低越好。下降来自 `plain` 规则的改动，与模型无关。

### 变更

- 会加分号的 `splices` 规则改为默认关闭，可用 `--rules splices` 或 `rewrite_plain` 重新打开。

### 修复

- 写在正文行末的署名（"... by Friday. Thanks, Leo."）在改写里丢了名字时，会补回来。
- 原文没有反斜杠时，`\$45` 这类多余的反斜杠会去掉。
- 更多单词在逗号或分号后不再残留句首大写（"sticks, Despite"）。

## 0.7.6 — 2026-12-26

### 新增

- `[provider.opencode-cli]` 下的 `agent` 指定调用时使用的 OpenCode agent。用没有工具的 agent，每次调用小得多，也能用那些拒绝工具的模型（[多个模型](rewrite/02-chains-presets-and-llm.md#多个模型)）。
- 也测了较长的文章。八篇文章各跑一次 `standard`，平均 P(AI) 按 e5raid、SuperAnnotate、fakespot、desklib 排列：DeepSeek V4.1 Flash（0.7.5 版）为 0.531、0.079、0.006、0.042（原文 0.675、0.451、0.607、0.616）。
- 又用 DeepSeek V4.1 Flash 把 30 篇没见过的新短文各跑两次 `standard`，同样四个检测器的得分为 0.656、0.150、0.058、0.333（0.7.5 版 0.659、0.146、0.061、0.344；原文 0.814、0.526、0.291、0.715）。与 0.7.5 持平：这一版修的是事实错误，没有降低分数。

### 变更

- 所有预设里，某次调用失败时（例如被限速或额度用完）都会换 `models` 里的下一个模型。以前只有 best-of 的运行才有第二个模型。结果里会带一条警告，例如 `opencode-cli: <model> failed (RATE_LIMITED), served by <other>`。
- 文档不再建议把免费模型放在 `models` 的第一个：限额太紧，改写会中途停下。0.7.5 里 Agnes 3.0 Flash 的数字就来自这样的模型，不能当作默认模型的预期结果。
- 发布时两个 macOS 二进制都在 Intel runner 上构建，不再等待空闲的 arm64 runner。

### 修复

- "after 3 pm" 被缩成 "after 3" 时，会补回 "pm"。
- 某个数字同时出现在更长的数字里时（"14 lanes" 旁边的 "from 9 to 4"），修复跳也能改它。以前会因为位置不唯一而跳过。
- 带有编造数字的短语（"a two-minute chat"），修复跳可以用原文里最多六个词换掉。以前超过两个词就可能被当成照抄原文而拒绝。
- 修复跳的回答里有一条修改格式坏了，不再连累其他修改。
- "ext. 4417" 不再被当成两句话，以前可能会留下一个孤立的数字。
- 改写里已经有的两类要求，漂移检查不再重复放回原句："but bring your own shoes" 对应 "you will need to bring"，"paddle with an adult" 对应 "must share a kayak with an adult"。"Please keep in mind a few policy details" 这类引子也不再放回。
- 修复跳会保留数字的单位和起算点（"8 hours from issue"），并去掉原文没有的评价（"it actually works"）。

## 0.7.5 — 2026-12-26

### 新增

- 文档说明怎样在 `models` 里把更好的改写模型放在第一个（[多个模型](rewrite/02-chains-presets-and-llm.md#多个模型)）。在 30 篇新的、未参与调试的短文上，Agnes 3.0 Flash 在四个检测器上的得分都低于 DeepSeek V4.1 Flash。`standard` 五次运行的平均 P(AI)，按 e5raid、SuperAnnotate、fakespot、desklib 排列：DeepSeek 为 0.642、0.127、0.073、0.324，Agnes 为 0.515、0.050、0.015、0.196（原文 0.799、0.499、0.344、0.718）。5 选 1，由三个检测器挑、第四个评判：DeepSeek 为 0.631、0.111、0.078、0.278，Agnes 为 0.492、0.036、0.013、0.134。默认模型没有变。
- 两个模型混在一次 best-of 里，得分落在两者之间（0.534、0.095、0.027、0.182）；混在同一条链里，也没有胜过单用较好的那个。

### 变更

- best-of 里失败的运行（例如被限速）会换 `models` 里的下一个模型再试一次。所有运行都失败时不再重复。

### 修复

- 某一跳把模型自己的工作笔记（"The user wants me to translate ..."）当成答案时，会被拒收并重新请求。
- 修复跳总能去掉原文没有的数字。以前，防止照抄原文的限额可能会拦下这种修改。
- 逗号、分号或 "and" 后面残留的句首大写（"the valve, Place a bucket"）能改掉更多，逗号硬接的句子有更多会改成分号，逗号前的空格会去掉。
- 根据名字猜出的单独的 "his" 改为 "theirs"，不会再出现 "use their" 这样的残句。

## 0.7.4 — 2026-12-25

### 新增

- 英文文本用 `strong` 和 `--best-of` 可以不配打分器：由内置排序挑选，`scorer` 为 `"built-in"`。它统计照抄原文的词句、句号、括号和几类词的数量。其他语言仍需打分器。
- `benches/detector/scorer-mean.sh` 和 `scorer-mean.cmd` 用多个检测器的平均分打分，默认是 e5raid、SuperAnnotate、fakespot 和 desklib，可用 `NAB_DETECTORS` 换成别的。`holdout.py --model` 接受逗号分隔的多个名字。

### 变更

- best-of 的多次运行，与最低分相差 0.01 以内才算打平，之前是 0.05，较短的稿子不再那么容易压过分数更低的稿子。
- 本地实测：30 篇新的、未参与调试的短文，同一个模型（DeepSeek），e5raid、SuperAnnotate、fakespot、desklib 的平均 P(AI) 依次为：原文 0.818、0.540、0.276、0.692；`standard` 0.672、0.157、0.032、0.367，和 0.7.3 一样；按四项平均分 5 选 1 为 0.609、0.066、0.015、0.246，0.7.3 为 0.624、0.062、0.015、0.257，差别接近偶然波动。
- 打分器会高估自己挑出来的稿子。用三个检测器挑、第四个评判，5 选 1 为 0.659、0.086、0.036、0.313：SuperAnnotate 和 desklib 仍低于 `standard`，e5raid 和 fakespot 的变化没有超出偶然波动。
- 在 60 篇调试文本上（按文本交叉验证，稿子出自三种提示），内置排序挑的稿子比 5 篇里随机取一篇的四项平均分低 0.026，标准误 0.005。在 30 篇未参与调试的文本上低 0.015，标准误 0.014，所以收益不大。

### 修复

- 两个句子用逗号硬接（"plus any fare difference, for help, email ..."）时，逗号改成分号，这是新的 `plain` 规则 `splices`，默认开启。它只处理明确的情况，仍会有漏网的。
- 分号或逗号后还留着句首大写的词（"waitlist; Cancellations close"）改为小写，可能是名字的除外。
- "The fridge's unplugged" 写回 "the fridge is unplugged"。
- 原文没给代词时，根据名字猜出的 "he"、"she" 改为 "they"。

## 0.7.3 — 2026-12-25

### 变更

- 不超过 150 词的英文结果，去掉段落末尾和列表项末尾的句号，和平时打短消息一样。这是 `plain` 规则 `stops`，默认开启；想保留句号，选规则时不选它即可。
- LLM 译回原语言时，句子数以减半为目标，每句装更多内容。
- 本地实测：30 篇未参与调试的短文，`standard` 用同一个模型（DeepSeek）各跑三次，平均 P(AI) 从 0.7.2 到 0.7.3：e5raid 0.755 降到 0.651，SuperAnnotate 0.192 降到 0.134，fakespot 0.042 降到 0.038，desklib 0.318 降到 0.281。只有 e5raid 的变化明显大于偶然波动。8 篇较长的文本上，各项分数的变化都没有超出偶然波动。

### 修复

- 对比带标签的几项内容（"Response A"、"Option B"）时，丢了主语的句子会补回主语，说 A 的话不再读成说 B。
- 在这类对比里，漂移检查放回的原文句子会落在讲同一方的句子旁边。
- `fix` 步骤会看到在改写里几乎没留下痕迹的原文句子。"raises the limit" 这类变化如果哪里都没提到，会修一次；仍然缺失就报告 `drift: check: "raises the limit" is said nowhere`。
- 漂移检查不再把大半原文盖回紧凑的改写。"stands up by 9:30"、"stay up till 16:00"、"bring cords" 按它们说的期限、收摊时间和"不提供"计算。
- 句首的 "Contact"、"Avoid"、"Verify" 等祈使动词不再算作丢失的人名或专名。
- 修补内容以句号或逗号开头时，前面不再留下空格或多余的逗号。

## 0.7.2 — 2026-12-25

### 修复

- 漂移检查只放回改写真丢了的原文句子，也就是事实、否定、限制或义务在改写里找不到的那些。放回的句子顶替对应的改写句，同一点不会说两遍；只有这样做会丢掉别的事实时，才放回整段。
- 模型谈起自己的回答（"I'm just a text model"）在每个往返步骤都会被拒收，并重试一次。第二次仍是这样，`rewrite` 就从上一份完整的稿子继续，并给出警告；还没有稿子时报 `UPSTREAM_ERROR`。
- 改写丢掉称呼或落款里的人名时，会补回来。
- "It has not committed to a release date" 不再被当成表态的套话删掉。
- "Let us know by Friday" 不再缩成 "Friday call" 这样光秃秃的期限。

## 0.7.1 — 2026-12-24

### 修复

- `rewrite` 保留原文说明的风险：丢了 "any unsaved work may be lost" 这类句子时会放回去；"may" 发生的中断不再写成一定会发生。
- "Tentatively booked" 保持暂定的意思，"up to 10 working days" 和原文给出的回复方式也会保留。
- 步行距离仍然跟着它所说的地点。
- 漂移检查放回的原文句子更少："within these boxes"、"the repair work required"，以及感谢或结尾句里别处已有的数字，不再算作丢失的期限、义务或事实。
- 模型抄进答案的 prompt 标记会被删掉。
- 模型服务把电话或邮箱替换成 `[REDACTED_PHONE]` 这类标记时，原文只有一个可能的值就填回去。
- 模型自己加的、独占一行的模板占位符（`[Clinic Name]`）会被删掉。
- 模型服务返回的拦截提示会重试一次，不会当成改写结果交出去。
- 原文写 "within 10 days" 时，"take up to 10 days" 保住上限，"in 10 days" 改回 "within 10 days"；"past 8pm"、"24 hours' notice"、"toss" 按它们说的期限或义务计算；更多结尾客套不再放回。

## 0.7.0 — 2026-12-24

### 新增

- `not-a-bot plain`：固定的英文大白话规则，离线，不用 LLM。默认删套话、替换破折号、把日期写成 "January 1"、把数字写成 "3"，并把生硬的词换成简单词。`marks`、`repeats`、`count`、`commas`、`plus` 默认关闭。`rewrite` 的英文结果也会过同一套规则，用 `--plain` 或配置项 `rewrite_plain` 选择。
- `benches/detector/short-texts.json`：26 篇短消息，附输出、长度和 4 个检测器的分数。

### 变更

- `rewrite` 写出的英文更短、更直白：用日常词和短句，去掉问候、铺垫、重复和读者自己能想到的内容。数字、人名、日期、条件和必须做的事都保留。在 26 篇短消息上，两边用同一个模型，`light` 与 0.6.0 相比，desklib 从 0.622 降到 0.359（DeepSeek V4.1 Flash）、从 0.499 降到 0.201（Gemini helium），文字分别短了 15% 和 39%。不对任何文本或检测器作保证（[详情](../../benches/detector/README.md#plain-short-english)）。
- best-of 中分数相差 0.05 以内的运行算平手，取最短的。
- agent skill 开头写明同样的核心风格，最后加一步原文与结果的并排核对。

### 修复

- 漂移检查认得更多意思相同的短说法（"must" 和 "got to"，"do not use" 和 "stop using"），所以塞回整句原文的情况更少；结果别处已经说过的句子也不再重复加回。句中的 "Co."、"a.m." 不再被当成句尾。
- 真丢了的内容先修一次整句，修不好才放回原句。会弄坏句子、重复标点或硬加括号备注的修改会被拒绝；最后再检查一遍，去掉与改写句重复的塞回句。
- "may"、"might"、"planned"、"tentative" 保持不确定的语气，"photo ID" 前的 "valid" 保留，"up to" 不会说两遍，"Oct" 算作 "October"，"8+" 算作 "at least 8"。
- "by 7am on the first day" 保留是哪一天，"a deposit of 30%" 保留 deposit 这个词，"may be lost" 不会变成 "or lose"，单次的 "Tuesday morning" 不会变成每周二。凭空写出的 "for reasons they didn't say" 会删掉。

## 0.6.0 — 2026-12-24

### 新增

- best-of 的多次运行可以用几个模型：在 `[provider.opencode-cli]` 或 `[provider.claude-cli]` 下写 `models = ["a", "b"]`，各次运行轮流使用。在 6 篇未参与调参的文本上，DeepSeek V4 Flash 加 gpt-oss-120b 用同样多的改写调用，把 `strong` 在留出检测器 desklib 上的均分从 0.529 降到 0.429，在留出检测器 SuperAnnotate 上从 0.411 降到 0.305；fakespot 从 0.033 升到 0.103。在 6 篇调参文本上 desklib 基本不变。不对任何文本或检测器作保证（[详情](../../benches/detector/README.md#two-models-and-a-meaning-check)）。
- best-of 的语义检查。返回结果之前，由链里的 LLM 拿它与原文核对；有严重的矛盾、遗漏或凭空添加时，换下一个最优的。`candidates[].rejected` 列出原因；核对失败，或所有运行都被否决时，会有 `meaning check:` 警告。每核对一次多一次 LLM 调用，平均 1.4 次。
- `benches/detector/holdout.py --model superannotate`。

### 变更

- `--best-of` 接受 1-10（原来是 1-5）。`strong` 仍跑 5 次，`rewrite_parallel` 默认仍是 5。
- README 和文档以“在较弱的检测器上降分，同时事实正确、文字自然”开头，并写明限制：输出过不了 GPTZero。

### 修复

- 只残留在代码串里的数字会报告为丢失：输出里的 `SAVE15` 不再能证明“15%”还在。`SAVE15` 这样的代码还在时，不再被误报为丢失。

## 0.5.1 — 2026-12-23

### 新增

- 打分器脚本 `benches/detector/scorer-tropa.sh` 和 `scorer-tropa.cmd`：stdin 打分器，通过 `benches/detector/holdout.py --model tropa` 使用 `wasitaigeneratedcom/tropa-mini-ai-text-detector`（Apache-2.0），支持批量协议。`TROPA_MODEL` 可指向本地副本。推荐的选择器仍是 e5raid：6 篇文本上 e5raid 挑出的结果 desklib 均分 0.55，tropa 挑出的是 0.72，事实丢失相同。tropa-mini 是从 desklib 微调出来的。

### 修复

- `credentials.toml` 按文档跟随 `NOT_A_BOT_HOME` 和 `XDG_CONFIG_HOME`。此前固定读 `~/.config/not-a-bot`；设置过任一变量的，请移动文件或设置 `NOT_A_BOT_CREDENTIALS`。
- `NOT_A_BOT_AZURE_REGION` 会发给 Azure，此前被忽略。
- 找不到 `@keyring` 条目时，错误里写的是文档所说的账户名 `<provider>.<field>`，不再只写字段名。
- 冷却文件删不掉时 `keys --reset` 会报错，不再谎报已清空。
- `init` 模板里有不起作用的节名和选项。

## 0.5.0 — 2026-12-22

### 新增

- `rewrite` 保持直接引语逐字不变。五个词以上（中文十个字以上）的引语，或更短但旁边有“说”一类动词的引语，在每一跳都受保护；被改写的放回原话，不再引用的加一条 `quote check:` 警告。带引号的单词和短术语可以改。
- `lint --source` 报告被改动的引语：`missingFromDraft` 里是 `quote:<原话>`，`newInDraft` 里是 `quote:<新话>`。
- `lint` 新增中文规则：开场套话、先立后破、总结收尾、套话词、“首先……其次……最后”、“进行”加动词、四字词排比。思路参考 [op7418/Humanizer-zh](https://github.com/op7418/Humanizer-zh)（MIT）。中文每个字算一个词，全角标点能断句。
- `lint` 新增英文规则：设问碎片、拆成两句的对比、"not because X, but because Y"、"here's the kicker"、"the takeaway:"、"highlighting the need"、"load-bearing"、"heavy lifting"、"rather than merely"、"is not simply" 和防御性声明。
- `lint` 输出里，人也常写的 tell 带 `weak`，整个结果带 `dirty`。
- 配置项 `rewrite_parallel`（默认 5）：`--best-of` 同时在跑的次数。
- `NOT_A_BOT_SCORER_BATCH`：打分器可以只加载一次模型就给整批候选打分。自带的打分器都支持，其他打分器照旧从 stdin 逐篇打分。
- `scripts/sync-skill.sh` 把 skill 同步到 Claude Code 插件，副本过期时 CI 失败。

### 变更

- 单独一个弱 tell 不再让 `lint --strict` 失败。会失败的是：非弱 tell、丢失的事实或被改的引语、至少两个且平均每 150 词至少一个的弱 tell。
- 说明谁做了什么的感谢句算论断：改写可以删感谢，不能删人和他做的事。整段被删时，如果其中的事实在别处都没有，这段会放回来。
- 漂移检查不再放过“我们致力于”变成“我们会”“我们保证”的改写。
- skill 的 Hemingway 步骤改为参考：被标出的句子重读一遍，确实难懂才拆，任何分数都不是通过条件。营销和社交文案不为分数改写。
- `--best-of` 和 `strong` 并发跑候选，挑选结果与谁先跑完无关。
- `claude-cli` 改用一句话的系统提示，不加载 MCP，不保存会话，每次调用的提示从约 3076 token 降到 863。

### 修复

- 改写拆分、合并或调换段落后，漂移保护不再把原段落放回正文，内容因此不再重复。放回会丢事实时拒绝放回，并提示 `drift: check against original ...`。
- 改写本身没问题，只因含有 "paste them" 就报 `upstream claude-cli returned 502`：识别“请把文本贴过来”这类回答时，匹配到了单词的一部分。现在按整个短语匹配，输出里带有输入的事实就算改写成功。
- 某一跳的回答不可用时，报错会写明第几跳、原因和回答开头，错误码仍是 `UPSTREAM_ERROR`。CLI 调用失败时，先给退出码和 CLI 自己的原因，启动警告排在后面。
- Claude Code 插件里的 skill 是旧版，缺 Hemingway 步骤和脚本。
- `AGENTS.md` 里写的还是 0.2 的预设。

### 实测

30 篇职场文本，经 `claude-cli` 用 Sonnet，每篇跑一次，由一个 Sonnet 盲评。漂移保护的调整用到了其中几篇。

| | desklib P(AI) | 丢失的事实词 | 有重大语义错误的篇数 | 自然度（1-5） | 不改就能发 | 引语逐字保留 |
|---|---|---|---|---|---|---|
| `light` 0.4.0 | 0.380 | 5 | 2 | 3.50 | 12 | 1/4 |
| `light` 现在 | 0.305 | 6 | 0 | 3.50 | 12 | 4/4 |
| `standard` 0.4.0 | 0.274 | 11 | 6 | 3.30 | 8 | 0/4 |
| `standard` 现在 | 0.266 | 5 | 0 | 3.27 | 5 | 4/4 |

语义和引语有改善，自然度没有提高。`strong` 在两篇上从 168 秒和 208 秒降到 67 秒和 48 秒。
- 用 11 篇新的英文文本复核（每篇一次，一个盲评模型），0.4.0 到 0.5.0：`standard` 的 desklib P(AI) 均值 0.61 → 0.48，有重大意思错误的文本 3 → 1，引语逐字保留 1/4 → 4/4；`light` 0.63 → 0.42，2 → 0，2/4 → 4/4。直接可发的很少（`standard` 0 篇，`light` 2 篇），给人看的文字请再编辑，或直接用 skill。

## 0.4.0 — 2026-11-19

### 调整（破坏性）

- 旧的 `light` 预设（Google 机器翻译译出、一跳修复、一次 LLM 改写译回、最后再一跳修复；链为 `["zh","fix","en","fix"]`）已移除，没有别名。`light` 这个名字现在指原来的 `standard` 链：LLM 译出，LLM 自由改写译回，修复（链为 `["zh","en","fix"]`，3 次 LLM 调用）。使用 `--preset light` 或 `rewrite_preset = "light"` 的用户现在得到这条链。
- `standard`（仍是默认）改为两次往返加一跳修复：LLM 译出、LLM 译回、LLM 译出、LLM 译回、修复（链为 `["zh","en","zh","en","fix"]`，5 次 LLM 调用，成本约为新 `light` 的 1.7 倍）。使用 `standard` 的用户现在得到这条链，成本也随之上升。
- 没有任何预设再使用机器翻译。三个预设都需要 LLM 作为 `rewrite_llm`，都以修复跳收尾，所有译回跳都看不到原文，只有修复跳能看到。`nab translate` 不变。
- 默认 `rewrite_ladder` 仍为 `["light", "standard"]`。

### 新增

- 预设 `strong`：把 `standard` 的链跑 best-of-5，保留得分最低的一次（先比事实丢失，再比分数）。请求没有设置 `bestOf` 时默认为 5，显式的 `--best-of` 会覆盖。必须提供打分器（`--scorer` 或配置 `rewrite_scorer`），没有时在运行任何一跳之前返回 `INVALID_INPUT`。成本约为 `light` 的 8.5 倍，最多 25 次 LLM 调用。
- 打分器脚本 `benches/detector/scorer-e5raid.sh` 和 `scorer-e5raid.cmd`：stdin 打分器，通过 `benches/detector/holdout.py --model e5raid --stdin` 使用 e5-small RAID 检测器 `MayZhou/e5-small-lora-ai-generated-detector`，与 desklib 的 `scorer.sh` 共用同一个 venv。示例：`nab rewrite --from en --preset strong --scorer benches/detector/scorer-e5raid.sh < draft.md`。
- 用 desklib `desklib/ai-text-detector-v1.01` 的实测（平均 P(AI)，越低越像人写的；corpus30 / hb40 / aeslc30）：`light` ~0.54 / ~0.88 / ~0.24；`standard` 0.48-0.54 / 0.86-0.89 / 0.18-0.24；`strong` 0.37-0.41 / 0.80-0.86 / 0.15-0.17。`strong` 用 e5raid 打分器择优，所以 desklib 是留出检测器。`strong` 针对检测器：收益主要体现在参与择优的检测器上，换一个留出的检测器降幅小得多，语义错误也略多。

### 变更

- 译回跳可以在段内调整句子顺序，以前它保持论证顺序。
- 修复跳对照原文逐段检查有没有丢掉的论断。

## 0.3.9 — 2026-11-17

### 修复

- 漂移检查放回一段原文时，如果改写已经把这段的引导句挪进了上一段，就删掉上一段里的那一份，同一句不再出现两次。

## 0.3.8 — 2026-11-17

### 变更

- 漂移检查把改写判为编造内容的长度上限从原文词数的 1.35 倍（加余量）放宽到 1.6 倍。在这个范围内的口语化展开，以前会被放回原文。

## 0.3.7 — 2026-11-17

### 变更

- 改写段落和原文句子数不同（句子被合并或拆开）时，漂移检查按句组对齐，只放回漂移的句组，不再整段放回原文。

### 修复

- Claude Code 或 OpenCode CLI 写了一稿又推翻，在 "Here's the correct output:" 这类行之后重写时，只保留这一行之后的内容。提示里本来就有这一行时不处理。

## 0.3.6 — 2026-11-17

### 变更

- 漂移检查整段放回原文之前，先把要放回的内容列给 fix hop，让它在改写里修一次这些段落。修完再检查一遍，放回的段落不比修之前多才采用修过的改写。修复失败或没有改动时保留原来的检查结果，并加一条 "drift repair" 警告。

## 0.3.5 — 2026-11-17

### 变更

- 漂移检查不再把只因位置而大写的词当作名字：原文里这个词每次出现都在句首、行首、标题或列表项开头（如 "Your"、"Use"、"Plan"）时，改写里缺了它也不再整段放回原文。
- 改写多出义务词（"must"、"need to"）不再回退；只有丢掉原文里的义务时才回退。
- 客套句式里带着实际消息的句子（"We're excited to share that the dashboard is live in staging"）算作内容：其中的事实照常检查，改写不能删掉它。

## 0.3.4 — 2026-11-17

### 变更

- 修复跳现在会补回事实检查列出的每个词，包括标题词和句首词，不再跳过普通词。漂移检查查的是同一批词，缺一个就把整段原文放回；把词补进改写后的句子，改写就能保留下来。

## 0.3.3 — 2026-11-17

### 修复

- 漂移检查在改写多出问号时不再退回原段落；少了问号时仍会退回。多出的问号通常来自改写换了说法，这时放回原文会把 AI 腔调带回最终结果。

## 0.3.2 — 2026-11-17

### 修复

- 漂移检查不再把原文的称呼（"Dear Dana,"）放回到改写自己的问候（"Hi Dana,"）后面。以前对合并过的段落回退时，会留下两句问候。
- 修复跳的改动如果把句末改成逗号，下一个词会改成小写（"Yep, it always"，不是 "Yep, It always"）；人名、缩写和 "I" 保留大写。

## 0.3.1 — 2026-11-17

### 变更

- `standard` 预设只对随意语体的原文保留 0.3.0 的语气保持；正式和中性原文重新使用 0.2.0 的改写和修复指令（不加语体指令、不给术语和开头提示、不恢复大小写），漂移检查对所有原文照常运行。公开基准上（sonnet，desklib 检测器，越低越像人写）平均 AI 概率：30 条语料从 0.985 降到 0.55-0.61，40 条 ai-humanizer-benchmark 文本从 0.998 降到 0.90-0.94，30 封 Enron 邮件从 0.32 降到 0.24-0.26；第二个检测器（SuperAnnotate）方向一致。
- 修复跳拒绝引入 lint 词表或填充词的修复，也拒绝每找回一个事实就多加两个词以上的修复。
- 改写只是多出否定或限定（"difficult" -> "not easy"）时，漂移检查不再回退；丢了否定或限定仍然回退。把读者引向具体联系人或提出真实问题的客套句算内容保留，不当填充句删掉。
- 改写回英文的那一跳对所有原文都要求按一个人自己的措辞来写：比 AI 默认用词更平实，节奏有长有短，不加收尾总结句。

## 0.3.0 — 2026-11-14

### 新增

- `batch --kind rewrite` 和 `batch --kind lint` 在一个进程里跑多条改写或检查请求；`--parallel` 设定改写并发数。每行输入可带 `id`，原样回显在对应输出行里；batch 的参数（`--from`、`--preset`、`--preserve` 等）作为每行的默认值。lint 逐条独立检查，跨条目的特征不会跨行累计。

### 变更

- batch 里格式错误的行在原位置输出 `ok: false` 的错误对象，不再跳过，因此输出始终与输入逐行对应、顺序一致。
- 改写保留原文的语体。按低成本信号（句首小写、句末缺句号、口头填充词、自我更正、省略号、缩写、句长）把原文归为随意、正式或都不是；每个 LLM 跳和修复跳都会拿到这个类别和观察到的标记作为指令。随意的原文保留句首小写、缺句号、填充词、含糊语气、自我更正、"haha" 和问句；正式的原文不加缩写和闲聊。最后一个修复跳之后，随意原文的大小写和句号习惯按确定性规则恢复（专有名词、缩写词、ID 和 `I` 保持原样）。
- 修复跳在比对语义之外也比对语气：可以返回 `kind: "register"` 编辑来恢复丢失的语气标记（单独的回填额度，绝不以牺牲事实为代价），以及不超过 3 个词的 `kind: "term"` 编辑来找回被替换的术语、句式、条件或情态（在文本词数 30% 以内不占额度）。恢复被翻转的否定、限定、量词或含糊语气的编辑算事实编辑。
- 改写指令禁止同义替换领域术语、添加模型自己的内容、改变句式或语气、添加原文没有的含糊语和排版标点，并保留原文自带的简短问候、感谢和确认。
- 最后一个修复跳之后加一道漂移检查：逐句比较逻辑词（否定、限定、量词、义务、含糊语、将来、条件）、问号、长度和事实，不一致的句子或段落回退到原文，并给出 `drift:` 警告。原文不用的 en/em 破折号、弯引号和省略号字符改成 ASCII。
- LLM 跳回答「没有可翻译的内容」时重试一次，仍然如此则改写失败。

## 0.2.0 — 2026-11-12

### 破坏性变更

- 移除 `strong`，作为未知预设会返回 `INVALID_INPUT`。预设为 `light` 和 `standard`，默认 `rewrite_ladder` 为 `["light", "standard"]`。
- `light` 为 Google 机器翻译译出、一跳修复、一次 LLM 改写译回、最后再一跳修复（链为 `["zh","fix","en","fix"]`），需要 LLM 作为 `rewrite_llm`，否则返回 `INVALID_INPUT`。

### 变更

- 每个预设都以一跳 LLM 最小语义修复（`<llm>:fix`）收尾。修复 prompt 从只管事实扩展到管语义：否定、限定词和确定程度、行为主体和原因、顺序、被丢掉或凭空添加的论断；仍然不会恢复被删的感受、表态或客套句。事实类编辑一律应用，其他编辑共用一份回填额度。
- `standard` 的返回跳不看原文，自由改写（链为 `["zh","en","fix"]`）。
- 实测（`benches/prompt-lab`，30 段英文 x 2 次采样，desklib 检测器，原文 0.999）：`standard` 平均 P(AI) 0.364，丢事实片段的文本 0.5 段，98% 的文本没有严重语义错误；`light` 为 0.489、0、97%。成本高于 `standard` 的链没有一条得分更低。

## 0.1.1 — 2026-11-11

### 修复

- npm 包改名为 `not-a-bot-cli`：npm 判定 `not-a-bot` 与 `notabot` 过于相似而拒绝发布。安装用 `npm install -g not-a-bot-cli`，命令仍是 `not-a-bot` 和 `nab`。

## 0.1.0 — 2026-11-11

not-a-bot 以新名字延续 translatex 0.3.0。除默认预设外，行为不变。

### 新增

- `lint` 子命令（`nab lint DRAFT [--source FILE] [--strict]`）：离线检查 AI 味（词汇、短语、结构、拼写、标点），加 `--source` 时比对草稿丢失或新增的事实。移植自 humanizer 的 `lint.py`；JSON 输出对应新增的 schema 类型 `LintResponse`。

### 变更

- 二进制名为 `not-a-bot`，另有行为一致的短别名 `nab`。crate 为 `not-a-bot`（库名 `not_a_bot`），npm 包为 `not-a-bot-cli`（`not-a-bot` 被 npm 判定与 `notabot` 过于相似而拒绝；平台包 `not-a-bot-<os>-<arch>`），两个 npm bin 共用同一个启动器。
- 子命令 `roundtrip` 改为 `rewrite`，默认预设改为 `standard`（LLM 出去再回来，再做事实修复）；`light` 仍可用 `--preset light` 选择。schema 类型 `RoundtripRequest`、`RoundtripResponse` 改为 `RewriteRequest`、`RewriteResponse`。
- 配置项 `roundtrip_preset`、`roundtrip_pivot`、`roundtrip_llm`、`roundtrip_scorer`、`roundtrip_ladder` 改为 `rewrite_*`。
- 环境变量前缀由 `TRANSLATEX_` 改为 `NOT_A_BOT_`（如 `NOT_A_BOT_REWRITE_PRESET`、`NOT_A_BOT_CONFIG`、`NOT_A_BOT_HOME`）。
- 配置和缓存目录改为 `~/.config/not-a-bot`。旧名字、旧变量和旧目录不再读取。
- Provider 元数据键改用 `not-a-bot.` 前缀（`not-a-bot.style`、`not-a-bot.history`、`not-a-bot.original`），HTTP User-Agent 为 `not-a-bot/<version>`。
- 集成 skill `translatex` 改名为 `not-a-bot`。
- 预设：`standard`（默认）为 LLM 出去、LLM 回来，再加一次只修事实的修复跳（`<llm>:fix`）；`strong` 为 LLM 出去再回来、不带修复（改写最远、检测器分数最低，可能丢事实，一定列在 `missingFacts`）；`light` 不变。`standard`、`strong` 遇到非 LLM 的 `rewrite_llm` 返回 `INVALID_INPUT`。人性化跳会删掉只表达感受、承诺或客套的句子。
- 修复跳（`engine:fix`）改为对照原文只修硬事实（名字、地点、产品、数字、日期、金额、币种、ID、版本、路径、代码片段、否定、限定词），会拿到事实检查列出的缺失片段，且从不恢复被删的感受或承诺句。此前修复的是语义。
- 从源码安装用 `cargo install --git https://github.com/PettingFishV/not-a-bot`；该 crate 没有发布到 crates.io。

### 新增

- 新增：not-a-bot agent skill，把写作方法（事实不变量、受众 profile、AI 腔对照表，可由 `~/.config/not-a-bot/profiles/` 覆盖的 profile）与 CLI 使用指南合并为一份；评测工具和检测器放在 `benches/skill-evals` 与 `benches/detector`。

### 移除

- 俄文 README 和 `docs/ru`。

## translatex 历史

以下条目早于改名，描述的是 translatex，包括它的 `roundtrip` 命令和 `TRANSLATEX_*` 变量。

## 未发布

### 变更

- LLM 去 AI 味改写会删掉只表达情绪或表态的句子（感谢、兴奋、自豪、"we remain committed"）和结尾客套，句中的名字、地名、数字、日期、金额先挪进保留的句子。在 `benches/prompt-lab` 的 30 段英文上，默认 opencode 模型的 desklib 平均分从 0.530 降到 0.410。

## 0.3.0 — 2026-11-11

### 新增

- `roundtrip --scorer "<command>"`（配置项 `roundtrip_scorer`）：外部检测器从 stdin 读取每个结果，在 stdout 最后一行输出 0 到 1 的分数（越高越像 AI）。不经过 shell，受 `--timeout-ms` 限制；打分器失败时加一条警告，该次运行记为未打分。
- `roundtrip --best-of 1-5`：把链跑 N 次，先选没有丢事实的（都丢了就选丢得最少的），再选分数最低的。N 大于 1 时需要打分器。
- `roundtrip --target-score 0-1`：先跑请求的链，再依次尝试 `roundtrip_ladder`（默认 `standard,strong`）里的预设，直到最好的运行分数不高于目标；否则返回最好的运行，并加一条 `target score not met` 警告。
- 响应字段 `score`、`scorer`（只有程序名）和 `candidates`（每次运行一条：`presetOrChain`、`score`、`missingFacts` 个数）。请求字段 `scorer`、`bestOf`、`targetScore`。
- `benches/roundtrip-depth/measure.py --scorer CMD` 增加 "detector src" 和 "detector out" 两列，以及 `standard-best3`、`standard-target` 两个配置。

### 调整（破坏性）

- 往返预设按强度重新命名：`mt` 改为 `light`（两跳机器翻译，默认），`llm` 改为 `standard`（LLM 出去再回来），以修复跳收尾的那个预设改为 `strong`（LLM 跳到 zh 和 ja，再经机器翻译跳过 fi 回来，最后一跳修复）。旧名字会被拒绝，返回 `INVALID_INPUT` 并列出 `light, standard, strong`，不保留别名。
- 配置项 `roundtrip_preset` 默认 `light`，`roundtrip_ladder` 默认 `["standard", "strong"]`。配置文件或 `TRANSLATEX_ROUNDTRIP_PRESET` 里写着旧名字的要改掉。

### 移除

- 三跳机器翻译预设 `mt-deep`，以及不带修复跳、直接运行 strong 链的预设。基准里第三跳机器翻译比两跳丢更多事实，没有修复跳的链丢 3 到 5 条事实，加修复跳后只丢 1 条。`--depth 1-3` 和 `--chain` 仍可手动搭出这类链。

### 调整

- `benches/roundtrip-depth/measure.py` 的配置名改用新预设名（`light-d1`、`light`、`standard-claude`、`standard-opencode`、`strong-claude`、`strong-opencode`），并新增 `--langs`（默认 `en`）按语言过滤语料行。`results.jsonl` 里用旧名字写下的行仍可读取，不做迁移。

## 0.2.0 — 2026-11-11

### 新增

- `roundtrip` 支持 N 跳链。`--chain "<[engine:]lang,...>"` 接受任意顺序的引擎和语言，末尾没回到原语言时自动补一跳；`--depth 1-3` 只用机器翻译，依次经过 zh、ja、fi（中文原文为 en、ja、fi）；`--preset <name>` 选择 `mt`、`mt-deep`、`llm`、`lynote` 或 `lynote-fix`。优先级：chain、preset、depth、pivot，最后是配置里的 `roundtrip_preset`。
- 两个调用本机 agent CLI、不需要 API key 的 Provider：`claude-cli`（`claude -p`，用你的 Claude 订阅，默认模型 haiku）和 `opencode-cli`（`opencode run`，用你的 OpenCode 额度，默认模型 `opencode-go/deepseek-v4.1-flash`）。在 `[provider.claude-cli]`、`[provider.opencode-cli]` 下配置 `model` 和 `bin`。它们只在被点名时运行，`auto` 从不选它们。
- 配置项 `roundtrip_preset`（默认 `mt`）、`roundtrip_llm`（默认 `opencode-cli`，可选 `claude-cli`），以及环境变量 `TRANSLATEX_ROUNDTRIP_PRESET`、`TRANSLATEX_ROUNDTRIP_LLM`。
- 往返里的 LLM 跳会收到原文，在改写之前先用最小的改动修复前面机器翻译跳丢掉的语义。
- 修复跳 `<llm>:fix`：LLM 返回 JSON 小编辑列表，translatex 只应用精确且很小的编辑。补回缺失事实的编辑一律应用，其余编辑共用一份小预算，所以这一跳无法把原文抄回来。每条编辑都记录在该跳的 `edits` 里，带 `kind`（`fact` 或 `meaning`）、`applied` 和 `reason`。
- 事实检查：每次往返都报告 `missingFacts`（结果里缺失的人名、数字、ID、代码片段和 URL；数字按数位比较，人名按整词比较），列表非空时加一条 `fact check:` 警告。
- 响应字段 `chain`、`hops`、`missingFacts`、`warnings`。
- 具名保护模式 `@code`（行内和围栏代码）与 `@url`。在 Windows 上，npm 的 `.cmd` 外壳经 cmd.exe 运行；Python 或 Node 不经 shell 启动 translatex 时，cmd.exe 会吞掉 `` `[^`]*` `` 这类正则里的 `^`，具名模式避开这个问题。
- 链里点名的机器翻译引擎是"优先"而非"钉死"：遇到可重试错误，这一跳改用另一个引擎，并避开相邻两跳的引擎，同时加警告。LLM 跳从不回退。
- `benches/roundtrip-depth/`：10 段文本的语料和 `measure.py`，实测结果写进往返文档（10 段文本，只跑一次，2026-11-11）。

### 调整（破坏性）

- `roundtrip` 响应移除 `pivotLang`、`pivotText`、`providers`。改读 `chain`、`hops[].text` 和 `hops[].provider`。

### 调整

- 默认往返是两跳机器翻译的 `mt`（例如 en 到 zh 到 ja 再到 en），此前是一跳。在语料上，剩余 AI 腔从 10 段里的 7 段降到 5 段，事实丢失相同。
- LLM 跳原样接收受保护片段，提示词里列出这些片段；片段丢了会加 `preserve:` 警告。机器翻译跳仍然用占位符遮蔽。
- Provider 总数为 28：14 个免费网页端点、9 个官方 API、5 个 LLM Provider。

### 修复

- `roundtrip/01-pivot-choice.md` 不再说测量脚本"在仓库历史里"，改为指向 `benches/roundtrip-depth/measure.py`。
- Skill 里写过往返无法去掉 "not just X but Y"。这只对机器翻译预设成立，LLM 预设可以去掉。

## 0.1.2 — 2026-11-04

### 修复

- Windows 平台包以 `translatex-windows-x64` 发布：`translatex-win32-x64` 每次都会触发 npm 的垃圾过滤并返回 403，重试无效。shim 里把 `win32` 映射到这个包名。
- npm 发布可以重跑了：某个版本已在 registry 上就跳过，发布中断后重跑会补齐剩下的，而不是对已发出的包清一色返回 409。

## 0.1.1 — 2026-11-04

### 调整

- npm 分发改为按平台的二进制包（`translatex-windows-x64`、`translatex-linux-arm64` 等）作为 optional 依赖，安装期不再执行任何脚本 —— npm 12 默认禁止依赖执行安装脚本，原来的 `postinstall` 下载方式会装出空壳。
- 声明的最低 Rust 版本改为 1.89（依赖图里最高的 `rust-version`），原来的 1.80 实际从未编译通过。
- CI 覆盖 `cargo fmt --check`、`clippy -D warnings`、三大平台测试、MSRV 构建与 npm 打包检查；Dependabot 跟踪 actions、Cargo 与 npm 清单。

### 修复

- `cargo clippy --all-targets -- -D warnings` 已清零，此前 `preserve`、`google`、`modernmt`、`volcengine`、`providers` 与引擎测试中共有 7 条告警。
- 仓库声明 `MIT OR Apache-2.0` 却没有许可证正文，现补上 `LICENSE-MIT` 与 `LICENSE-APACHE`。

## 0.1.0 — 2026-11-04

### 新增

- 中英文完整文档树：概览、安装、CLI、Provider、API、环境变量、架构、故障排查、往返翻译、集成。
- 根 README 覆盖中、英、俄三种语言，首屏按收益与读者会搜的词来写，Provider 链路放到后面解释。
- 两套测试：`tests/contract`（线格式与 Provider 目录不变量）、`tests/integration`（对 mock 服务器的 Provider 往返）。合计 245 个。
- Provider 并发竞速：`race_width`（默认 3）让最多三个尝试同时在飞，第一个成功者胜出，失败的空位由链中下一个补上。`--race N` 与 `race_width = 1` 恢复严格串行。
- `translatex roundtrip`（别名 `polish`）：经中转语言翻出再翻回，去掉机器味。默认中转为非中文用中文、中文用英文，经实测选定；`roundtrip_pivot`（配置）、`TRANSLATEX_ROUNDTRIP_PIVOT` 与 `--pivot` 可覆盖。
- 失败响应带上 `attempts` 数组，`CHAIN_EXHAUSTED` 不用重跑就能看到每一跳试了什么。
- npm 包（`npm install -g translatex`）按平台下载预编译二进制、覆盖五个目标的 tag 发布流水线，以及 Claude Code、Codex CLI、Gemini CLI、OpenCode、Cursor、Cline、Roo Code、Kilo Code、Continue、JetBrains AI、Zed、Aider、Qwen Code、Crush、Goose、DeepSeek Harness、MiMo Code、AtomCode、OpenClaw、Hermes Agent、Pi、Reasonix、ZCode、QwenPaw 的 CLI + skill 接入文档。

### 调整

- 所有示例统一为 camelCase（`targetLang`、`retryAfterSecs`、`suggestedAction`）。
- 冷却状态路径按代码实际情况写为 `~/.config/translatex/cache/`。
- 错误表补充 `PROVIDER_NOT_CONFIGURED` 与 `AUTO_DETECT_UNSUPPORTED`。
- `volcengine` 与 `papago` 只对外声明规范语言码；接口方言（`zh-Hant`、`zh-CN`）留在适配器内部。
- `reverso` 从自动链中排除：它在 TLS 握手阶段就失败，自动请求每次都白付一次尝试。显式指定或写进 `--fallback` 仍会尝试。
- Agent 接入统一为 CLI + skill；MCP 服务在 0.1.0 周期内移除。

### 修复

- `config.toml` 与 `TRANSLATEX_CHAIN` 中的 `chain` 现在生效；此前引擎始终使用编译期默认链。
- `--provider X --fallback A,B` 现在会真正回退到 fallback 列表。
- 保护片段打码不再把字节偏移当字符偏移，此前会破坏中文输入甚至 panic。
- 无 Key 的 Provider 不再进入冷却而从链中悄悄消失。

### 移除

- 未使用的 `iflytek` 适配器模块。该名字仍是 `KNOWN_PROVIDERS` 中指向 `iflyrec` 的别名，旧配置继续可用。

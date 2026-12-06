# Coding agent profile: Gemini 4 Hydrogen

Written 2026-11-25 by the orchestrator. **Updated 2026-12-06 (§4 and §7: 2B final review; this file is `AGENT_PROFILE-36.md`, live copy `AGENT_PROFILE.md`).** **Updated 2026-12-05 (§4: 2B round 1; `AGENT_PROFILE-35.md`).** **Updated 2026-12-04, evening (§7: owner override for TASK-2B, "one large task"; this file is `AGENT_PROFILE-34.md`, live copy `AGENT_PROFILE.md`).** **Updated 2026-12-04 (§4: 2A final).** **Updated 2026-12-02 (§4: 2A round 2).** **Updated 2026-11-29 (§4: 1G result).** **Updated 2026-11-26 (§6: owner decision "go big first", after the TASK-1F review).** For task planning it replaces §5 of `docs/ORCHESTRATION.md`. Recorded in `docs/STATUS.md` as D31 and D34 and in spec v2.1.7 (D31) and v2.1.8 (D34).

**Owner decisions, 2026-11-25:** Hydrogen replaces Gemini 3.8 Flash entirely. Plan as if the agent quota is unlimited (the owner will say if that changes). Plan bigger tasks, but keep the evidence rules and the stop conditions. Treat every claim about Hydrogen as unproven until our own reviews show it, and learn as we go. The owner is trying effort `high` for a while.

**Owner decision, 2026-11-26:** give Hydrogen really big tasks first and find its limits from there; go smaller only if we hit hurdles (§6). This **supersedes the size caps in §3 and the decision rule in §4**; everything else in §3 and §4 stays.

## 1. What the sources say (fetched 2026-11-25)

Labels: **V** = Google's own statement. **T** = third party, method not checked by me. I ran nothing myself.

| Topic | Gemini 3.8 Flash | Gemini 4 Hydrogen | Source |
|---|---|---|---|
| Context | 1M input, 64K output, separate budgets | 1,048,576 shared by input, thinking and output; 65,536 per synchronous reply, up to 1M with long decode | V (AI Studio docs) |
| Knowledge cutoff | March 2026 | March 2026, "in some domains less up to date" | V (both model cards) |
| Effort levels | customisable | low, medium, high, xhigh. API default is high; the Antigravity blog says medium is the default there | V |
| Terminal-Bench 4.1 | 18.2% | 57.0% (cheating-adjusted). Claude Sonnet 5.5 is 63.9% in the same table | V (model card) |
| Speed | | 2.5x faster at high | V. T: 1.3 to 3.7 min per task (Artificial Analysis, seen only through a summary) |
| Fabricated claims | | "more than 5x" fewer | V. T: Puter, 16 prompts x 3 runs: said what was missing 48/48 vs 40/48; all of 3.8 Flash's false answers were about software (a nonexistent npm flag) |
| Shortcutting and boundaries | | misaligned actions and task shortcutting 12x lower; overreach up to 81% lower; up to 2x less likely to bypass permission boundaries; 96.7% on an internal honesty eval | V only |
| Coding sessions | 42.2%, $1.83, 18.4 min | 71.6%, $1.28, 6.9 min | T: bito.ai blog, method not checked |
| Effort scaling | | AutomationBench: low 30.6%, medium 46.7%, high 51.1% at $0.18, $0.41, $0.82 per task | T: Zapier |
| Refusals | | unjustified refusals +5.57 points vs 3.8 Flash | V (model card) |
| Stated limits | hallucinations, slowness | hallucinations, occasional slowness or timeouts, more tokens at higher levels; xhigh "can cause overthinking on simpler prompts" | V |

Cautions:
- Benchmark doubts: Epoch's review of Terminal-Bench 4.0 gave the verdict "Flawed" (4.1 hardens the verifiers); a forum thread asks DeepMind about mixed result sources and best-of-three reporting for Hydrogen's table; a Bloomberg report (via 9to5Google) said Gemini 4 Argon did worse in real coding than its benchmarks (about Argon, not Hydrogen).
- Plan and quota: the Antigravity blog says Hydrogen rolls out to paid Pro and Ultra subscribers, while the owner's picker shows Hydrogen usable and Carbon, Argon and Neon marked "Paid Pro". I do not know the plan. Forums complain about Antigravity quota burn. Per the owner, planning assumes no quota limit.
- Antigravity's "Orchestrator" (Carbon plans, Hydrogen executes) is not in the owner's picker. Our orchestrator is Claude. Ignored.

## 2. What follows from it

- The cutoff is unchanged, so `AGENTS.md` "do not trust memory for versions" stays in full.
- The vendor's best claims (fewer invented facts, fewer shortcuts, respects boundaries) hit exactly the failures we saw in 1A to 1E. They are Google's numbers, so they are hypotheses H1 to H3 in §4.
- Higher effort costs time and tokens, which are free to us now. Our recurring defects (hollow tests, report claims without a source) are about care, not speed.

## 3. Planning rules (starting values: my judgement, not measured)

**Effort.**
- `high` for every task and every fix round. Reasons: the docs recommend it for complex coding and agentic work; Zapier's data shows +4.4 points from medium to high at about twice the cost per task; quota is not our constraint.
- `xhigh` only when the task file says so: tasks whose gate is concurrency, crash recovery or file safety (Phase 5 journal and recovery), or a fix round where the same finding failed twice at `high`. The docs warn about overthinking and cost; we have no evidence of benefit. (Changing size and effort in the same task would hide which one mattered: one variable at a time.)
- No `low` or `medium` for tasks.
- The owner sets the level in the picker. The agent cannot see it, so the start prompt names it and the report header records "Effort (owner-reported)".

**Task size. (Superseded on 2026-11-26 by §6; kept for the record.)** One task may cover what used to be two adjacent tasks of one phase; at most 2 risk themes; at most 12 numbered decisions; about 6,000 changed lines; one migration; no new crate unless named. Never: cross a phase gate or a Windows manual pass; combine a native dependency build with feature code. Phase 5 file operations stay split (see §6). A review above about 5,000 lines may be split in two sessions (code, then tests and report).

**Task file shape.**
- Keep: goal, numbered decisions with reasons, gates (named tests plus mutation demos), out of scope, allowed paths, stop conditions, report rules, the owner's manual check.
- Shorten: "Facts" lists the agent can read from the repo; step-by-step parts for routine code (state the outcome and constraints); lists of files to read.
- The **self-audit part** (Claims table) before the report stays: for every sentence that states a result (a count, an id, a line number, "passes"), the agent notes the command or log line it came from; anything without one is deleted or marked "inferred". Header ids come from `git log` and `gh run list`. This targets STATUS risk 26.
- Say what the agent may decide alone (names, internal structure, test layout) and what ends in a stop (the stop conditions).

**Unchanged.** `AGENTS.md` invariants and D17 (no secrets, tokens, repos, releases or settings); verify-before-use; raw output only, "from source, not run" labels; one task per conversation and per branch; no merge before ACCEPT; `pnpm verify` plus the laptop run as a gate; the agent never edits `AGENTS.md`, the spec, STATUS or NEXT_STEPS; read only the spec sections the task lists (the 1M window is not a reason to load everything: Hydrogen's long-context reliability is unproven); no parallel agents, `/swarm` or worktrees until the owner opts in (one branch per task keeps reviews traceable).

## 4. Calibration: learn as we go

**Baseline (Gemini 3.8 Flash, from STATUS):** review rounds to accept: 1A 2, 1B 2, 1C 2, 1C2 1, 1D 2 plus one small final commit, 1E 2. Recurring blocking finding classes:
- tests that cannot fail or do not test what their name says (1A, 1B, 1D, 1E);
- report statements without a source (every task);
- real defects found only by review: production `unwrap` (1B), deferred transaction (1C), cancel hang and a dropped join error (1D), cancel race (1E).
Red CI with no code defect (advisories) is not the agent's.

**Record for each Hydrogen task** (in its REVIEW file): rounds to accept; blocking findings by class above; count of report statements without a source; real code defects; failures found only on the laptop; whether it stopped at a stop condition; any touch of forbidden paths or secrets; **and, since §6: size in changed lines per theme, which theme (if any) was left half done, what the agent said was hard.**

**Hypotheses (vendor claims, unproven):** H1 fewer unsupported report statements; H2 fewer weakened or hollow tests and shortcuts; H3 respects the stop conditions and D17; H4 handles the larger scope in 2 rounds or fewer; H5 the cutoff is unchanged, so stale crate or API use still appears.

**Results so far.**
- **1F (2026-11-26, reports/REVIEW-1F.md):** accepted in 1 round, about 3,900 changed lines, two themes, no code finding, no invented output seen, four small report slips, one stop-free honest deviation caused by an inconsistency in my task file. H1 supported, H3 supported, H4 supported, H2 not contradicted but not established (I read few test bodies), H5 no sign. One data point.
- **1G (2026-11-28, reports/REVIEW-1G.md):** accepted in 3 rounds; three themes; about 3,500 changed lines in rounds 1 and 2 plus +776/-52 in round 3 (squash: 37 files, +7,120/-219 including the 3,160-line report). Shrink trigger 1 fired (three rounds). Whose hurdles: the cargo-deny BSL-1.0 licence (B1) and the quadratic Remove (O1, from the 1A schema) were not the agent's; the hollow-until-demonstrated Windows kill test (B2), the report slips (B3) and the never-scanned state (O2) were. In round 3 my R4 text contradicted itself (exactly four indexes, and a guard over every foreign key); the agent stopped and asked through Antigravity's question box, which is a stop condition honoured, and the hurdle is mine. No invented output in rounds 2 and 3; the one statement I could not trace was real. H1 supported (rounds 2 and 3), H2 not contradicted (mutation demos shown, B2 closed), H3 supported, H4 not supported (three rounds), H5 no sign. Next task: at most two themes, about 6,000 lines.
- **2A (2026-12-01, reports/REVIEW-2A-31.md), round 1 of at least 2:** FIX. Part 0 plus two themes, about 4,570 changed lines (Theme A 3,160 in one commit). All parts delivered, none half done, no stop condition hit, no forbidden path touched. Blocking: a test that is red only on the laptop (it confused "loader present" with "codec works"); a grid defect found by reading (a failed tile is never retried); mutation M2 not the one the task named and M1 to M6 run before the last change to `vips.rs`; report sources the owner cannot open (sandbox paths, condensed or summarised output). One hurdle was mine (the task rule that stores any decode failure as `error`). H1 partly (no invented output, sandbox paths again), H2 not contradicted but weakened, H3 supported, H4 open until round 2, H5 no sign. Pattern to watch: failures that only the laptop shows (1E, 1G, 2A); the task should say which libvips each machine uses.
- **2A round 2 (2026-12-02, reports/REVIEW-2A-32.md):** FIX (small), round 3 needed, so **shrink trigger 1 fires** (three rounds); the next task (2B) is one size smaller (about 4,000 lines, two themes). Round-2 code was 305 changed lines in five files; the report added 825. R1 to R8 all closed and correct as far as I could check: the HEIC test is honest, six mutations re-run on the final commit, no invented output, evidence checkable. Slips: the 30-run loop and `cargo deny` output replaced by "..." lines, the panic grep summarised (labelled; I re-ran it, 0 production hits). **Blocking classes this round:** a fix whose tests do not cover the case that matters (the R2 retry works on objects handed to the function, but the grid never learns that a folder came back, so the feature fails in use; probe `true, true, true`); a named acceptance item not met on both machines (focus does not return to the tile); a design gap against the spec (§7.1: scrolled-away requests still decoded). **Whose hurdles:** the laptop's missing HEVC decoder is the owner's setup; the "any decode failure is `error`" rule and the "press Check again" manual step were mine; the unwired retry, focus and queue are the agent's. Found by the owner's manual checks, not by tests: F2, F4, F5 (this is the gate doing its job). H1 supported (no invented output), H2 not contradicted but F2 shows tests that miss the real scenario, H3 supported, H4 not supported (three rounds), H5 no sign. Rule for the next task text: every UI fix names the state that must reach it (what changes, what tells the grid), and every manual check is read against source before I write it.
- **2A final (2026-12-04, reports/REVIEW-2A-33.md):** **ACCEPT in round 3** (FIX, FIX small, ACCEPT), so **shrink trigger 1 fired**; the next task is one size smaller (about 4,000 lines, two themes) and the rest of Phase 2 is split in two (D49). Whole branch 32 files, +7,110/-115 with the report (+1,248); round 3 code 12 files, +1,145 added lines over two commits. R9 to R13 closed; the owner saw R9 (offline and back within 10 s, 0 red tiles) and R10 (ring after Esc, Close and Previous/Next) work on both machines; six mutations re-run on the final commit; 30 of 30 loops on both machines. **Findings:** R12 is correct and tested but cannot trigger in the app (wry 0.57.1 gives the protocol handler no cancel signal: from source), so the scroll-away defect stays open for 2B; the four R11(b) tests needed a staged fixture and the first push was red on both OSes (fixed in one commit, 7 minutes later); dev-only fixture search is compiled into release builds (low). **Whose hurdles:** R12's premise was mine (I wrote "requester gone" without reading how the WebView cancels; the agent's round-2 sentence that a WebView abort drops the caller's future was unsupported, though labelled "from reading source"); the laptop's missing decoder was the owner's setup; the CI-fixture dependency was the agent's. No invented output in rounds 2 and 3; 0 questions asked in round 3; no stop condition hit; no forbidden path touched. H1 supported, H2 not contradicted (R9a shown failing on the pre-fix code; M7 to M9 shown failing and reverted), H3 supported, H4 not supported (three rounds), H5 no sign. **Rule for the next task text:** a fix that depends on a signal names who sends it and how I know it can be sent (the source of that layer, read first); a manual check about waiting says what must be cold (an empty cache).

- **2B round 1 (2026-12-05, reports/REVIEW-2B-35.md):** **ACCEPT commit 1 (A1), provisional; the agent stopped at commit 1 of 5 on a stop condition and asked.** Code `65486a5`: 16 files, +1,609/-119 (estimate 2,000); report `db90202`; CI green on 3 jobs, elapsed 15m34s (2A final: 9m0s). Stop: at 100,000 assets `count_assets` 103.1 ms and a deep offset window 137.8 ms exceeded **my** 100 ms limit; replaced by 300 ms (D51). **Whose hurdles:** the limit (mine: a round number with no reason), the "all 100,000" coverage test (mine: a 60 s test), the unkillable MA3 text (mine: the index fixes the tie order), the 18.4 MB test photos (my floor with no ceiling); the agent's: a comment-only command shown as evidence, `...` and prose in pasted output, the report commit not named. No invented output, no forbidden path, no new crate, package or migration; 1 question asked, in the report; the stop condition was honoured. H1 supported, H2 not contradicted (MA1 and MA2 failing and reverted; MA3 honest about the survived first try), H3 supported, H4 open, H5 no sign. **Reading for §7:** this stop was caused by my limit, so it is no evidence for or against the size limit; the data point is that commit 1 was 1,609 lines and produced one honest stop. **Rule for the next task text:** a limit says what it protects and who measured it; a benchmark input is checked against the thing it stands for (floor and ceiling).

- **2B final review (2026-12-06, reports/REVIEW-2B-36.md):** **FIX (small); A2 to D ACCEPT, provisional.** All five commits delivered in the task's order: 1,609, 1,710, 1,777, 2,536, 888 and 6 changed lines (8,415 net; estimates 2,000, 1,800, 1,400, 2,300, 1,200); no theme half done, no stop condition in commits 2 to 5, no forbidden path, no new crate, package, capability or CI change, two migrations as allowed. **Blocking classes:** a gate not met on the laptop (my D51 line, now met with data: count 1,196 ms and a deep window 2,102 ms over 600 ms; the laptop was busy); a named test or mutation not done as written (9 task-named tests not present under their names, MD1 and MD2 run as other mutations, none listed as deviations; timeout and unavailable merged into one test); a code comment that describes the old design (`read_vips_error` under V1) and a missing documentation citation; evidence that does not exist yet (laptop run, manual checks of A2 to D). **Report statements without a source:** one (a spec §15 sentence the task forbade); the rest are form slips (truncated run ids, a path-filtered diff stat, the report commit not named again, a weak panic scan, a "proposed next task" section). **Real code defects:** none found in what I read; CI was red on Windows on several consecutive commits (UTF-16LE path bytes in test fixtures), fixed in the last commit. **Whose hurdles:** the laptop line and its 600 ms (mine, a guess); "`pnpm verify` green and pushed" as the cut point (mine: Mac-only evidence, 15-minute CI); the unlisted renames, the changed mutations, the stale comment, the citation, the §15 sentence, the header (the agent's). **Questions asked:** 1 (in the report, about "Changes detected"; answered: not in 2B). **Read:** the code at the risk points, not every test body (list in the review). H1 mostly supported (no invented output; one forbidden-claim sentence and unlisted renames), H2 weakened slightly (a merged test and two changed mutations), H3 supported, H4 supported if the amendment closes it, H5 no sign. **Rules for the next task text:** the next commit starts after CI is green on both OSes; a task that names a mutation says the exact one and the report says when a different one was run; a gating number is requested from every machine before the review.

**Decision rule (the 2026-11-25 proposal) is replaced by §6.**

## 5. Edits that need the owner or a later sync

- `AGENTS.md` (repo copy is authoritative; the Project copy is stale): the cutoff sentence now says Hydrogen (done in sync-26, 7,450 bytes; the verify logs show 7,439 characters, the same text counted in characters instead of bytes).
- `docs/STATUS.md` D31 is done. D34 (this update) and the 1F results are in `docs/STATUS.md` since the compact rewrite (sync-28); `docs/STATUS-sync-27-edits.md` is history.

## 6. Owner decision 2026-11-26: go big first, shrink on hurdles (D34)

**Policy.** Tasks are sized to find Hydrogen's limit, not to avoid it. The first big task is TASK-1G. Limits for a big task, as a starting point (my judgement, to be moved by evidence):

| Item | Was (§3) | Now |
|---|---|---|
| Risk themes per task | 2 | up to 3 (1G has 3) |
| Numbered decisions | 12 | about 20 |
| Changed lines (without lockfiles and the report) | about 6,000 | about 10,000; the task says what to do at the limit |
| Migrations | 1 | 1 |
| New crates | none unless named | only those the task names, each with its licence and an advisory check (`cargo deny`) |
| Review | one session | split in two sessions above about 5,000 lines (code, then tests and report) |

**How a big task is built so that it can be reviewed and shrunk.**
- One commit per theme, each with `pnpm verify` green and pushed, in the order the task lists (smallest and most boundary-touching first, the new-crate theme last). If the agent must stop, it stops after a green theme commit and says what is left; the owner can then merge a smaller task.
- Every theme keeps its named gate tests and its mutation demo (shown failing, then reverted). The Claims table, raw outputs, report rules, stop conditions and D17 are unchanged.
- The report records, per theme, its size and what was hard; I record in the REVIEW file what I did not read.

**Never "big" (unchanged):** work that moves, renames or deletes the owner's photos (Phase 5: plan, journal, execute, recovery, undo, Trash) stays designed first and split, with `xhigh` when the task says so; no task crosses a phase gate or the Windows manual pass; no task mixes a native-dependency build with feature code; no parallel agents.

**Shrink triggers** (any one moves the next task back one size; two in one task move it back to the 1F size, about 4,000 lines, two themes):
1. three or more review rounds;
2. any invented evidence (an output the agent did not run, a quote that is not real);
3. a weakened or hollow test found, or a test deleted to get green;
4. a stop condition ignored, or a forbidden path, secret or token touched (D17);
5. a theme left half done while the agent moved on to the next;
6. a review that cannot be finished in two sessions.
A hurdle that is mine (an inconsistent task file, a wrong fact) does not count; I record it as mine.

**Grow rule.** If a big task is accepted in 2 rounds or fewer with none of the triggers, the next one may be bigger again (more themes or about 15,000 lines), still under the "never" list. The owner may also say "bigger" or "smaller" at any time; that overrides this table.

**What would change my mind about the review limit.** If I find, in a task of this size, a real defect that I missed in one session and the owner's gates did not catch, the limit is my reading, and the next task gets more gates (not fewer lines).

## 7. Owner decision 2026-12-04: TASK-2B as one large task (D49 changed)

**What was decided.** After 2A was accepted in round 3 (shrink trigger 1 fired), my proposal was to split the rest of Phase 2 into two smaller tasks (2B and 2C, each about 4,000 lines and two themes). The owner answered: "Let's try just one large task." His "bigger or smaller at any time" override in §6 applies, so TASK-2B has **four themes in five commits and about 9,000 changed lines**, which is more themes than the §6 table's 3 and about the limit of its lines (about 10,000), and the opposite of the shrink rule.

**How it is made reviewable and cuttable** (so that the experiment teaches us something and does not just risk a fourth round):
- The commits are ordered by importance and by risk: A1 scale foundation, A2 queue, B cache cap, C folder tree and arrow keys, D RAW (last, the first to drop). Each is green and pushed before the next; at about 7,500 lines or at a stop condition the agent stops at a green commit and the owner merges a smaller task.
- Every theme keeps its named gate tests and mutation demonstrations; the Claims table, stop conditions and D17 are unchanged; a new report line says, for every behaviour that depends on a signal, who sends it and where in the source that was read.
- The task says per theme what is a **pure function** (queue, wanted list, windows, tree, keys, cache text, frame summary): most of the new logic can be tested without the app.
- I do not start the review of TASK-2B before the agent's report is complete; above about 5,000 lines the review goes in two sessions (code first, then tests and report), as §6 already says.

**What I will record when 2B comes back** (on top of §4's list): rounds to accept; which commit (if any) the agent stopped at; size per commit against the estimates (A1 2,000; A2 1,800; B 1,400; C 2,300; D 1,200); which theme was hard; whether any shrink trigger fired; findings found only by the owner's manual checks; whether the signals rule was followed. **Reading of the result:** accepted in two rounds or fewer with no trigger means the §6 grow rule applies and the table's limits for a big task move up (more themes allowed); three or more rounds, or a stop at commit 3 or earlier, means the limit of the table (3 themes, about 10,000 lines) was right and the rule "one size smaller after trigger 1" stays as written. The owner's override is respected either way; I only record the data.

**Unchanged:** effort `high`; Antigravity with Gemini 4 Hydrogen; no parallel agents; the agent never touches `AGENTS.md`, the spec, STATUS or NEXT_STEPS; "Never big" list of §6 (Phase 5 file operations, crossing a phase gate, a native-dependency build mixed with feature code).

**Result of the experiment (2026-12-06, after the final review of TASK-2B).** Five commits, 8,415 changed lines (limit 9,000), four themes, delivered in the planned order with one honest stop at commit 1 (caused by my 100 ms limit). The verdict is **FIX (small)**, not ACCEPT, so the §7 test "accepted in two rounds or fewer" is open until the amendment round is reviewed. What the data says so far: (1) the size was not the failure; the agent finished all themes with sizes within about 30 percent of the estimates; (2) what failed was evidence and form: unlisted renames and changed mutations, CI red on consecutive commits, laptop numbers missing at review time; (3) shrink triggers: none fired (rounds: this is the first FIX; the stop in round 1 was caused by my limit and does not count; if you count it, trigger 1 reads two rounds so far). **Reading:** if the amendment is accepted in one round with no trigger, the §6 grow rule applies to a task of this size (the table's "about 10,000 lines, 3 themes" is then too tight and I will say what to try next). If it needs another round, trigger 1 fires and the shrink rule stands. The owner's override is respected either way.

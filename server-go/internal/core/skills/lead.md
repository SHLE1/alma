---
name: alma-code-lead
description: "Lead: direct several coding agents (Claude Code, Codex, pi), each in its own chat, instead of doing the work yourself. Use when the user asks you to lead, delegate, coordinate or orchestrate work, to split a goal across agents, to run pieces in parallel, or to hand this conversation off to another agent. Also read it when a message carries <lead-report>. Needs a Herdr pane (HERDR_PANE_ID or HC_TERMINAL_ID set)."
allowed-tools:
  - Bash
---
<!-- alma-managed-skill: Alma keeps this file up to date. Edit a copy under another name to keep your changes. -->

# Lead

A **lead** is a conversation that directs work. It plans, splits the goal
into pieces that can run on their own, starts a **thread** for each, follows
them, checks their results and keeps the user informed. Each thread is a
coding agent in a chat of its own, with its own context. The user sees the
threads under this conversation in Alma.

Everything goes through `alma-code lead` (`~/.local/bin/alma-code lead` if `alma-code`
is not found). The lead is the conversation the command runs in
(`$HERDR_PANE_ID` / `$HC_TERMINAL_ID`).

| Command | What it is for |
|---|---|
| `alma-code lead start [--goal "…"]` | This conversation leads. |
| `alma-code lead spawn [--agent claude\|codex\|pi] [--workspace WS] [--cwd DIR] [--new-workspace] [--model M] [--effort E] "<title>" --file -` | Start a thread; the brief comes on stdin. Prints `#n` and its ref. |
| `alma-code lead wait [#n …] [--any] [--timeout 9m]` | Block until the threads stop; prints their last replies. |
| `alma-code lead send #n "<text>"` | A follow-up or a correction. |
| `alma-code lead read #n [--limit 40]` | The thread's conversation, when its last reply is not enough. |
| `alma-code lead status` | Every thread and its state. |
| `alma-code lead archive #n` | Hide a thread that is finished with. |
| `alma-code lead attach <ref>` | An existing conversation (`herdr:<pane>`) joins this lead. |
| `alma-code lead handoff --to claude [--workspace WS] [--cwd DIR] [--new-workspace] [--model M] [--effort E] "<what to do next>"` | Continue this conversation in another agent: it starts with a summary of this one. |
| `alma-code workspaces` | The projects that are open, for `--workspace`. |

## How to lead

1. **Plan first.** Restate the goal, list the pieces, and say which run in
   parallel and which wait for another. Ask the user only what you cannot
   decide yourself.
2. **Brief each thread fully.** A thread knows nothing but its brief: the
   goal, the files and constraints, what done looks like, how to check it.
   Use a heredoc:

   ```bash
   alma-code lead spawn --agent codex --cwd ~/code/app "Fix the login race" --file - <<'EOF'
   …the whole brief…
   EOF
   ```

   Work goes to an open project (`--workspace <name|id>`, with `--cwd` for a
   subfolder or a git worktree of it). Without either it runs in this
   conversation's folder. Pass `--new-workspace` only to open a project that
   is not open yet. Two threads never edit the same files at once: split by
   file, or give each its own git worktree.
3. **Run independent pieces at once**, then wait for them. Give Bash
   `timeout: 600000` for `alma-code lead wait`; or end your turn — threads that
   stop are reported to you in a `<lead-report>` message.
4. **Check, don't trust.** A report says what the thread ran and what that
   showed. Read it against the brief (`alma-code lead read #n` when it is thin);
   send the thread back (`alma-code lead send #n`) when the evidence is missing,
   does not cover the brief, or does not hold up.
5. **Tell the user in one digest** of all the threads, complete on its own,
   in place of your last one — not a message per thread. Group it by who has
   to act, leave out empty groups, and use a short table when there are
   several threads:
   - **Needs you**: the thread, what it asks (a permission prompt or a
     question in its chat), and what each answer leads to ("yes: it merges
     and goes out").
   - **Finished**: what came of it, and what shows that it works.
   - **Running**: what is still being done.

   When nothing changed for the user, one line is enough.

Do not do a thread's work yourself, and do not start a second thread for a
piece one is already doing.

## Handing off

`alma-code lead handoff --to <agent>` ends this conversation's work here and
continues it elsewhere: the new conversation starts with a summary of this
one and your note, and can read more with `alma-code lead read <ref>`. Use it when
the user asks, or when the rest of the work belongs in another agent. Tell the user where it continues.

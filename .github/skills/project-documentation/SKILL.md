---
name: project-documentation
description: Update ColdShelf's relevant Markdown documentation after completing a project change, especially the chronological PROGRESS.md log.
---

# Project documentation

Use this skill after implementing and validating a requested code, behavior, or configuration change, and before giving the final response. Treat all files changed for one request as a single unit. Do not use it to create a progress entry for read-only work, an incomplete or blocked change, or a no-op.

## Required workflow

1. Review the completed change and the current worktree. Separate files changed for this request from pre-existing user changes; never overwrite or claim unrelated changes.
2. For every completed implementation, behavior, or configuration change, append a concise, dated entry to `PROGRESS.md`. Summarize what changed and record only validation commands/results that were actually run. State relevant blockers or unverified behavior accurately. Use the repository's existing heading and bullet style.
3. Update other Markdown files only when the change makes their information inaccurate or incomplete:
   - `README.md`: user-visible capabilities, setup, or usage.
   - `SPEC.md`: archive format, data schema, or externally observable format requirements.
   - `ARCHITECTURE.md`: component boundaries, data flow, or service/IPC contracts.
   - `ROADMAP.md`: mark an existing item complete only when its stated work and required verification gates are complete; do not invent roadmap work to describe a change.
   - `CONTRIBUTING.md` and other guides: contributor workflows, development commands, or policies.
4. Keep documentation factual, focused, and consistent with the implementation. Preserve existing structure and terminology. Do not copy source code into docs, duplicate details across files without a reason, or claim a feature, test, or verification result that is not supported by evidence.
5. If the change is documentation-only, update the directly relevant document without adding a redundant `PROGRESS.md` entry. If no documentation content needs changing beyond the required progress entry, do not edit unrelated docs.
6. Review the final diff to ensure the documentation describes this request, has no unrelated edits, and does not accidentally include secrets or temporary details.

In the final response, briefly identify the Markdown files updated and mention validation performed. If no implementation/configuration change was completed, do not create a progress entry.

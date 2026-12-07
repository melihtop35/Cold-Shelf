---
name: project-versioning
description: Update the ColdShelf project version once after completing a user's requested project change, choosing patch or minor according to its impact.
---

# Project versioning

Apply this workflow when a user's requested project change has been fully implemented and validated. It applies to code, configuration, tooling, documentation, and agent instruction changes, not just application features.

1. Treat the entire requested update as one unit, regardless of the number of files, tools, agent runs, subtasks, or retries. Do not bump for progress, an incomplete or blocked request, an investigation or answer with no project changes, or a no-op. Respect an explicit user request not to bump or to defer the bump.
2. Inspect the worktree and existing version changes before bumping. Preserve unrelated user changes. If this request already updated the shared version, do not increment it again; if pre-existing version edits make it unclear whether a new bump is appropriate, ask the user instead of overwriting them.
3. Choose the highest impact of the completed changes:
   - **Patch:** fixes and maintenance, including refactoring without significant new functionality, documentation, configuration, tooling, and agent instructions.
   - **Minor:** meaningful new functionality or a substantial user-visible capability or improvement.
   - If the user specifies patch or minor, honor that choice. For a breaking change or an explicit major version request, ask the user how to version it rather than choosing a major bump automatically.
4. From the repository root, run exactly one of `npm run version:patch` or `npm run version:minor`. These commands synchronize `package.json`, `package-lock.json`, the Rust workspace and its lockfile, and `src-tauri/tauri.conf.json`. Do not hand-edit versions as a substitute or create a commit or tag.
5. If the command fails, do not report success or hide the error. Resolve the cause without overwriting unrelated changes, or report the blocker. Verify the resulting version changes and report the old version, new version, and bump type in the final response.

Run the bump after the requested work and its relevant checks have succeeded, before the final response. If further changes are needed to complete the same request, do not bump again. A later, separate completed user request is a new unit of work.

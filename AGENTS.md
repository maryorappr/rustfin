# Rustfin Git workflow

Delegate Git and GitHub work to a dedicated Git agent. The manager coordinates
development, testing and QA and gives the Git agent the validation results.

1. Check the remote default branch and working tree. Start each change on a
   focused branch from the current base, or reuse the matching open PR branch.
2. Before every commit, review the complete staged diff, including new files.
   Check scope, secrets, generated files, tests and documentation. Resolve any
   findings with the responsible agent before committing.
3. Verify the remote and branch before pushing. Push the reviewed branch and
   open or update its pull request against the intended base (normally `main`).
4. Track checks and review feedback on the PR. Apply the same review to each
   follow-up commit. Report the PR link and any outstanding failures.

Keep merges and release tags separate from routine branch pushes. Only merge
or tag when the user requests it.

## GitHub issues

When reading, creating or updating GitHub issues, follow
[the github-issues skill](.claude/skills/github-issues/SKILL.md).

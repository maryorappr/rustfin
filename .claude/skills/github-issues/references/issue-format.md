# Issue format

## Title

```
[Bug|Feature|Task][Priority][Effort] One sentence saying what is wrong or what should change
```

- `[Bug][P1][Low] Login button does nothing on mobile`
- `[Feature][P2][Medium] Export the report as CSV`
- `[Task][P1][Low] Set up the database and a staging environment`

Name the thing and the problem. Avoid titles like "Fix login" or "Improvements".

## Type

| Type | Use for | Label |
|---|---|---|
| Bug | Something that exists is broken, misleading or inconsistent | `bug` |
| Feature | Something new or better that a user will notice | `enhancement` |
| Task | Work needed to build or run the project that a user won't see directly: setup, research, design, decisions, tests, maintenance | `task` |

To choose: is something that exists broken? **Bug**. Will a user notice something new or better? **Feature**. Otherwise, **Task**. In a new project, most early issues are Tasks.

## Priority

| Priority | Meaning |
|---|---|
| P0 | Service down, data loss or security problem. Drop other work |
| P1 | Main task blocked or many people affected. Do next |
| P2 | Real problem with a workaround, or planned work. Schedule it |
| P3 | Small problem. Do when there is time |
| P4 | Idea or nice to have |

Suggest a priority with a reason. If the reporter already set one, keep it and comment if you disagree.

## Effort

| Effort | Meaning |
|---|---|
| Low | One small, well understood change |
| Medium | Several files or some investigation |
| High | Changes data or interfaces, or needs other people |

Leave effort out of the title if it isn't known yet. Add it when someone picks up the issue.

## Labels

```bash
gh label create bug --color d73a4a --description "Something isn't working"
gh label create enhancement --color a2eeef --description "New feature or improvement"
gh label create task --color 5319e7 --description "Setup, research, design or maintenance"
gh label create P0 --color b60205 --description "Drop other work"
gh label create P1 --color d93f0b --description "Do next"
gh label create P2 --color fbca04 --description "Schedule it"
gh label create P3 --color c2e0c6 --description "When there is time"
gh label create P4 --color ededed --description "Nice to have"
gh label create in-progress --color 1d76db --description "Someone is working on it"
```

New GitHub repositories usually have `bug` and `enhancement` already. Create only the missing ones.

## Where information goes

| Information | Place |
|---|---|
| What the issue is and how to tell it is done | Body |
| Who owns it | Assignee |
| Type, priority, in progress | Labels |
| Project phase | Milestone |
| What must be finished first | `Blocked by #3` in the body |
| Progress, delays, decisions, solution | Comments |

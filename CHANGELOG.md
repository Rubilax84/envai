# Changelog

## Unreleased

### Added

- `envai recall --set on` also adds a `SubagentStart` hook. A subagent starts
  with up to five entries of this folder's past sessions closest to its task,
  each under its `--show` address. The task is read from the parent's waiting
  Agent call. The parent's own transcript, entries younger than five minutes,
  and entries holding too little of the task's rarer words are left out. The
  search gives up after 2.5 s and never fails the start.

### Changed

- `envai recall --tune` asks `python3.13` what it is before anything else,
  and refuses any build but CPython 3.13 on Apple silicon (arm64), the only
  one its pinned wheels exist for. Before, such a build failed inside pip.
- The crate builds on Linux without dead-code warnings: the recall@5 check and
  the tune package path are compiled only where they run.

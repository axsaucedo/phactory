# What ran through ph heavy

The question: how long do builds and tests wait, how long do they run, how many end red, and why?

What was there already:

- ph's log has a line for each command of an agent, with its program and one time. The time holds the wait in `ph heavy` and the run together, and there is no exit code, folder or commit.
- `ph heavy` keeps a ticket for each that waits and locks for those that run. Both are gone when it ends.

What others built:

- [Buildkite's job API](https://buildkite.com/docs/apis/rest-api/jobs) gives each job the times at which it was runnable, started and finished. Taken: the same 3 times.
- [The metrics of Bazel's CI](https://bazel.googlesource.com/continuous-integration/+/master/metrics/metrics/common.go) count the wait as started minus runnable, and the run as finished minus started. Taken: the same sums, so the wait never hides in the run.
- [Task Spooler](https://manpages.ubuntu.com/manpages/focal/man1/tsp.1.html) lists what waits, runs and is finished in one list, and exits as the command does. Taken: one list for all three.

None of the pages that were read has a reason for a red run in the words of whoever started it. That part is ours.

The decision is in `adrs/agents.md`, under "What ran". Nothing was measured for it yet: the first day's file will show whether 4 MB is enough for some weeks.

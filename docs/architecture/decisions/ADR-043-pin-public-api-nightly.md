# ADR-043 Pin the nightly used by the public-API check (FF-22)

Status: Accepted (user, 2026-11-30)

Date: 2026-11-30

Related documents: [fitness-functions.md](../fitness-functions.md), [phase-6d-exit-report.md](../../roadmap/phase-6d-exit-report.md) (section 7, the first attempt), [ADR-015](ADR-015-dependency-license-policy.md)

## Context

FF-22 (Important) compares the public API of nine library crates with the snapshots in `architecture/public-api/`. The weekly job runs `cargo public-api` 0.52.0 on the latest nightly. That job failed in all four scheduled runs since 2026-11-09 (runs #2 to #4 of the weekly workflow).

The cause was found on 2026-11-30 by running the job locally:

- With `nightly-2026-10-31` all nine snapshots match the code exactly (0 differing lines).
- With the nightly of 2026-11-29 (rustc 1.102.0-nightly) every crate shows extra lines. In `mc-score`, 153 lines are added and 97 are changed. All of them are `impl` lines of auto traits (`Send`, `Sync`, `Unpin`, `Freeze`, `UnwindSafe`, and the new `Forget` and `Move`), written with new `where` clauses.
- `cargo-public-api` 0.52.0 is the latest release, so no newer tool version fixes it. `--simplified` is meant to omit auto-trait impls but does not recognise the new form.

On 2026-11-11 the user chose to keep the nightly unpinned, because pinning needs FF-20 (which checks the literal command `cargo +nightly public-api` in the workflow) to change in the same commit, and that needs an ADR. On 2026-11-30 the user chose to pin, after comparing it with filtering the auto-trait lines.

## Decision

1. The `public-api` job of `.github/workflows/weekly.yml` installs `nightly-2026-10-31` (`--profile minimal`) and runs `cargo +nightly-2026-10-31 public-api`. Nothing else in the job changes: same crates, same `--simplified`, same diff against the snapshots, same failure on a tool error.
2. FF-20 (`xtask/src/fitness/inventory.rs`, check `workflow:public-api`) now looks for the literal `cargo +nightly-2026-10-31 public-api`. It is the only change to FF-20. The fuzz jobs keep `cargo +nightly` (they are green and do not depend on rustdoc output), and `workflow:fuzz` is unchanged.
3. The snapshots are not changed. They already equal the output of the pinned nightly.
4. The pin is raised only with a reason: a newer `cargo-public-api` release that supports a newer nightly, or a language feature the code needs. A raise changes the date in `weekly.yml`, the literal in `inventory.rs` and, if the output changes, the snapshots, in one commit with this ADR amended. A raise is checked locally first: run the job's loop and expect 0 differing lines, or only additions that the reviewer accepts.

## Alternatives

- **Filter the auto-trait lines out of the output.** Rejected. Auto traits are part of a public type's contract: a type that stops being `Send` or `Sync` is a breaking change, and a filter would hide exactly that. The nightly also changes other details (item order, formatting), so the filter would need repairs again. It adds code to the workflow that FF-20 would have to cover.
- **Leave the job red.** Rejected. A check that always fails gives no signal, and a real API change would go unseen.
- **Pin the tool and the nightly in `rust-toolchain.toml`.** Rejected. The project toolchain is stable 1.98.0, and the nightly is only for this job.

## Trade-offs

The pin must be raised by hand, and nobody is told when the nightly ages (the `freshness` job covers crates, not toolchains). The risk is small: the job is Important, not Critical, it does not block merges, and the pinned nightly stays installable for a long time through rustup's dated channels. In return the check is reproducible and fails only for a real API change.

## Consequences

- `weekly.yml`, `inventory.rs` and `fitness-functions.md` change with the trailer `Architecture-Change: ADR-043`.
- The next scheduled run (or a manual "Run workflow" on `main`) should be green for `public-api`. Until it runs on Linux and Windows runners, this is verified only locally.
- `phase-6d-exit-report.md` keeps its text. It records the decision of 2026-11-11, which this ADR replaces.

## Related fitness functions

FF-22 (public API), FF-20 (inventory of checks), FF-19 (trailers).

## Reconsideration conditions

`cargo-public-api` gains support for the newer rustdoc output (raise the pin), or `cargo-semver-checks` or a stable rustdoc JSON replaces the nightly dependency.

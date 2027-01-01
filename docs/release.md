# Release of a version

A version says which programs of this repository and which panel of `cave-portal` belong together. The workflow
`release` (`.github/workflows/release.yml`) makes one after each change of `main`. It also looks every night, and makes
one when there is a new panel, when the change of the day has not become a version yet, or when the last version is
older than 20 days. A version becomes public only when all of it is well, and it is never changed afterwards.

**Nothing is public yet.** That begins when the owner sets the variable `VERSIONS_GO_OUT` of this repository to `yes`.
Until then each run of `main` ends with the trial of both parts together, and nothing is signed.

## What is in it

A version is the release `version-NUMBER` at its commit, a pre-release with five files:

| File | What it is |
| --- | --- |
| `version.json` | the list that says what belongs together, and what the checks have looked at |
| `programs.tar.gz` | exactly `house` and `hue-reader`, both 0755, no folder, sorted names, owner and group 0, the time of the commit, gzip without name and time |
| `programs.cdx.json` | all packages out of both `Cargo.lock` files |
| `panel.tar.gz` | the newest panel that `main` of `cave-portal` has built and signed, byte for byte |
| `SHA256SUMS` | SHA-256 over the other four, by hand: `sha256sum --check SHA256SUMS` |

## How it is made

1. **`build`** installs both locked Rust toolchains and builds each program once with `cargo build --locked --release`,
   with the whole commit as `HOUSE_VERSION`. Only `libgcc_s.so.1`, `libc.so.6`, `libm.so.6` and `ld-linux-x86-64.so.2`
   are allowed, with no GLIBC symbol above 2.41. The `house` check uses `--real-clock`; `hue-reader` must say one
   sentence and exit 1. This happens for every pull request too, and all the rest only in `main`.
2. **`version`** takes the newest panel and asks GitHub which checks `main` wants, in both repositories, and which jobs
   have looked at exactly this commit when it was in `main`. It waits for them, an hour at most. So **every check that
   `main` asks for has to run after a push to `main` too.** When one is missing or not green, there is no version. In a
   night without anything new the run ends here, and it is green.
3. **`together`** puts both archives onto a machine as `deploy/README.md` says it. Then the first person of an invented
   home gets in with this panel, in a real browser and with a played passkey, and has to see the rooms.
4. **`sign`** signs all five files together, and the programs once more with their list of packages. GitHub signs, for
   exactly this run, and no key lies anywhere.
5. **`as-at-home`** looks at the signatures with the same program that the machine at home has.
6. **`publish`** is the step `publish-build` that all repositories share in
   [LordGnomish/.github](https://github.com/LordGnomish/.github). It puts the five files into a draft, fetches them
   again, compares every byte, the tag and both signatures, and only then makes it public.

## The number

The number of a version is the number of the run of this workflow. So it grows, and it has gaps, because a pull request
is a run too. **It begins again at 1 when the file of the workflow gets another name. So the file keeps its name.** If
that ever has to change, `epoch` in `deploy/parts.json` has to be one more in the same change, and the owner signs a new
`trust.json` with this epoch and this name. Without that there is no new version, and no machine takes one. And a number
that is public already is never used again, so some of the first runs then end without a version. `machine` in
`parts.json` says with which forms of the machine the programs work.

## How to look at it yourself

    gh release download version-NUMBER --repo LordGnomish/cave-smart-home --dir version
    cd version && sha256sum --check SHA256SUMS
    gh attestation verify version.json --repo LordGnomish/cave-smart-home \
      --cert-identity https://github.com/LordGnomish/cave-smart-home/.github/workflows/release.yml@refs/heads/main \
      --source-ref refs/heads/main --deny-self-hosted-runners

## Nothing gets into a home by this

A version that is public runs nowhere yet. A machine takes it only when an auditor has said yes to exactly this
`version.json`, and when the owner has said yes at the machine. [From a merge to the running
house](from-merge-to-house.md) shows the whole way, with each file and what stops it.

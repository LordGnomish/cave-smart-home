# Release of the programs

Every pull request and every push to `main` builds `house` and `hue-reader` out of
exactly that commit, tries them, and keeps them for seven days with the run.

**Nothing is published yet.** What becomes public has to be looked at before it is
public, also when the run stops halfway or an answer gets lost. All repositories
share one step for that, `publish-build` in
[LordGnomish/.github](https://github.com/LordGnomish/.github), and it is not
finished. When it is, this workflow uses it, and what stands below about the
release and the signature becomes true. Nothing is deployed by it either.

## What is built

`release` (`.github/workflows/release.yml`) installs both locked Rust toolchains
and builds each program once with `cargo build --locked --release`, with the
whole commit as `HOUSE_VERSION`. Only `libgcc_s.so.1`, `libc.so.6`, `libm.so.6`
and `ld-linux-x86-64.so.2` are allowed, with no GLIBC symbol above 2.41. The
`house` check uses `--real-clock`; `hue-reader` must say one sentence and exit 1.

- `programs.tar.gz`: exactly `house` and `hue-reader`, both 0755, no folder,
  sorted names, owner and group 0, the time of the commit, gzip without name
  and time.
- `programs.cdx.json`: all packages out of both `Cargo.lock` files.
- `SHA256SUMS`: SHA-256 over both, by hand: `sha256sum --check SHA256SUMS`.

The release will be the tag `build-<the 40 signs of the commit>` at that commit,
a pre-release with the three files. A tag that is there already changes nothing.
The three files, the commit of the tag and both signatures are compared before the
release becomes public. A pull request does everything but signing and publishing.

## What the signature will say

In the run of `release` on `refs/heads/main`, `actions/attest` will sign
`programs.tar.gz` twice: once as what was built (this repository, this
workflow, this branch, this commit), once with `programs.cdx.json` as the
package list. Take the files from the release `build-<commit>` and check:

    gh attestation verify programs.tar.gz \
      --repo LordGnomish/cave-smart-home \
      --signer-workflow LordGnomish/cave-smart-home/.github/workflows/release.yml \
      --source-ref refs/heads/main \
      --source-digest THE_COMMIT

## Nothing gets into the home by this

The programs get into the home only when somebody changes the plan of the home
to name the commit and its checksum, and the owner of the home says yes.

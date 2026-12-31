# A game on GitHub

## Checking a game on GitHub

If your game is in a GitHub repository, GitHub can check it on every pull
request, and release its new versions. Run this in the project's folder, whether
the project is new or not:

```sh
nekomata init --github
```

It writes `.github/workflows/check.yml`, with the job below and the one of
[Releasing a game on GitHub](#releasing-a-game-on-github), and
`.nekomata-version`, with the version of Nekomata you run (not from a development
build). Both are yours to edit: nothing overwrites them, and a file that is
already there is skipped. A game that another workflow of yours checks gets no
second one, and a game that releases itself with `gh release create` gets the
check job alone. If the version in `main.lua` is missing, isn't three numbers, or
is a finished one that the first push would release, it says so.

GitHub only reads workflows at the root of a repository. In a subfolder of one,
`init --github` writes neither file: add the workflow at the root by hand, with
the `folder` setting below.

To write it by hand, add `.github/workflows/check.yml`:

```yaml
name: check
on:
  pull_request:
  push:
    branches: [main]
permissions:
  contents: read
jobs:
  check:
    uses: nekomata-engine/nekomata/.github/workflows/game-check.yml@main
```

It installs Nekomata, runs `./run_tests.sh` if your repository has one, then
`nekomata check` on the game. The version it installs is the one in a file named
`.nekomata-version`, such as `4.2.0`, or the latest release without that file.
Change that version when you update Nekomata.

Two settings go under `with:`, below `uses:`, when you need them:

```yaml
    with:
      folder: game
      more: |
        nekomata check --frames 1500 play_through.lua
        nekomata check sounds
```

- `folder` is where `main.lua`, `run_tests.sh` and `.nekomata-version` are, if
  they aren't at the root of the repository.
- `more` is more commands to run, one per line, from that folder.

## Releasing a game on GitHub

GitHub can also release your game: when you merge a new version number, it tags
that commit and publishes a release. Write the version in your code, on a line
such as `VERSION = "1.2.3"`. A new project starts with `0.1.0-dev` in `main.lua`,
which isn't released: drop `-dev` when the version is finished.

`nekomata init --github` writes the job that does it. If you have a
`.github/workflows/check.yml` without it, add it there. `needs` is the name of
the job that checks the game:

```yaml
  release:
    needs: check
    permissions:
      contents: write
    uses: nekomata-engine/nekomata/.github/workflows/game-release.yml@main
    with:
      version_file: main.lua
```

It runs after the `check` job, so a version that fails its checks isn't released.
On a pull request it releases nothing and says in its summary what a merge would
release. On the main branch it releases the version if `v1.2.3` isn't a tag yet,
so the first merge after you add the job releases the version you have now, unless
you have tagged it.

- `version_file` is the file with the version. The first `version = "1.2.3"` in it
  counts, in capitals or not. Without this setting, it is `main.lua`.
  A version such as `1.3.0-dev` is never released.
- `name` goes before the version in the release's title. Without it, that is the
  repository's name.
- `notes` is the folder of your release notes, `docs/releases` unless you set it.
  For version 1.2.3 it reads `1.2.3.md` there. Without that file, the notes are
  GitHub's list of the pull requests merged since the last release.

The release has your code but no builds: `nekomata export` makes those.

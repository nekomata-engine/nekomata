# A game on GitHub

If your game is in a GitHub repository, GitHub can check it on every pull request, and
release its new versions. Run this in the project's folder, whether the project is new
or not:

```sh
nekomata init --github
```

Then commit the files it wrote, and push. The next pull request has a check that fails
when the game has a script error.

It writes two files. Both are yours to edit: nothing overwrites them, and a file that
is already there is skipped.

- `.github/workflows/check.yml` has two jobs: [one that checks the
  game](#checking-a-game-on-github) and [one that releases
  it](#releasing-a-game-on-github).
- `.nekomata-version` has the version of Nekomata you run. A development build doesn't
  write it.

Some projects get less:

- A game that another workflow of yours checks gets no second one.
- A game that releases itself with `gh release create` gets the check job alone.
- In a subfolder of a repository, `init --github` writes neither file, because GitHub
  only reads workflows at the root. Add the workflow at the root by hand, with the
  `folder` setting below.

It also tells you when the version in `main.lua` is missing, isn't three numbers, or is
a finished one that the first push would release.

## Checking a game on GitHub

This is the check job. To write it by hand, add `.github/workflows/check.yml`:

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

It installs Nekomata, runs `./run_tests.sh` if your repository has one, then runs
[`nekomata check`](project-layout.md#checking-for-script-errors) on the game. It
installs the version in `.nekomata-version`, such as `4.2.0`, or the latest release
without that file. Change that version when you update Nekomata.

Two settings go under `with:`, below `uses:`, when you need them:

```yaml
    with:
      folder: game
      more: |
        nekomata check --frames 1500 play_through.lua
        nekomata check sounds
```

- `folder` is where `main.lua`, `run_tests.sh` and `.nekomata-version` are, if they
  aren't at the root of the repository.
- `more` is more commands to run, one per line, from that folder.

## Releasing a game on GitHub

When you merge a new version number, the release job tags that commit and publishes a
release:

1. Write the version in your code, on a line such as `VERSION = "1.2.3"`. A new project
   starts with `0.1.0-dev` in `main.lua`. A version with a dash, such as `1.3.0-dev`, is never
   released.
2. When the version is finished, drop `-dev` and merge.

If you have a `.github/workflows/check.yml` without the job, add it there. `needs` is the
name of the job that checks the game:

```yaml
  release:
    needs: check
    permissions:
      contents: write
    uses: nekomata-engine/nekomata/.github/workflows/game-release.yml@main
    with:
      version_file: main.lua
```

It runs after the `check` job, so a version that fails its checks isn't released. On a
pull request it releases nothing, and says in its summary what a merge would release. On
the main branch it releases the version if there is no tag for it yet, such as `v1.2.3`.
So the first merge after you add the job releases the version you have now, unless you
have tagged it.

- `version_file` is the file with the version, `main.lua` unless you set it. The first
  `version = "1.2.3"` in it counts, in capitals or not.
- `name` goes before the version in the release's title. Without it, that is the
  repository's name.
- `notes` is the folder of your release notes, `docs/releases` unless you set it. For
  version 1.2.3 it reads `1.2.3.md` there. Without that file, the notes are GitHub's list
  of the pull requests merged since the last release.

The release has your code but no builds. [`nekomata export`](export.md) makes those.

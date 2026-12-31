<img alt="Nekomata Engine logo - Rapid 2D Prototyping" src="https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/card-logo.png" />

# Nekomata - Simple 2D Game Engine for Rapid Prototyping

Nekomata is a 2D game engine for making pixel art games in **Lua** 5.5. It features
live reload, single-command cross-platform export, and a pause menu with input
remapping built in.

**Links:** [GitHub](https://github.com/nekomata-engine/nekomata)

## Start

- [Getting started](manual/getting-started.md): How to install Nekomata, create a project and update it.
- [Project layout](manual/project-layout.md): The files and folders of a project, and the commands.
- [The game loop and `_config`](manual/game-loop.md): The callbacks, the game's settings, the window, and Nekomata's additions to Lua.
- [Live reload](manual/live-reload.md): How to write scripts that reload without breaking, and what a reset does.
- [Code editors](manual/code-editors.md): Script errors, asset names and pictures in Zed, VS Code, Neovim and others.
- [Coding agents](manual/coding-agents.md): Using coding agents as a coach or to write code.
- [A game on GitHub](manual/github.md): Checking a game on each pull request, and releasing its new versions.
- [Coming from Pico-8](manual/from-pico-8.md): Pico-8's functions in Nekomata, and what is different.

## Draw

- [Graphics](manual/graphics.md): Shapes, sprites, images, text and the camera, with `gfx`.
- [Palettes](manual/palettes.md): Your own colors, and recoloring the art.
- [Fonts](manual/fonts.md): Using your own font for the game's text.
- [3D](manual/3d.md): Drawing simple 3D with `gfx.tri_batch`.
- [Animation](manual/animation.md): Playing sprite animations, with `anim`.
- [Effects](manual/effects.md): Hitstop, screen shake, flash and slow-mo, with `effect`.
- [Shaders](manual/shaders.md): Changing the finished picture with GLSL.

## Sound

- [Synth](manual/synth.md): Playing sounds with `synth`: instruments, modulators and tone.
- [Models](manual/models.md): The sound sources of the synth, one by one.
- [Speech and DX7 voices](manual/speech-and-dx7.md): Speaking words, and playing and writing DX7 voices.
- [Samples](manual/samples.md): Playing `.wav` files from `sfx/`.
- [Reverb, delay and pan](manual/reverb-delay-pan.md): Placing sounds in a room, and the settings of the reverb and the delay.
- [Songs](manual/songs.md): Writing and playing music with `song`: rows, chains and phrases.
- [Step commands](manual/step-commands.md): Slides, arpeggios, repeats and other changes to a song's steps.
- [Music files](manual/sound-files.md): Playing music files from `music/`, with `music`.

## Play

- [Input](manual/input.md): Actions, sticks, several players and key bindings, with `input`.
- [Mouse, touch and keyboard](manual/mouse-touch-keyboard.md): Reading the mouse, fingers on the screen and single keys.
- [Helpers (`util`)](manual/util.md): Math, easing, vectors, collisions, menus, timers and state machines.
- [Saves and menu](manual/saves-and-menu.md): Save data, pause menu rows, fullscreen and platform info, with `neko`.
- [Game data](manual/game-data.md): Loading levels and dialogs from JSON and text files.
- [Connections](manual/connections.md): Talking to a server over WebSocket, with `net`.

## Tools

- [Tools window](manual/tools.md): Opening the tools window, its keys and encoders, the saves and sends tabs, and other tools to use.
- [Instrument editor](manual/instrument-editor.md): Making instruments by ear, and bouncing them to `.wav` files.
- [Song editor](manual/song-editor.md): Writing songs, and bouncing them to `.wav` files.
- [Art editors](manual/art-editors.md): The palette, sheet and animation editors.

## Ship

- [Debugging and shortcuts](manual/debugging.md): Finding errors, measuring speed, and the keys that work in every game.
- [Export](manual/export.md): Making the builds players download, for desktop and the web.
- [Android](manual/android.md): Exporting an APK, trying it on a phone and signing it.
- [Credits and license](manual/credits-and-license.md): You can sell your games. What to include with them.

## Look up

- [Cheatsheet](manual/cheatsheet.md): Every function, constant and option in one list.
- [Migrating old projects](manual/migrating.md): Bringing files from older versions up to date.

## Examples

[View the examples on GitHub.](https://github.com/nekomata-engine/nekomata/tree/main/examples)

There are a variety of examples exercising the full Nekomata API that you can
browse and adapt.

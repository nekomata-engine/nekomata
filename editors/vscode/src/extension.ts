// Nekomata's **editor plug-in** for VS Code: it starts `nekomata lsp` and
// runs the CLI's commands in the terminal. The engine does the rest (ADR 0042).

import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import {
  commands,
  env,
  ProcessExecution,
  Task,
  type TextDocument,
  tasks,
  TaskScope,
  Uri,
  window,
  workspace,
  type ExtensionContext,
} from "vscode";
import { DidChangeConfigurationNotification, LanguageClient } from "vscode-languageclient/node";

const INSTALL_URL = "https://github.com/nekomata-engine/nekomata#install";

/** The language server, from the first Lua file of a project on. Undefined inside when it couldn't start. */
let server: Promise<LanguageClient | undefined> | undefined;

export function activate(context: ExtensionContext): void {
  for (const name of ["dev", "run", "check", "tools", "export", "refresh"]) {
    context.subscriptions.push(commands.registerCommand(`nekomata.${name}`, () => runOnProject(name)));
  }
  for (const name of ["run", "check"]) {
    context.subscriptions.push(commands.registerCommand(`nekomata.${name}File`, () => runOnOpenFile(name)));
  }
  context.subscriptions.push(
    commands.registerCommand("nekomata.init", init),
    workspace.onDidOpenTextDocument(startServerFor),
    // For a file that was open before its folder became a project.
    workspace.onDidSaveTextDocument(startServerFor),
    workspace.onDidGrantWorkspaceTrust(sendCheckOnSave),
    workspace.onDidChangeConfiguration((change) => {
      if (change.affectsConfiguration("nekomata.path")) restartServer();
      if (change.affectsConfiguration("nekomata.checkOnSave")) sendCheckOnSave();
    }),
  );
  workspace.textDocuments.forEach(startServerFor);
}

export async function deactivate(): Promise<void> {
  await (await server)?.stop();
}

// The language server

function startServerFor(document: TextDocument): void {
  if (!server && document.languageId === "lua" && projectOf(document.uri)) server = startServer();
}

function restartServer(): void {
  server = server?.then(async (client) => {
    await client?.stop();
    return startServer();
  });
}

async function startServer(): Promise<LanguageClient | undefined> {
  const command = await findEngine();
  if (!command) return undefined;
  const client = new LanguageClient(
    "nekomata",
    "Nekomata",
    { command, args: ["lsp"], options: { cwd: homedir() } },
    {
      documentSelector: [{ scheme: "file", language: "lua" }],
      initializationOptions: () => ({ checkOnSave: checkOnSave(), pictures: true }),
    },
  );
  try {
    await client.start();
    return client;
  } catch {
    // The client has shown why.
    return undefined;
  }
}

/** A check runs the game's code, so there is none in a folder the developer hasn't trusted. */
function checkOnSave(): boolean {
  return workspace.isTrusted && workspace.getConfiguration("nekomata").get("checkOnSave", true);
}

async function sendCheckOnSave(): Promise<void> {
  await (await server)?.sendNotification(DidChangeConfigurationNotification.type, {
    settings: { nekomata: { checkOnSave: checkOnSave() } },
  });
}

// The commands

async function init(): Promise<void> {
  const folders = await window.showOpenDialog({
    canSelectFiles: false,
    canSelectFolders: true,
    defaultUri: workspace.workspaceFolders?.[0].uri,
    title: "Folder for the project",
    openLabel: "Create Project Here",
  });
  if (folders) await runInTerminal("init", ["init", folders[0].fsPath], homedir());
}

async function runOnProject(name: string): Promise<void> {
  const project = openProject();
  if (project) {
    if (workspace.workspaceFolders) {
      await runInTerminal(name, [name], project);
    } else {
      // The terminal runs in the home folder then, where a plain `export` would write its files.
      const output = name === "export" ? ["--output", join(project, "export")] : [];
      await runInTerminal(name, [name, project, ...output], homedir());
    }
    return;
  }
  const orOpenFile =
    name === "run" || name === "check" ? ` For a single-file game, use "Nekomata: ${title(name)} Open File".` : "";
  window.showErrorMessage(
    `Open a file of the Nekomata project first: a folder with main.lua and meta/nekomata.lua.${orOpenFile}`,
  );
}

async function runOnOpenFile(name: string): Promise<void> {
  const document = window.activeTextEditor?.document;
  if (document?.languageId !== "lua" || document.uri.scheme !== "file") {
    window.showErrorMessage(`Open the Lua file to ${name} first, and save it.`);
    return;
  }
  const file = document.uri.fsPath;
  // With no folder open, a task runs only in the home folder.
  const cwd = workspace.workspaceFolders ? dirname(file) : homedir();
  await runInTerminal(`${name} ${basename(file)}`, [name, file], cwd);
}

/** Runs `nekomata <args>` as a task: its output stays in the terminal, and no shell has to quote the paths. */
async function runInTerminal(name: string, args: string[], cwd: string): Promise<void> {
  const engine = await findEngine();
  if (!engine) return;
  const task = new Task(
    // Each start is a task of its own, or VS Code won't start a second game beside a running one.
    { type: "nekomata", args, cwd, started: Date.now() },
    TaskScope.Workspace,
    name,
    "nekomata",
    new ProcessExecution(engine, args, { cwd }),
    [],
  );
  // `refresh` asks before it overwrites a file.
  task.presentationOptions = { focus: name === "refresh" };
  await tasks.executeTask(task);
}

function title(name: string): string {
  return name[0].toUpperCase() + name.slice(1);
}

// The project and the engine

/** The open file's project, or the one that is open as a folder when that file has none. */
function openProject(): string | undefined {
  const file = window.activeTextEditor?.document.uri;
  const ofFile = file && projectOf(file);
  if (ofFile) return ofFile;
  const folders = (workspace.workspaceFolders ?? []).map((folder) => folder.uri.fsPath).filter(isProject);
  return folders.length === 1 ? folders[0] : undefined;
}

/** The nearest folder above `file` that is a project, as the language server finds it. */
function projectOf(file: Uri): string | undefined {
  if (file.scheme !== "file") return undefined;
  let folder = dirname(file.fsPath);
  while (!isProject(folder)) {
    const parent = dirname(folder);
    if (parent === folder) return undefined;
    folder = parent;
  }
  return folder;
}

function isProject(folder: string): boolean {
  return existsSync(join(folder, "main.lua")) && existsSync(join(folder, "meta", "nekomata.lua"));
}

/** The engine to use. When it's missing or has no `lsp` command, says so and returns undefined. */
async function findEngine(): Promise<string | undefined> {
  const path = workspace.getConfiguration("nekomata").get("path", "");
  const engine = path || "nekomata";
  // Never in the project's folder: Windows would look for `nekomata` there first.
  const error = await new Promise<{ code?: unknown } | null>((resolve) =>
    execFile(engine, ["lsp", "--help"], { cwd: homedir() }, resolve),
  );
  if (!error) return engine;
  let problem: string;
  if (typeof error.code === "number") {
    problem = `The nekomata engine ${path ? `at ${path}` : "on your PATH"} is too old for this plug-in: it has no "lsp" command.`;
  } else if (path) {
    problem = `Couldn't run nekomata at ${path}, the engine nekomata.path names in the settings.`;
  } else {
    problem = "The nekomata engine isn't on your PATH. If it's somewhere else, set nekomata.path in the settings.";
  }
  const install = "Install Instructions";
  // Not awaited: the message can stay open for as long as VS Code does.
  window.showErrorMessage(problem, install).then((picked) => {
    if (picked === install) env.openExternal(Uri.parse(INSTALL_URL));
  });
  return undefined;
}

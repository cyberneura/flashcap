import assert from "node:assert/strict";
import { parseShellCommands, runnableShellCommands, shellCommandLabel } from "../src/lib/shellCommands.ts";

{
  // Reads the config file's values as they are
  const parsed = parseShellCommands([
    { id: "a", name: "Upload", shell: "/bin/zsh", command: "aws s3 cp \"${IMAGE_PATH}\" s3://b/" },
  ]);
  assert.deepEqual(parsed, [
    { id: "a", name: "Upload", shell: "/bin/zsh", command: "aws s3 cp \"${IMAGE_PATH}\" s3://b/" },
  ]);
}

{
  // Elements broken by hand are dropped, and a missing name is filled with an empty string
  const parsed = parseShellCommands([
    null,
    "echo",
    { id: "x", shell: "/bin/sh" },
    { id: 1, shell: "/bin/sh", command: "true" },
    { id: "ok", shell: "/bin/sh", command: "true" },
  ]);
  assert.deepEqual(parsed, [{ id: "ok", name: "", shell: "/bin/sh", command: "true" }]);
}

{
  // Empty if not an array
  assert.deepEqual(parseShellCommands(undefined), []);
  assert.deepEqual(parseShellCommands({ id: "a" }), []);
}

{
  // Entries with an empty command or shell are not shown in the menu
  const commands = [
    { id: "1", name: "a", shell: "/bin/sh", command: "  " },
    { id: "2", name: "b", shell: "", command: "true" },
    { id: "3", name: "c", shell: "/bin/sh", command: "true" },
  ];
  assert.deepEqual(runnableShellCommands(commands).map((c) => c.id), ["3"]);
}

{
  assert.equal(shellCommandLabel({ id: "1", name: "  ", shell: "/bin/sh", command: "x" }), "Untitled command");
  assert.equal(shellCommandLabel({ id: "1", name: "Upload", shell: "/bin/sh", command: "x" }), "Upload");
}

console.log("shell-commands: ok");

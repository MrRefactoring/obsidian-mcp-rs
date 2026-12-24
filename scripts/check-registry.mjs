import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = path => readFileSync(path, "utf8");
const json = path => JSON.parse(read(path));
const server = json("server.json");
const npm = json("npm/obsidian-mcp-rs/package.json");
const lock = json("npm/obsidian-mcp-rs/package-lock.json");
const version = process.argv[2] ?? npm.version;
const name = "io.github.MrRefactoring/obsidian-mcp-rs";

assert.equal(server.name, name);
assert.equal(npm.mcpName, name);
assert.equal(npm.name, "obsidian-mcp-rs");
assert.equal(server.version, version);
assert.equal(npm.version, version);
assert.equal(lock.version, version);
assert.equal(lock.packages[""].version, version);
assert.equal(read("Cargo.toml").match(/^version = "([^"]+)"/m)?.[1], version);
assert.equal(read("Cargo.lock").match(/^name = "obsidian-mcp-rs"\r?\nversion = "([^"]+)"/m)?.[1], version);
assert.equal(Object.keys(npm.optionalDependencies).length, 7);
for (const [id, pin] of Object.entries(npm.optionalDependencies)) {
    const binary = json(`npm/${id.split("/")[1]}/package.json`);
    assert.equal(binary.name, id);
    assert.equal(binary.version, version);
    assert.equal(pin, version);
    assert.equal(lock.packages[""].optionalDependencies[id], version);
}

assert.equal(server.remotes, undefined);
assert.deepEqual(server.packages, [{
    registryType: "npm",
    identifier: npm.name,
    version,
    transport: { type: "stdio" },
    packageArguments: [
        { type: "positional", value: "--no-edit", isRequired: true },
        {
            type: "positional",
            valueHint: "vault_path",
            description: "Absolute path to a local Obsidian vault directory",
            format: "string",
            isRequired: true,
        },
    ],
}]);

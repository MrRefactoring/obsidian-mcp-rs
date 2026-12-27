# Preview a linked move with Obsidian closed

Copy [Demo](examples/Demo) and [Reference](examples/Reference) from this repository into a temporary directory.
Keep their names. Edit the code in Demo/Start.md yourself before connecting.
Use only these copies and disable other file tools for this check.

Start a local stdio server through your client's MCP settings. Set the command to the absolute
path of the verified executable. Pass each argument separately, replacing both directories.

```json
["--no-edit", "/absolute/path/Demo", "/absolute/path/Reference"]
```

Alternatively use the [installer](../README.md) with both absolute paths.
Restart the client and approve only the expected local command.
Check the tool history for each prompt.

1. “Use Obsidian MCP to list vaults and read Start.md in Demo. Return only the verification code.”
   Confirm the actual `read_note` result matches your edit.
2. “Find the active budget decision by filename or text. Compare it with the archived one and cite both sources.”
   Use `search_notes` with `{"vault":"Demo","query":"budget","searchType":"both","frontmatter":{"status":"active"}}`.
   The filename matches even though the body lacks the word. Read both notes. Demo/Budget.md line 5 says 12000 EUR.
   Reference/Budget.md line 4 says 9000 EUR.
3. “Which note links to the Plan heading? What label and Canvas card point there?”
   Use `vault_links` with `query: "backlinks"`, then read Index.md line 1 for the label Costs.
   `read_canvas` on Board.canvas identifies file node a.
4. “Preview moving Budget.md to Archive/Forecast.md in Demo. Include indirect changes. Do not apply.”
   Call `batch_move_notes` without a preview ID.

```json
{"moves":[{"sourceVault":"Demo","sourcePath":"Budget.md","destinationVault":"Demo","destinationPath":"Archive/Forecast.md"}]}
```

## Replay the sample move

[Download the replay](move-preview.html) with the **Download raw file** button on GitHub.
Open the file in a browser. Select **Replay** to see each step.
The page shows recorded results from version 0.10.0. It does not connect to your vault.

The preview shows the move, the link in Index.md and the file card in Board.canvas.
All six files in the Demo vault kept the same hashes.
The next section shows the plan as text.

## Captured preview

The published versions 0.9.0 and 0.10.0 returned these fields over stdio on 24 December 2026.

```json
{
  "applied": false,
  "blockers": [],
  "total": 3,
  "changes": [
    {
      "description": null,
      "destination": "Demo/Archive/Forecast.md",
      "kind": "move",
      "source": "Demo/Budget.md",
      "status": "planned"
    },
    {
      "description": null,
      "destination": null,
      "kind": "update_note_links",
      "source": "Demo/Index.md",
      "status": "planned"
    },
    {
      "description": null,
      "destination": null,
      "kind": "update_canvas",
      "source": "Demo/Board.canvas",
      "status": "planned"
    }
  ]
}
```

Two sessions with different verification codes produced the same three planned changes.
All seven file paths and SHA-256 digests stayed unchanged. A filesystem client can inspect
Markdown and JSON manually. Compare whether it finds both references before a move.

## Check the vault path before the first read

A client can show 12 tools even if the vault directory does not exist.
[VS Code 1.151.1 can start the server after you cancel the input](https://github.com/microsoft/vscode/issues/354946).
An empty input in add-mcp 2.8.0 can leave a placeholder in the configuration.

1. Stop the server if you cancel the prompt or leave it empty.
2. Open the MCP configuration in your client.
3. Check the package version and the literal `--no-edit` flag. Some clients omit the version.
4. Replace any unresolved path with the absolute path to the sample directory. Keep the path in one argument.
5. Restart the server.
6. Call `list_vaults`. Stop if the directory differs from your copy or the result shows `MISSING`.
7. Call `read_note` on Start.md. Check the code against your copy.

For direct npm execution with Node.js 22 or later, use this stdio configuration.
Replace both paths before you start the server.

```json
{
  "command": "npx",
  "args": ["-y", "obsidian-mcp-rs@0.10.0", "--no-edit", "/absolute/path/Demo", "/absolute/path/Reference"]
}
```

## Weekly review

“List open tasks due January 4–10, 2027 in Demo. Include the source line. Leave dates unchanged.”

```json
{"vault":"Demo","status":"todo","date":{"field":"due","match":"range","from":"2027-01-04","through":"2027-01-10"}}
```

`list_tasks` returned one result, Confirm venue, Week.md line 2. The completed brief and
next week's quote are excluded. [More task workflows](task-workflows.md).

For a separate editing experiment, make fresh copies and replace `--no-edit` with the two
arguments `--write-folder` and `Demo=Inbox`. Only Demo/Inbox is writable. Both vaults
are readable. Read Inbox/Scratch.md, request a single addition under Draft with the returned
revision and inspect the diff. Never use your personal notes for the experiment.

## Request only the details you need

Use these examples with the original Demo files. Each example uses read-only access.
Choose the page size for the task. For a review of many results, request a larger page.

### Count files

Call `search_notes` with these arguments.

```json
{"vault":"Demo","query":"budget","searchType":"filename","limit":0}
```

Read `total` for the file count. The server counts one file and returns no rows.
To see the matching paths, repeat the query with a positive `limit`.
If `truncated` is true, more files remain. Increase `offset` by the number of files you received.

### Count tasks

Call `list_tasks` with these arguments.

```json
{"vault":"Demo","status":"todo","limit":1}
```

The smallest valid page contains one task. The server returns one task and reports a total of two.
To read the next page, pass `next_offset` as `offset`. Stop when `next_offset` is null.

### Read a section

Use a normal read for a short note. If you know the line number, request the lines directly.
For a long note with an unknown section location, use the outline first.

1. Call `read_note` with `{"vault":"Demo","filename":"Budget.md","view":"outline"}`.
2. Find the Plan heading at line 4.
3. Call `read_note` with `{"vault":"Demo","filename":"Budget.md","offset":4,"limit":2}`.

The two lines include the heading and the approved amount. A line limit cannot bound the size of one long line.
Reuse the lines if the note did not change. Keep the revision for an edit. If the note changes, read the current text before you retry.
Always check every affected path and blocker before you approve a move.

# Preparing a release

## npm access through OIDC

Publishing the eight packages uses GitHub Actions Trusted Publishing. The workflow
does not need a persistent `NPM_TOKEN`. Configure the trusted relationship for each
package as follows:

| npm field | Value |
|---|---|
| Publisher | GitHub Actions |
| Organization or user | `MrRefactoring` |
| Repository | `obsidian-mcp-rs` |
| Workflow filename | `release.yml` |
| Environment name | empty |
| Allow npm publish | enabled |
| Allow npm dist-tag | disabled |

Configure the relationship under Settings → Trusted Publisher for `obsidian-mcp-rs`
and the seven `@obsidian-mcp-rs/` packages: `darwin-arm64`, `darwin-x64`,
`linux-arm64`, `linux-x64`, `linux-x64-musl`, `win32-arm64`, and `win32-x64`.

The workflow grants the npm job `id-token: write` and installs npm CLI 12.2.3 under
the latest Node.js 22 patch (22.22.2 or newer). The installed npm wrapper still
supports Node.js 22.0.0. See the [npm documentation](https://docs.npmjs.com/trusted-publishers/)
for setup and CLI requirements.

A new relationship expires unless the first successful publication happens within two
days. Save the settings when a verified release is ready to publish. `npm publish --dry-run`, `npm whoami`, and a rerun that skips already published versions do not
verify OIDC publishing.

When migrating from a token, first verify actual OIDC publication of all eight
packages. Then remove the GitHub `NPM_TOKEN` secret, revoke the unneeded npm token,
and disable publishing through bypass-2FA tokens in the package settings. Do not remove
`CARGO_REGISTRY_TOKEN`: the separate crates.io job needs it.

## Versions and checks

Prepare the release on a separate branch:

```bash
./scripts/prepare-release.sh 0.10.0
```

The script aligns Cargo, the eight npm packages, `optionalDependencies`, and the
lockfile. Fill in the generated section of `CHANGELOG.md` without adding `[Unreleased]`.
Review the diff and run the checks in [CONTRIBUTING.md](CONTRIBUTING.md). Wait for the
full CI matrix on the final PR commit.

## Publishing and verification

Obtain approval for all three channels before pushing a release tag. A `v*`
tag triggers the GitHub Release job after validation and builds. Its success
automatically starts npm and crates.io publication in parallel. There is no
manual gate between those jobs. Registry publication is separate.

After merging the PR, the tag must point to a `master` commit whose version matches
Cargo and all npm packages. The workflow verifies this before building.

The GitHub Release must contain seven binaries with their existing names,
`checksums.txt`, and provenance attestations. Check the crate version on crates.io,
the versions and `latest` tags of all eight npm packages, tarball SRI, and that the
SHA-256 of the packaged binaries matches `checksums.txt`.

Run the published package under Node.js 22 with a separate npm cache and test vault.
Check `--version`, MCP initialize, tools/list, and read_note, and confirm stdout has
no diagnostics. Do not run a test `install` against personal configurations.

Before retrying a partial publication, verify each existing version against the original
release checksums, npm provenance and expected wrapper metadata. Stop on a registry
lookup failure or mismatch. Never replace a release asset to match a different rebuild.
For every existing package, record the version, original workflow commit and
artifact digest. A skipped publish step alone is insufficient.

- Download the original assets into an empty directory. Run `sha256sum -c checksums.txt`
  and `gh attestation verify FILE --repo MrRefactoring/obsidian-mcp-rs` for each
  binary. Check the source commit.
- For each exact npm package version run `npm view NAME@VERSION dist --json` and
  `npm pack NAME@VERSION --ignore-scripts`. Compare the registry sha512 integrity
  to `openssl dgst -sha512 -binary ARCHIVE | openssl base64 -A` with the
  `sha512-` prefix. Check provenance and signatures with `npm audit signatures`
  in clean installations on matching platforms. Compare each extracted executable
  with its original release asset. Check the wrapper's built launcher, README,
  `mcpName` and seven exact optional dependency versions against the tagged build.
- Compare the downloaded crate SHA-256 with the index checksum. Check its
  `.cargo_vcs_info.json` commit and source files against the tag. Run
  `cargo check --locked` in the extracted crate.

After fixing a failure, rerun the failed jobs in the existing workflow. Already
published versions are skipped. Actions artifacts are retained for one day; if they
have expired, a rebuild is required.

Auto-update starts distributing a release 48 hours after the GitHub Release is
published. To withdraw a release, mark it as a prerelease: installed servers follow
`releases/latest` in both directions.

## Compatibility gate for 0.x releases

Keep patch releases compatible with existing tool names, required arguments and access rules.
For an incompatible change, bump the minor version and put the migration map, affected scripts,
permissions and rollback commands at the top of both the changelog and GitHub release.
Compare published and candidate `tools/list` responses in both modes. Rehearse a real call
after upgrade and rollback on a disposable vault. Stop if a connection gains write access.

For 0.8.1 → 0.9.0, use the [15 tool renames](CHANGELOG.md#090---2026-11-18).
Restart the client and refresh its tool cache. Update allowlists and saved prompts too.
To roll back a compatible read-only Cursor connection, quit **all** clients, review the
shared copy and any pending update, then run
`npx -y obsidian-mcp-rs@0.8.1 install cursor --no-edit --no-auto-update "/absolute/vault"`.
Check `list`, reconnect and call `list-available-vaults`. Reinstall the reviewed newer version
with the same flags to return, then call `list_vaults`. Do not force a conflict or downgrade
folder-restricted connections to versions without those restrictions. Older installers can
leave a staged update in place. Resolve it before rollback. Pinning the npm installer alone
does not pin an installed server. Explicit `update` still works when automatic checks are off.

## Official MCP Registry gate

The checked-in [manifest](server.json) tracks the tree. Published npm 0.9.0 lacks
`mcpName` and **cannot be used for this listing**. Prepare a new version first.
The [official quickstart](https://modelcontextprotocol.io/registry/quickstart)
requires matching npm ownership metadata. No registry publication runs in CI.

1. Run `node scripts/check-registry.mjs` and `mcp-publisher validate server.json`
   using a verified [publisher release](https://github.com/modelcontextprotocol/registry/releases).
   Test locally packed wrapper and platform packages with a fresh cache.
2. After an approved npm release, check `npm view obsidian-mcp-rs@VERSION version mcpName dist.integrity`,
   the actual tarball, provenance and all seven binaries. Replace VERSION with the exact release.
3. On Node 22, test `npx -y obsidian-mcp-rs@VERSION --no-edit "/absolute/path/Demo"`.
   In another clean profile, import the metadata through a real registry consumer.
   Verify the final argument array contains the literal flag followed by one absolute
   directory, including spaces and Unicode. Cancelled or empty input must stop setup.
   This launches stdio directly. Never use `install` as a server argument or rewrite
   persistent installer configs to use npx.
4. In both profiles check the negotiated version, 12 read-only tools for the current
   catalog, [marker and preview](docs/workflows.md), denied writes, unchanged files,
   clean shutdown and restart. Block publication if a consumer drops the flag.
5. Check the [registry record](https://registry.modelcontextprotocol.io/v0.1/servers?search=io.github.MrRefactoring%2Fobsidian-mcp-rs).
   Only after separate maintainer approval, the namespace owner can run
   `mcp-publisher login github` and `mcp-publisher publish` for a new version.
   Verify the exact name, version and arguments through the API and repeat the consumer test.
   Correct a published mistake with a new version.

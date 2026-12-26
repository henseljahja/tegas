# Releasing

## Once, before the first release

### Protect the repository (required)

A trusted publisher on npm or PyPI matches the repository, the workflow file and the environment, **not the branch or tag**. Without these settings, anyone who can push a branch can write a `publish.yml` there and publish. Do all four before you add a publisher.

1. Settings, Environments, New environment `npm`. Then:
   - Required reviewers: add yourself. Leave "Prevent self-review" off if you are the only reviewer.
   - Untick "Allow administrators to bypass configured protection rules".
   - Deployment branches and tags: "Selected branches and tags", "Add deployment branch or tag rule", ref type **Tag**, pattern `v*`. Add no other rule.
2. The same again for an environment `pypi`.
3. Settings, Rules, Rulesets, New ruleset, **New tag ruleset**: name `release tags`; enforcement **Active**; bypass list: only the role Repository admin (the people who may release); target tags, include by pattern `v*`; rules **Restrict creations**, **Restrict updates** and **Restrict deletions**.
4. Settings, General, Releases: tick **Enable release immutability**. A published release then keeps its files and its tag.

Check: `gh api repos/straventa/tegas/environments` shows both environments, and `gh api repos/straventa/tegas/rulesets` shows the ruleset.

**PyPI.** Sign in with two-factor login. Under your account, Publishing, add a [pending publisher](https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/): project `tegas`, owner `straventa`, repository `tegas`, workflow `publish.yml`, environment `pypi`. It does not reserve the name, so release soon.

**npm.** A [trusted publisher](https://docs.npmjs.com/trusted-publishers) is set in the settings of a package, so the package must exist first. Publish an empty one by hand, with two-factor login:

```sh
mkdir tegas-placeholder && cd tegas-placeholder
printf '{"name":"tegas","version":"0.0.0","description":"Placeholder. Use 0.2.0 or newer.","license":"Apache-2.0"}\n' > package.json
npm login
npm publish --access public
```

Then, in the settings of `tegas` on npmjs.com, add a trusted publisher: GitHub Actions, organization `straventa`, repository `tegas`, workflow `publish.yml`, environment `npm`, and **allow `npm publish`** (new ones allow only staged publishing). npm drops a publisher that has not published within 2 days, so do this just before the release.

After the first real publish: under Publishing access choose "Require two-factor authentication and disallow tokens", and run `npm deprecate tegas@0.0.0 "placeholder"`.

## Cut a release

1. In one pull request: set the version in `Cargo.toml`, `bindings/{c,node,python}/Cargo.toml`, `bindings/node/package.json`, `bindings/python/pyproject.toml`, `action.yml` and the `uses:` line of the README; run `cargo update --workspace` for the root and each binding; write the release notes in the README. `scripts/tests` holds the versions equal.
2. To try the build before that, push the branch as `ci/NAME`.
3. Merge. Wait until the checks of `main` pass. The install line of the README reads `install.sh` from `main`, so tag soon.
4. `git tag v0.2.0 COMMIT && git push origin v0.2.0` (the version, on a commit of `main`).
5. The `release` workflow runs the checks, builds and attests the files, and makes a draft.
6. Read the draft. Publish it as a normal release, not a pre-release, or `install.sh` will not find it.
7. The `publish` workflow sends the same files to npm and PyPI. If an account was not ready, fix it and choose "Re-run failed jobs". The release itself is not touched.

A published version cannot be changed on npm or PyPI. For a mistake, release the next one.

## Homebrew

Once, make the public repository `straventa/homebrew-tap`. After each release:

The formula pins the sums of the four programs and of the third-party notices, so check first where they came from. From the root of this repository:

```sh
sh -ec '
  dir=$(mktemp -d)
  gh release download v0.2.0 --repo straventa/tegas --dir "$dir" \
    --pattern SHA256SUMS --pattern "tegas-macos-*" --pattern "tegas-linux-*" --pattern THIRD-PARTY-NOTICES.txt
  for name in tegas-macos-arm64 tegas-macos-x86_64 tegas-linux-arm64 tegas-linux-x86_64 THIRD-PARTY-NOTICES.txt; do
    gh attestation verify "$dir/$name" --repo straventa/tegas --source-ref refs/tags/v0.2.0 \
      --signer-workflow straventa/tegas/.github/workflows/release.yml
  done
  (cd "$dir" && shasum -a 256 --check --ignore-missing SHA256SUMS)
  python3 scripts/homebrew-formula.py 0.2.0 "$dir/SHA256SUMS" > PATH-TO-TAP/Formula/tegas.rb
'
```

It stops at the first check that fails, and writes no formula. Commit the formula in the tap. Try it with `brew install straventa/tap/tegas && brew test tegas`.

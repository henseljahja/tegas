# Releasing

## Once, before the first release

Make two environments in GitHub (Settings, Environments): `npm` and `pypi`. Add yourself as a required reviewer if you want to approve each upload.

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

```sh
gh release download v0.2.0 --repo straventa/tegas --pattern SHA256SUMS
python3 scripts/homebrew-formula.py 0.2.0 SHA256SUMS > PATH-TO-TAP/Formula/tegas.rb
```

Commit it in the tap. Try it with `brew install straventa/tap/tegas && brew test tegas`.

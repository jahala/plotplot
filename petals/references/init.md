# /petals init

## From a folder of guidelines or a website

Follow `references/extraction-guide.md`. Its rules in short:

1. **Only what the source states.** Never infer a hex from a colour name, a weight from a font name or an example from a tone description.
2. **Flag what is missing**, with a clear question.
3. **Copy assets byte for byte** into `.brand/assets/`.
4. **Fill the templates** in `templates/` to produce `.brand/*.md`.
5. **Use the tools you have.** Install nothing.

## /petals init --from <repo-url>

A company keeps its brand in one git repository, with `.brand/` at its root and a tag for each version. Projects fetch it. In a project `.brand/` is a cache, so git ignores it, and `.petalsrc` records the source and the version. A product in a family brand is the exception: it owns its layer, `.brand/products/<product>/`, and commits that.

1. **Ask before you replace anything.** If `.brand/` or `.petalsrc` exists, tell the user the source and version it has now, and wait for a yes.

2. **Fetch.**
   ```bash
   petals fetch <repo-url>
   ```
   It takes the latest version tag, or the one `--ref` names, and copies the files into the project's `.brand/`. The address may be a folder, or anything git can clone. On any exit but 0, report the message and stop; nothing was changed.

3. **Record the source** in `.petalsrc` at the project root, with the version from the JSON line:
   ```yaml
   brand:
     source: <repo-url>
     version: v1.1.0
     product: acme-cloud   # only in a family brand
     overrides: {}
   ```
   When the brand has a `products/` folder, ask which product this project is. Write `product: -` when it is none of them. `references/petalsrc.md` describes every field.

4. **Keep the cache out of git.** Add `/.brand/` to `.gitignore`. A project that owns a product layer keeps the layer:
   ```
   /.brand/*
   !/.brand/products/
   /.brand/products/*
   !/.brand/products/<product>/
   ```

5. **Derive the tokens** with `petals tokens`, and check that `git status` does not list the fetched files.

6. **Tell the user** the source, the version, the number of files, and that `.brand/` is a cache.

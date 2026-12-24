# /petals logo `[variant]`

Hand out the logo together with its rules. A file alone invites people to redraw it.

1. If there is no `.brand/`, say `No brand configured. Run /petals init first.` and stop.
2. Find the file:
   - **default**: the product's mark when the project is a product (`.brand/products/<product>/assets/<product>-mark.svg`), else the umbrella's, the one `<name>-mark.svg` in `.brand/assets/`
   - **night**: the same name with `-night` before `.svg`, for dark surfaces
   - **mono**: the all-ink file, if the brand has one. If not, copy the mark and set every fill to the brand's ink colour. That is the only recolouring allowed.
3. Give the path, and the rules from the Marks table in `.brand/identity.md`: use, ink, smallest size, clear space.
4. To place it in a page, copy the file or paste its exact markup. A logo with other shapes or fills is an **error**.

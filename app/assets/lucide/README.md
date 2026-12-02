# Lucide icons

`lucide-subset.ttf` is the [Lucide](https://lucide.dev) icon font (ISC
licence, see `LICENSE`; parts from Feather, MIT) cut down to the glyphs the
app uses, so it weighs about 16 KB instead of 660 KB. `app/src/icons.rs`
names each glyph with its codepoint and Lucide name.

Made from `font/lucide.ttf` of the npm package `lucide-static@0.460.0`
(`https://cdn.jsdelivr.net/npm/lucide-static@0.460.0/font/lucide.ttf`; the
codepoints are in `font/info.json` there) with fontTools 4.55:

```
python app/assets/lucide/subset.py path/to/lucide.ttf
```

To add an icon: look its name up in that `info.json`, add a variant and its
`('\u{e…}', "name")` line to `Icon::glyph` in `icons.rs`, and run the script
again. Codepoints differ between Lucide versions, so take the full font from
the same version.

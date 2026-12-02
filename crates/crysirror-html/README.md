# crysirror-html

Shared capability: screens that engines keep as browser elements, laid
out and painted as CrySirror retained layers. TyranoScript uses it first
([`crysirror-tyrano`](../crysirror-tyrano/README.md)). Nothing here runs
scripts or depends on a VM; an engine builds the element tree, supplies
fonts and picture sizes through `layout::Env`, and submits the painted
layers.

| Module | Capability |
| --- | --- |
| [`dom.rs`](src/dom.rs) | Element tree (serde, for saves): kinds, classes, attributes, inline style, click actions; `set_css`, form `value` (`set_value`, placeholder), colour/length/transform parsing |
| [`css.rs`](src/css.rs) | Style sheets: rules, `@keyframes` (sampled with CSS timing functions, the Penner curves of jQuery Easing and the anime.js 3.2.1 curves, `steps` and `spring`), `@font-face`, `@media` width/height/orientation queries against the page's frame (`Sheet::parse_in`) |
| [`style.rs`](src/style.rs) | Cascade: user-agent defaults (including text inputs), class/id/tag/descendant/`:hover` selectors, `::before`/`::after` generated boxes (`Cascade::with_generated`), inheritance, `-webkit-center`, per-side border widths and colours, `max-width`, blockification of absolute inline boxes |
| [`layout.rs`](src/layout.rs) | Block/inline/float/absolute/relative/table/inline-block layout with white-space collapsing and Japanese line breaking; stacking-context painting into group, solid, image, glyph-run and mesh layers, and engine paints for replaced elements (`Env::replaced`, e.g. a `canvas` showing the World as `world_view`); borders as strips, rounded rings or per-side trapezoids (CSS border triangles); hit boxes; filters and blend modes mapped to layer stages or reported |
| [`parse.rs`](src/parse.rs) | HTML fragments into elements; `<script>`/`<style>` bodies returned to the caller |
| [`template.rs`](src/template.rs) | JsRender templates over JSON |

What the renderer cannot express is returned by `Painter::paint_reporting`
(blend modes without a layer stage, `filter: blur()`, `backdrop-filter`) so
the engine reports it. CSS outside the subset above is ignored. Tests:
`cargo test --release -p crysirror-html`.

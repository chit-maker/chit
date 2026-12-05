<!-- The reference text for `{behind}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

Put `{behind}` directly inside a block, such as a box, table, cell or canvas, and fill it with `{draw}` shapes. The block is laid out as usual, then drawn as a picture with the layer under it. The layer doesn't change the block's size: `%` is of the finished block, and a bare number is mm, as in a canvas. Layer dots that would touch the block's own ink are left out, so text stays readable over a fill. Every `{behind}` is drawn before any `{front}`, and a layer that comes from a macro used inside the block counts as the block's.

For a layer used more than once, give the block `behind=` (or `front=`) with drawing macros instead: `{box behind=torn}…{/box}`. Each `|`-separated entry is called as a tag, so `behind="stamp text=PAID"` is `{stamp text=PAID/}`.

## Native or raster

Raster: a block with a layer is drawn as an image.

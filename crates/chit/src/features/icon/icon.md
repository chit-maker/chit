<!-- The reference text for `{icon}`, read by `chit docs`: what the tag is, more on its options, and when it prints natively. -->

`{icon name}` looks up a definition called `icon.name`. The built-in set is defined that way in the prelude, and your own work the same way. Your definition wins over a built-in.

Every icon fills the height of the current text (24 dots at `1x`) and keeps its proportions; `{big}` doubles it.

- **Drawn:** `{draw …}` items, as in a canvas, drawn into a square as tall as the text. Use `%`, which is of that square, so the icon scales with the text: at `{big}`, at `size=2.4x` in an outline font, anywhere. The default stroke scales too: 2 dots at `1x`, 4 at `2x`. A bare number is mm, as in a canvas, and doesn't scale.

  ```chit
  {def icon.dot}{draw circle x=50% y=55% r=25% fill=black}{/def}

  {icon dot} Today's special
  ```

- **A picture:** an `{image}`, scaled to the text's height. Draw it at 24 dots high, or a multiple, and it stays crisp. `{draw …}` items in the same definition are drawn over it, with `%` of the picture.

  ```chit
  {def icon.logo}{image data=…}{/def}

  {icon logo} Corner Cafe
  ```

The built-in `checkbox` and `checked` are drawn: a box the height of a capital, on the baseline, for lists to tick by hand.

## Options in detail

### name

A built-in name (see [Built-in icons](#built-in-icons) below) or one you've defined. An unknown name is an `unknown-tag` error, whose hint is the nearest name there is.

## Native or raster

Native when the rest of the line is: the icon is sent as characters the printer is taught (user-defined characters, `ESC &`), two 12x24 ones at `1x`, each icon taught once at the start of the block. At a size the printer doubles them, so a bigger icon is native where it's its `1x` drawing doubled: a picture icon is, a drawn one at `2x` is drawn finer and goes raster. Raster too in `small` or an outline font, past the 95 characters a printer can be taught, and on a printer whose settings say `lacks = ["ESC &"]`.

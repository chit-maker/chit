# Trivia ticket

A ticket made from a template, with a stamp laid over a table, a rotated cell filled black, icons, emoji, leaders, fine print, a tear-off with fields to fill in, and a barcode of the order number.

```chit
{{#include ../readme/ticket.chit}}
```

![The trivia ticket](../readme/ticket.png)

`{params}` lists the values a sender fills in (here with defaults), `{def}` makes a reusable `stamp`, and `front=` lays it over the table. The `ADMIT ONE` cell spans five rows, is filled black and turned on its side.

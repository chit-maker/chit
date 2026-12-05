# Share price

A share price for a made-up company: a logo beside the name, the price and the day's move, a month's closing prices drawn as a chart, and the month's figures with leaders.

```chit
{{#include ../readme/stock.chit}}
```

![The share price](../readme/stock.png)

A script works out the chart's points; [`{canvas}`](../reference/canvas.md) and [`{draw}`](../reference/draw.md) draw them. The logo and the name sit side by side in a [`{row}`](../reference/row.md), centred.

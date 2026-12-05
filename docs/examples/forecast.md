# Weather forecast

A forecast filled in by a script from a weather service: the day's weather large, emoji for the sky, sun and wind, and the days ahead with their lows and highs at the right edge.

```chit
{{#include ../readme/forecast.chit}}
```

![The weather forecast](../readme/forecast.png)

The emoji are drawn from chit's own emoji font, so they print on any printer. `{leader char=" "}` pushes each day's temperatures to the right edge.

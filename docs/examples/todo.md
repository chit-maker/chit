# To-do note

A to-do as a sticky note: a push pin through the top edge, the task in the display face, and the date at the foot beside a folded corner. A voice assistant fills in `task` and `date` and prints it.

```chit
{{#include ../readme/todo.chit}}
```

![The to-do note](../readme/todo.png)

The top of the chit is all a sender needs: the `{params}` and one `{note}` with the task in it. The macros below draw the rest. `note` lays the pin in front of its box (`front=pin`), over the note's top edge, so the pin hides the line where it crosses it. Each part of the pin is a white fill with `stroke=0` and one smooth `path curve` over it for its outline. The note's sides are drawn behind the box that holds the task (`behind=sides`), so the note grows with the text; its foot is a canvas of fixed height, so the fold is the same size however long the task.

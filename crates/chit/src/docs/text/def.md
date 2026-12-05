## Examples

Use `{def}` for a house style, for a piece you use more than once, and to break a long chit into named parts.
{{examples}}
See [`{include}`](include.md) and [`{import}`](import.md) for where files are read from and what each brings in.

## Rules

- **Names** are a word: letters, digits, `_`, `-`, `.`. Your own definition wins over a built-in one of the same name, so `{def center bold/}` changes `{center}`.
- **Parameters** are as for [`{params}`](params.md): `name` must be given, `name=default` needn't be. Leaving out a required one is a `missing-required` error naming it. An argument is isolated in text as a parameter's value is, so its direction stays in it.
- **A body** needs a parameter marked `&`; using a macro that has none with a body is an error. `&body=` makes it optional.
- **Sealed:** a macro's body puts back every mode it changes, so it can't leak bold or a size into what follows. A style is the exception: changing modes is its job, and its closing tag puts them back.
- **Anywhere:** a definition can come before or after its first use.

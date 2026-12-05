// Chit for highlight.js (the book's code blocks: ```chit). It follows chit's
// reader (crates/chit/src/syntax.rs) and is tested against what the reader
// finds in every chit in the repo (crates/chit-wasm/editor: `npm test`).
//
// Classes, all from mdBook's highlight themes, so light and dark both work:
//   comment, punctuation ({ {/ } /}), title (a tag's name: blue, apart from
//   the red keys), attr (key), operator (=), string (quoted value), literal
//   (bare value or word), variable ($name, {$name}), symbol (\{).
//
// Written for highlight.js 10 (mdBook's), which compiles every regex with the
// `m` flag and without `u`: so no `$` for the end of the text, and no \p{…}.
(function () {
  // What may follow a tag's `{` for the reader to close it: anything but
  // braces, or a whole quoted string, then `}`.
  var QUOTED = '"(?:[^"\\\\]|\\\\[\\s\\S])*"';
  var CLOSES = '(?=(?:[^{}"]|' + QUOTED + ')*\\})';
  // A quote that never closes: the reader ends the tag at the first `}`.
  var NEVER_CLOSES = '(?=[^{}]*\\})(?=(?:[^{}"]|' + QUOTED + ')*"(?:[^"\\\\]|\\\\[\\s\\S])*\\\\?(?![\\s\\S]))';
  // Where a word stops: whitespace, `=`, or a `/}` that closes the tag.
  var WORD_END = '(?=\\s|=|\\/?\\s*\\})';
  var VALUE_END = '(?=\\s|\\/?\\s*\\})';
  var PARAM_CHAR = '[\\w.\\-\\u00AA-\\uFFFF]';

  function chit() {
    function tag(stringEnd) {
      var string = { className: 'string', begin: /"/, end: stringEnd, contains: [{ begin: /\\[\s\S]/ }] };
      return [
        { className: 'punctuation', begin: /\{/ },
        { className: 'punctuation', begin: /(?<=\{\s*)\// },
        { className: 'title', begin: new RegExp('(?<=\\{\\s*(?:\\/\\s*)?)[^\\s=}]+?' + WORD_END) },
        { className: 'punctuation', begin: /\/(?=\s*\})/ },
        // A value, after `=`: up to whitespace, `=`s and all.
        Object.assign({}, string, { begin: /(?<==)"/ }),
        { className: 'variable', begin: new RegExp('(?<==)\\$[^\\s}]+?' + VALUE_END) },
        { className: 'literal', begin: new RegExp('(?<==)[^\\s}]+?' + VALUE_END) },
        { className: 'attr', begin: /[^\s=}]+?(?==)/ },
        { className: 'operator', begin: /=/ },
        string,
        { className: 'variable', begin: new RegExp('\\$[^\\s=}]*?' + WORD_END) },
        { className: 'literal', begin: new RegExp('[^\\s=}]+?' + WORD_END) },
        { className: 'punctuation', begin: /\}/, endsParent: true },
      ];
    }
    return {
      name: 'chit',
      contains: [
        { className: 'comment', begin: /\{(?:--|\u2014)/, end: /(?:--|\u2014)\}/ },
        // `\\{` is a backslash, then a tag; `\{` is a brace.
        { className: 'symbol', begin: /\\\\(?=\{)/ },
        { className: 'symbol', begin: /\\\{/ },
        { className: 'variable', begin: new RegExp('\\{\\s*\\$' + PARAM_CHAR + '+\\s*\\}') },
        // A bad parameter, an empty tag or one with no name: an error, of
        // which only the braces are the reader's.
        {
          begin: new RegExp('\\{(?=\\s*[$=}])' + CLOSES),
          returnBegin: true,
          end: /\}/,
          contains: [{ className: 'punctuation', begin: /\{/ }, { begin: /"/, end: /"/, contains: [{ begin: /\\[\s\S]/ }] }, { className: 'punctuation', begin: /\}/, endsParent: true }],
        },
        { begin: new RegExp('\\{' + CLOSES), returnBegin: true, end: /\}/, contains: tag(/"/) },
        { begin: new RegExp('\\{' + NEVER_CLOSES), returnBegin: true, end: /\}/, contains: tag(/"|(?=\})/) },
      ],
    };
  }

  if (typeof module !== 'undefined' && module.exports) module.exports = chit;
  if (typeof hljs === 'undefined') return;
  hljs.registerLanguage('chit', chit);
  // mdBook highlights the page before this runs, so do the chit blocks again.
  if (typeof document !== 'undefined') {
    document.querySelectorAll('code.language-chit').forEach(function (block) {
      block.textContent = block.textContent;
      hljs.highlightBlock(block);
    });
  }
})();

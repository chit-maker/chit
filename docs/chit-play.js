// A playground button on every chit block, beside mdBook's copy button: it
// opens the chit in the playground (play/, built by scripts/play/build.sh),
// with a link made by the playground's own link.js.
//
// The book's examples open as the book prints them: play/book.json gives
// each one's printer settings, values and folder of files, found by the
// SHA-256 of its text with the newlines at the end taken off. Any other
// block opens as its text alone, with the default printer. The buttons go
// on only once link.js and book.json have loaded: without the playground
// (`mdbook serve`, or the book opened as files) there are none.
(function () {
  var blocks = document.querySelectorAll('code.language-chit');
  if (!blocks.length) return;
  var play = new URL((typeof path_to_root === 'string' ? path_to_root : '') + 'play/', location.href).href;

  var made = Promise.all([
    import(play + 'link.js'),
    fetch(play + 'book.json').then(function (r) { if (!r.ok) throw new Error(r.status); return r.json(); }),
  ]);

  function sha256(text) {
    if (!window.crypto || !crypto.subtle) return Promise.resolve('');
    return crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)).then(function (b) {
      return Array.from(new Uint8Array(b), function (x) { return x.toString(16).padStart(2, '0'); }).join('');
    });
  }

  function linkFor(block) {
    var text = block.textContent.replace(/\n+$/, '');
    return Promise.all([made, sha256(text)]).then(function (got) {
      var link = got[0][0].link, book = got[0][1], e = book.chits[got[1]] || {};
      return link(play, { chit: text, settings: book.settings[e.s], values: e.v, folder: e.d });
    });
  }

  made.then(function () { blocks.forEach(addButton); }, function () {});

  function addButton(block) {
    var pre = block.closest('pre');
    var buttons = pre.querySelector('.buttons');
    if (!buttons) {
      buttons = document.createElement('div');
      buttons.className = 'buttons';
      pre.insertBefore(buttons, pre.firstChild);
    }
    var button = document.createElement('button');
    button.className = 'chit-play-button';
    button.title = 'Open in playground';
    button.setAttribute('aria-label', button.title);
    buttons.appendChild(button);

    var url = null;
    var link = linkFor(block).then(function (u) { return (url = u); });
    link.catch(function () {});
    // A new tab, opened at once so it isn't taken for a pop-up, then sent to
    // the link if that isn't made yet.
    button.addEventListener('click', function () {
      if (url) return void window.open(url, '_blank', 'noopener');
      var tab = window.open('', '_blank');
      link.then(function (u) {
        if (tab) { tab.opener = null; tab.location.href = u; } else location.href = u;
      }, function () { if (tab) tab.close(); });
    });
  }
})();

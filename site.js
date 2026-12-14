// Replays the overnight run once, when the console comes into view.
(function () {
  var run = document.querySelector('.run');
  if (run) {
    var lines = run.querySelectorAll('.line');
    var sky = run.querySelector('.sky');
    var still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    var play = function () {
      if (sky) sky.classList.add('go');
      lines.forEach(function (line, i) {
        setTimeout(function () { line.classList.add('shown'); }, still ? 0 : 300 + i * 900);
      });
    };
    if (still || !('IntersectionObserver' in window)) { play(); }
    else {
      var seen = new IntersectionObserver(function (entries) {
        if (entries[0].isIntersecting) { seen.disconnect(); play(); }
      }, { threshold: 0.4 });
      seen.observe(run);
    }
  }

  // Operating-system tabs for the install command.
  var tabs = document.querySelectorAll('[role="tab"]');
  var select = function (tab) {
    tabs.forEach(function (t) {
      var on = t === tab;
      t.setAttribute('aria-selected', String(on));
      t.tabIndex = on ? 0 : -1;
      document.getElementById(t.getAttribute('aria-controls')).hidden = !on;
    });
  };
  tabs.forEach(function (t) {
    t.addEventListener('click', function () { select(t); });
    t.addEventListener('keydown', function (e) {
      if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
      var list = Array.prototype.slice.call(tabs);
      var next = list[(list.indexOf(t) + (e.key === 'ArrowRight' ? 1 : list.length - 1)) % list.length];
      select(next); next.focus();
    });
  });
  if (tabs.length) {
    var isWindows = /Windows/.test(navigator.userAgent);
    select(tabs[isWindows ? 1 : 0]);
  }

  // Copy buttons.
  document.querySelectorAll('.copy-btn').forEach(function (btn) {
    btn.addEventListener('click', function () {
      var text = btn.parentNode.querySelector('pre').innerText.replace(/\s+#.*$/gm, '');
      navigator.clipboard.writeText(text).then(function () {
        btn.textContent = 'Copied';
        setTimeout(function () { btn.textContent = 'Copy'; }, 1600);
      }, function () { btn.textContent = 'Select and copy'; });
    });
  });
})();

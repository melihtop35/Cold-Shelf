(function () {
  var sent = false;
  var verificationSeen = false;
  function tryExtractEpic() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (window.location.protocol !== 'https:' || window.location.port || host !== 'www.epicgames.com') return;

    if (path === '/id/api/redirect') {
      var text = (document.body && (document.body.innerText || document.body.textContent)) || '';
      try {
        var parsed = JSON.parse(text);
        if (parsed && parsed.authorizationCode) {
          sent = true;
          var q = new URLSearchParams();
          q.set('store', 'epic');
          q.set('nonce', '__COLD_SHELF_CALLBACK_NONCE__');
          q.set('code', String(parsed.authorizationCode));
          window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
        }
      } catch (_) {}
      return;
    }

    if (path.indexOf('/id/') !== 0) return;
    var fields = Array.prototype.filter.call(document.querySelectorAll('input'), function (input) {
      return !input.disabled && input.type !== 'hidden' && input.getClientRects().length > 0;
    });
    var hasCodeField = fields.some(function (input) {
      return input.autocomplete === 'one-time-code';
    });
    var singleDigitFields = fields.filter(function (input) {
      return input.maxLength === 1;
    });
    var hasVerification = hasCodeField || singleDigitFields.length === 6;
    if (hasVerification && !verificationSeen) {
      verificationSeen = true;
      window.location.href = 'https://coldshelf.internal/close-social-popups?nonce=__COLD_SHELF_CALLBACK_NONCE__';
    } else if (!hasVerification) {
      verificationSeen = false;
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractEpic);
  setInterval(tryExtractEpic, 800);
})();

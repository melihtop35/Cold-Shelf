(function () {
  var verificationSeen = false;
  function closeCompletedSocialLogin() {
    if ((window.location.hostname || '').toLowerCase() !== 'signin.ea.com') return;

    var fields = Array.prototype.filter.call(document.querySelectorAll('input'), function (input) {
      return !input.disabled && input.type !== 'hidden' && input.getClientRects().length > 0;
    });
    var hasCodeField = fields.some(function (input) {
      return input.autocomplete === 'one-time-code';
    });
    var text = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ').toLowerCase();
    var hasVerification = hasCodeField ||
      (text.indexOf('verify your identity') !== -1 && text.indexOf('send code') !== -1);
    if (hasVerification && !verificationSeen) {
      verificationSeen = true;
      window.location.href = 'https://coldshelf.internal/close-social-popups?nonce=__COLD_SHELF_CALLBACK_NONCE__';
    } else if (!hasVerification) {
      verificationSeen = false;
    }
  }
  window.addEventListener('DOMContentLoaded', closeCompletedSocialLogin);
  setInterval(closeCompletedSocialLogin, 750);
})();

(function () {
  var verificationSeen = false;
  function closeCompletedSocialLogin() {
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (host !== 'connect.ubisoft.com' || path.indexOf('/login') !== 0) return;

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
  window.addEventListener('DOMContentLoaded', closeCompletedSocialLogin);
  setInterval(closeCompletedSocialLogin, 800);
})();

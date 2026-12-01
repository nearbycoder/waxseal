// License recovery: POST {email} to the license service; always the same neutral answer.

import { kicker } from '../templates/ui.mjs';

export default function recover(ctx) {
  const { url, config } = ctx;
  const configured = !!config.apiBase;
  const body = `<section class="page-head" aria-labelledby="recover-title">
  <div class="wrap">
    ${kicker('', 'Recover')}
    <h1 id="recover-title">Recover your <em>license.</em></h1>
    <p class="lede">Enter the email address you used at checkout. If it has a Waxseal license, we’ll send the key there again.</p>
  </div>
</section>
<section class="recover" aria-label="Recover a license">
  <div class="wrap">
    <div class="recover-card">
      <form class="recover-form" id="recover-form" novalidate data-recover>
        <div class="field">
          <label for="recover-email">Email</label>
          <div class="field-row">
            <input id="recover-email" name="email" type="email" autocomplete="email" inputmode="email" required spellcheck="false" aria-describedby="recover-error"${configured ? '' : ' disabled'}>
            <button class="btn btn-wax" type="submit"${configured ? '' : ' disabled'}>Send my license</button>
          </div>
          <p class="field-error" id="recover-error" hidden></p>
        </div>
        <div class="recover-status" role="status" aria-live="polite" data-recover-status>${
          configured
            ? ''
            : `<p class="pay-closed"><strong>License recovery isn’t live yet.</strong> It opens with checkout.</p>`
        }</div>
      </form>
      <div class="recover-done" data-recover-done hidden tabindex="-1">
        <p class="lede">Check your inbox.</p>
        <p>If <strong data-recover-email></strong> has a Waxseal license, the key is on its way. It can take a few minutes; check your spam folder too.</p>
        <p><button class="link-button" type="button" data-recover-again>Use a different address</button></p>
      </div>
      <p class="recover-note">Your key is a single line of text that starts with <code>WAX1-</code>. It works offline, so there’s nothing to sign in to. Bought within the last ${ctx.product.refundDays} days and want your money back instead? See the <a href="${url('/refund/')}">refund policy</a>.</p>
    </div>
  </div>
</section>`;

  return {
    path: '/recover/',
    title: 'Recover a license',
    description: 'Lost your Waxseal license key? Enter the email address you bought it with and we’ll send it again.',
    ogImage: 'recover.png',
    bodyClass: 'page-recover',
    scripts: ['recover'],
    body,
  };
}

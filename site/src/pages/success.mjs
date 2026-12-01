// After checkout: Stripe returns here with ?payment_intent=…&payment_intent_client_secret=…
// The page polls the license service until the key is ready, then shows it.

import { icon, kicker } from '../templates/ui.mjs';

export default function success(ctx) {
  const { url, product } = ctx;
  const body = `<section class="page-head page-head-success" aria-labelledby="success-title">
  <div class="wrap">
    ${kicker('', 'Checkout')}
    <h1 id="success-title">Your <em>license.</em></h1>
  </div>
</section>
<section class="success" aria-label="License">
  <div class="wrap">
    <div class="success-root" data-success data-download-url="${url('/#download')}">

      <div class="state" data-state="empty">
        <p class="lede">This page shows your license key after you buy Waxseal.</p>
        <p>If you have already bought a license, the key is in your email. You can also <a href="${url('/recover/')}">have it sent again</a>. Otherwise, <a href="${url('/buy/')}">buy a license</a> or <a href="${url('/#download')}">download the free trial</a>.</p>
      </div>

      <div class="state" data-state="pending" hidden>
        <p class="lede state-pending"><span class="pending-mark" aria-hidden="true"></span>Sealing your license…</p>
        <p>Your payment went through. We’re preparing your key; this usually takes a few seconds.</p>
        <p class="pending-slow" data-slow hidden>This is taking longer than usual. You can leave this page open; your key will also arrive by email.</p>
      </div>

      <div class="state" data-state="ready" hidden>
        <p class="lede">Thank you for buying Waxseal.</p>
        <h2 class="state-title" tabindex="-1" data-ready-title>Your license key</h2>
        <div class="keybox">
          <code class="license-key" id="license-key" data-license-key></code>
        </div>
        <div class="key-actions">
          <button class="btn btn-line" type="button" data-copy>${icon('copy', { size: 18 })}<span data-copy-label>Copy key</span></button>
          <a class="btn btn-wax" href="waxseal://activate" data-open-app>${icon('open', { size: 18 })}Open in Waxseal</a>
        </div>
        <p class="key-copied vh" role="status" aria-live="polite" data-copy-status></p>
        <p class="key-email">We’ve also emailed it to <strong data-license-email>your address</strong>. Keep it somewhere safe.</p>
        <h3>Activate Waxseal</h3>
        <ol class="steps">
          <li><strong>Install Waxseal</strong> if you haven’t already: <a href="${url('/#download')}">download it here</a>.</li>
          <li><strong>Click “Open in Waxseal”.</strong> The app opens its Activate dialog with your key filled in. Check it and confirm.</li>
          <li><strong>Or paste the key</strong> into Waxseal’s Activate dialog yourself. Line breaks and spaces in the key don’t matter.</li>
        </ol>
        <p class="steps-note">Activation happens offline: the key is checked on your computer and nothing is sent. Use it on up to ${product.computers === 3 ? 'three' : product.computers} of your own computers. If “Open in Waxseal” does nothing, the app isn’t installed yet.</p>
      </div>

      <div class="state" data-state="failed" hidden>
        <p class="lede">The payment didn’t go through.</p>
        <p>You have not been charged. You can <a href="${url('/buy/')}">try again</a> with another card or payment method.</p>
      </div>

      <div class="state" data-state="mismatch" hidden>
        <p class="lede">We couldn’t match this page to a payment.</p>
        <p>If you were charged, your key is on its way by email. You can also <a href="${url('/recover/')}">have it sent again</a> using the email address you paid with.</p>
      </div>

      <div class="state" data-state="unmatched" hidden>
        <p class="lede">Your payment went through, but we couldn’t match it to a license.</p>
        <p>Please reply to your email receipt and include this order reference, and we will send your key: <code class="order-ref" data-order-ref></code></p>
      </div>

      <div class="state" data-state="timeout" hidden>
        <p class="lede">Your key is taking longer than expected.</p>
        <p>Your payment is safe, and the key will arrive by email. You can also <button class="link-button" type="button" data-retry>check again</button> or <a href="${url('/recover/')}">have it sent again</a> in a few minutes.</p>
      </div>

      <div class="state" data-state="offline" hidden>
        <p class="lede">Checkout isn’t live yet.</p>
        <p>No purchase could have been made, so there is no key to show. The <a href="${url('/#download')}">free trial</a> is complete in the meantime.</p>
      </div>
    </div>
  </div>
</section>`;

  return {
    path: '/success/',
    title: 'Your license',
    description: 'Your Waxseal license key, shown after checkout, with instructions to activate it offline in the app.',
    ogImage: 'default.png',
    sitemap: false,
    bodyClass: 'page-success',
    scripts: ['success'],
    headExtra: '<meta name="referrer" content="no-referrer">',
    body,
  };
}

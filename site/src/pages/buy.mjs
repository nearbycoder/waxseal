// Checkout: a custom page with Stripe's Payment Element (Stripe.js loads only here,
// and only once the license service reports a publishable key).

import { currentPrice, icon, kicker, money, priceTag } from '../templates/ui.mjs';

export default function buy(ctx) {
  const { product, url, config } = ctx;
  const configured = !!config.apiBase;
  const price = currentPrice(product);
  const closedMessage = `<p class="pay-closed"><strong>Checkout isn’t live yet.</strong> Purchases will open here soon. In the meantime the <a href="${url('/#download')}">${product.trialDays}-day trial</a> is free and complete.</p>`;

  const body = `<section class="page-head" aria-labelledby="buy-title">
  <div class="wrap">
    ${kicker('', 'Checkout')}
    <h1 id="buy-title">Buy <em>Waxseal.</em></h1>
    <p class="lede">One license, paid once: every feature and every ${product.majorVersion}.x update, for one person on up to three of their own computers.</p>
  </div>
</section>
<section class="checkout" aria-label="Order and payment">
  <div class="wrap checkout-grid">
    <div class="order">
      <h2 class="order-title">Your order</h2>
      <div class="order-card">
        <div class="order-line">
          <p class="order-item">Waxseal ${product.majorVersion}<span>Personal license</span></p>
          <p class="order-price" data-price-tag>${priceTag(product)}</p>
        </div>
        ${product.launchPricing ? `<p class="order-launch">Launch price. Regular price <span data-regular-price>${money(product.regularPriceCents, product.currency)}</span>.</p>` : ''}
        <ul class="cert-list">
          <li>Every feature, for one person</li>
          <li>On up to three of your own computers</li>
          <li>All ${product.majorVersion}.x updates included</li>
          <li>Activated offline, with no account</li>
        </ul>
        <dl class="order-terms">
          <div><dt>Delivery</dt><dd>Your license key appears on the next page and arrives by email.</dd></div>
          <div><dt>Refunds</dt><dd>${product.refundDays} days, no questions asked. Reply to your receipt. <a href="${url('/refund/')}">Refund policy</a></dd></div>
          <div><dt>Terms</dt><dd>Buying means you accept the <a href="${url('/terms/')}">terms of sale and license</a>. See also the <a href="${url('/privacy/')}">privacy policy</a>.</dd></div>
        </dl>
      </div>
    </div>
    <div class="pay">
      <form class="pay-card" id="checkout-form" novalidate data-checkout data-trial-url="${url('/#download')}">
        <h2 class="pay-title">Payment</h2>
        <div class="pay-status" data-checkout-status role="status" aria-live="polite">${configured ? '<p class="pay-loading">Connecting to checkout…</p>' : closedMessage}</div>
        <div class="field">
          <label for="email">Email</label>
          <input id="email" name="email" type="email" autocomplete="email" inputmode="email" required spellcheck="false" aria-describedby="email-hint email-error" disabled>
          <p class="field-hint" id="email-hint">Your license key and receipt are sent here.</p>
          <p class="field-error" id="email-error" hidden></p>
        </div>
        <div class="field">
          <label for="name">Name <span class="optional">optional</span></label>
          <input id="name" name="name" type="text" autocomplete="name" maxlength="80" aria-describedby="name-hint" disabled>
          <p class="field-hint" id="name-hint">Printed on your license.</p>
        </div>
        <div class="field" role="group" aria-labelledby="payment-label">
          <p class="label" id="payment-label">Payment method</p>
          <div class="payment-element" id="payment-element">
            <p class="payment-placeholder">The secure payment form will appear here.</p>
          </div>
        </div>
        <button class="btn btn-wax btn-lg btn-block" type="submit" id="pay-button" disabled>
          <span data-pay-label>Pay <span data-price-now>${price}</span></span>
        </button>
        <p class="pay-error" id="pay-error" role="alert" hidden></p>
        <p class="pay-fine">${icon('lock', { size: 16 })}<span>Payments are processed by Stripe. Card details go straight to Stripe and never reach our servers.</span></p>
      </form>
    </div>
  </div>
</section>
<div class="testmode-bar" data-testmode${configured ? ' hidden' : ''}>
  <div class="wrap"><p><span class="testmode-label">Test mode</span> <span data-testmode-text>${configured ? '' : 'Checkout isn’t connected to a payment service yet. No payment can be made.'}</span></p></div>
</div>`;

  return {
    path: '/buy/',
    title: 'Buy a license',
    description: `Buy Waxseal: one license, paid once. ${price} at launch, every feature and all ${product.majorVersion}.x updates, on up to three of your computers. ${product.refundDays}-day refunds.`,
    ogTitle: 'Buy Waxseal — one license, paid once',
    ogImage: 'buy.png',
    bodyClass: 'page-buy',
    stripe: true,
    scripts: ['buy'],
    body,
  };
}

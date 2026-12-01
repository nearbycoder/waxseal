// Checkout with Stripe's Payment Element (deferred-intent flow).
//   GET  {apiBase}/api/config    → publishable key, price, test mode
//   POST {apiBase}/api/checkout  → PaymentIntent client secret
//   stripe.confirmPayment(...)   → Stripe redirects to /success/
// Stripe.js is loaded only after the license service answers.
(() => {
  const form = document.querySelector('[data-checkout]');
  if (!form) return;

  const body = document.body;
  const apiBase = (body.dataset.apiBase || '').replace(/\/+$/, '');
  const base = body.dataset.base || '';
  const status = form.querySelector('[data-checkout-status]');
  const email = form.querySelector('#email');
  const name = form.querySelector('#name');
  const emailError = form.querySelector('#email-error');
  const payButton = form.querySelector('#pay-button');
  const payError = form.querySelector('#pay-error');
  const mount = form.querySelector('#payment-element');
  const bar = document.querySelector('[data-testmode]');
  const barText = bar && bar.querySelector('[data-testmode-text]');
  const trialUrl = form.dataset.trialUrl || base + '/#download';

  let stripe = null;
  let elements = null;
  let config = null;
  let amount = 0;
  let busy = false;
  let idempotency = { email: null, key: null };

  const money = (cents, currency) => {
    const c = String(currency || 'usd').toLowerCase();
    const n = cents / 100;
    if (c === 'usd') return 'US$' + (Number.isInteger(n) ? n : n.toFixed(2));
    return new Intl.NumberFormat('en-US', { style: 'currency', currency: c.toUpperCase() }).format(n);
  };

  function showBar(text) {
    if (!bar) return;
    barText.textContent = text;
    bar.hidden = false;
  }

  function closed(reason) {
    setEnabled(false);
    status.innerHTML = '';
    const p = document.createElement('p');
    p.className = 'pay-closed';
    const strong = document.createElement('strong');
    strong.textContent = 'Checkout isn’t live yet.';
    const a = document.createElement('a');
    a.href = trialUrl;
    a.textContent = '14-day trial';
    p.append(strong, ' ' + (reason ? reason + ' ' : 'Purchases will open here soon. ') + 'In the meantime the ', a, ' is free and complete.');
    status.append(p);
    showBar('Checkout isn’t connected to a payment service yet. No payment can be made.');
  }

  function setEnabled(on) {
    email.disabled = !on;
    name.disabled = !on;
    payButton.disabled = !on;
  }

  function setBusy(on) {
    busy = on;
    payButton.disabled = on;
    payButton.setAttribute('aria-busy', String(on));
    const label = payButton.querySelector('[data-pay-label]');
    label.textContent = on ? 'Processing…' : 'Pay ' + money(amount, config && config.currency);
  }

  function showError(message) {
    payError.textContent = message;
    payError.hidden = !message;
  }

  async function api(path, options = {}, timeout = 15000) {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), timeout);
    try {
      const res = await fetch(apiBase + path, {
        ...options,
        signal: ctrl.signal,
        headers: { accept: 'application/json', ...(options.body ? { 'content-type': 'application/json' } : {}) },
      });
      let data = null;
      try {
        data = await res.json();
      } catch {
        /* not JSON */
      }
      return { ok: res.ok, status: res.status, data };
    } finally {
      clearTimeout(timer);
    }
  }

  function loadStripe() {
    return new Promise((resolve, reject) => {
      if (window.Stripe) return resolve(window.Stripe);
      const s = document.createElement('script');
      s.src = 'https://js.stripe.com/v3/';
      s.async = true;
      s.onload = () => (window.Stripe ? resolve(window.Stripe) : reject(new Error('Stripe.js unavailable')));
      s.onerror = () => reject(new Error('Stripe.js failed to load'));
      document.head.append(s);
    });
  }

  function appearance() {
    const cs = getComputedStyle(document.documentElement);
    const v = (n) => cs.getPropertyValue(n).trim();
    return {
      theme: 'flat',
      variables: {
        colorPrimary: v('--wax'),
        colorBackground: v('--paper'),
        colorText: v('--ink'),
        colorTextSecondary: v('--ink-2'),
        colorTextPlaceholder: v('--ink-3'),
        colorDanger: v('--danger'),
        colorIcon: v('--ink-2'),
        fontFamily: 'Inter, system-ui, sans-serif',
        fontSizeBase: '16px',
        fontWeightMedium: '600',
        borderRadius: '2px',
        spacingUnit: '4px',
        focusBoxShadow: '0 0 0 2px ' + v('--wax'),
        focusOutline: 'none',
      },
      rules: {
        '.Input': { border: '1px solid ' + v('--rule-strong'), boxShadow: 'none', padding: '12px' },
        '.Input:focus': { borderColor: v('--wax') },
        '.Label': { fontSize: '13px', fontWeight: '600', color: v('--ink') },
        '.Tab': { border: '1px solid ' + v('--rule-strong'), boxShadow: 'none', backgroundColor: v('--paper') },
        '.Tab--selected': { borderColor: v('--wax'), boxShadow: '0 0 0 1px ' + v('--wax') },
        '.Block': { border: '1px solid ' + v('--rule'), boxShadow: 'none' },
      },
    };
  }

  function chargeCents(c) {
    return c.launchPricing ? c.priceCents : c.regularPriceCents;
  }

  function updatePrices(c) {
    amount = chargeCents(c);
    const now = money(amount, c.currency);
    for (const el of document.querySelectorAll('[data-price-now], .order-price .price-now')) el.textContent = now;
    const was = document.querySelector('.order-price .price-was');
    if (was) was.hidden = !c.launchPricing;
    const launch = document.querySelector('.order-launch');
    if (launch) launch.hidden = !c.launchPricing;
    for (const el of document.querySelectorAll('[data-regular-price]')) el.textContent = money(c.regularPriceCents, c.currency);
  }

  async function init() {
    if (!apiBase) return closed('');
    let res;
    try {
      res = await api('/api/config', {}, 10000);
    } catch {
      return closed('');
    }
    if (!res.ok || !res.data || !res.data.publishableKey) return closed('');
    config = res.data;
    updatePrices(config);
    if (config.testMode) {
      showBar('Payments are in test mode. No real charge is made. Use card 4242 4242 4242 4242, any future date and any CVC.');
    }

    let StripeCtor;
    try {
      StripeCtor = await loadStripe();
    } catch {
      return closed('The payment form could not be loaded.');
    }
    stripe = StripeCtor(config.publishableKey);
    const fontUrl = new URL(base + '/assets/fonts/inter-roman.woff2', location.href).href;
    elements = stripe.elements({
      mode: 'payment',
      amount,
      currency: String(config.currency || 'usd').toLowerCase(),
      appearance: appearance(),
      fonts: [
        { family: 'Inter', src: 'url(' + fontUrl + ')', weight: '400' },
        { family: 'Inter', src: 'url(' + fontUrl + ')', weight: '600' },
      ],
    });
    const paymentElement = elements.create('payment', {
      layout: { type: 'tabs' },
      fields: { billingDetails: { email: 'never' } },
    });
    mount.textContent = '';
    paymentElement.mount(mount);
    paymentElement.on('ready', () => {
      status.textContent = '';
      setEnabled(true);
      setBusy(false);
    });
    paymentElement.on('loaderror', () => closed('The payment form could not be loaded.'));
    document.addEventListener('waxseal:theme', () => elements && elements.update({ appearance: appearance() }));
  }

  function validEmail() {
    const value = email.value.trim();
    const ok = value.length > 3 && email.checkValidity() && /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value);
    email.setAttribute('aria-invalid', String(!ok));
    emailError.textContent = ok ? '' : 'Enter the email address your license should be sent to.';
    emailError.hidden = ok;
    return ok;
  }
  email.addEventListener('blur', () => {
    if (email.value) validEmail();
  });

  function newKey() {
    if (window.crypto && crypto.randomUUID) return crypto.randomUUID();
    return Date.now().toString(36) + Math.random().toString(36).slice(2);
  }

  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (busy || !stripe || !elements) return;
    showError('');
    if (!validEmail()) {
      email.focus();
      return;
    }
    setBusy(true);
    try {
      const submitted = await elements.submit();
      if (submitted.error) {
        showError(submitted.error.message || 'Check your payment details.');
        return setBusy(false);
      }
      const addr = email.value.trim().toLowerCase();
      const fullName = name.value.trim();
      if (idempotency.email !== addr) idempotency = { email: addr, key: newKey() };

      let res;
      try {
        res = await api('/api/checkout', {
          method: 'POST',
          body: JSON.stringify({ email: addr, name: fullName || undefined, idempotencyKey: idempotency.key }),
        });
      } catch {
        res = null;
      }
      if (!res || !res.ok || !res.data || !res.data.clientSecret) {
        // The service's error body is {error: code, message}; the message is written for buyers.
        // After an error response Stripe remembers that outcome for the key, so use a new one;
        // after a timeout or network failure keep it, so a retry cannot create a second payment.
        if (res) idempotency = { email: null, key: null };
        const msg = res && res.data && typeof res.data.message === 'string' ? res.data.message : null;
        showError(msg || 'We couldn’t start the payment, and nothing was charged. Please try again.');
        return setBusy(false);
      }
      if (res.data.amount && res.data.amount !== amount) {
        amount = res.data.amount;
        elements.update({ amount });
      }
      const billing = { email: addr };
      if (fullName) billing.name = fullName;
      const result = await stripe.confirmPayment({
        elements,
        clientSecret: res.data.clientSecret,
        confirmParams: {
          return_url: new URL(base + '/success/', location.origin).href,
          payment_method_data: { billing_details: billing },
        },
      });
      // Only reached when confirmation fails immediately; success redirects.
      const err = result && result.error;
      showError(
        err && (err.type === 'card_error' || err.type === 'validation_error')
          ? err.message
          : 'Something went wrong with the payment, and nothing was charged. Please try again.',
      );
      setBusy(false);
    } catch {
      showError('Something went wrong with the payment, and nothing was charged. Please try again.');
      setBusy(false);
    }
  });

  init();
})();

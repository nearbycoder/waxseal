// License recovery. The service answers the same way whether or not the address
// has a license, and so does this page.
(() => {
  const form = document.querySelector('[data-recover]');
  if (!form) return;
  const apiBase = (document.body.dataset.apiBase || '').replace(/\/+$/, '');
  const input = form.querySelector('input[type="email"]');
  const button = form.querySelector('button[type="submit"]');
  const error = form.querySelector('.field-error');
  const status = form.querySelector('[data-recover-status]');
  const done = document.querySelector('[data-recover-done]');
  const doneEmail = done.querySelector('[data-recover-email]');
  const again = done.querySelector('[data-recover-again]');

  if (!apiBase) return;

  const setError = (msg) => {
    error.textContent = msg;
    error.hidden = !msg;
    input.setAttribute('aria-invalid', String(!!msg));
  };

  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    const email = input.value.trim();
    if (!email || !input.checkValidity() || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
      setError('Enter the email address you used at checkout.');
      input.focus();
      return;
    }
    setError('');
    status.textContent = 'Sending…';
    button.disabled = true;
    let res = null;
    try {
      const ctrl = new AbortController();
      const timer = setTimeout(() => ctrl.abort(), 15000);
      res = await fetch(apiBase + '/api/recover', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify({ email }),
        signal: ctrl.signal,
      });
      clearTimeout(timer);
    } catch {
      res = null;
    }
    button.disabled = false;
    if (!res || res.status >= 500) {
      status.textContent = 'We couldn’t reach the license service. Please try again in a few minutes.';
      return;
    }
    if (res.status === 429) {
      status.textContent = 'That’s a lot of requests in a short time. Please wait a few minutes and try again.';
      return;
    }
    status.textContent = '';
    doneEmail.textContent = email;
    form.hidden = true;
    done.hidden = false;
    done.focus();
  });

  again.addEventListener('click', () => {
    done.hidden = true;
    form.hidden = false;
    input.value = '';
    input.focus();
  });
})();

/**
 * Plain-text and HTML bodies for the two emails the service sends. Voice per docs/spec/brand.md:
 * calm, exact, short declarative sentences, no exclamation marks, no emoji.
 */

export interface RenderedEmail {
  subject: string;
  text: string;
  html: string;
}

export interface LicenseEmailInput {
  licenseKey: string;
  activationUrl: string;
  licenseId: string;
  email: string;
  name: string;
  paymentIntentId: string;
  siteUrl: string;
}

export interface RecoveryEmailLicense {
  licenseKey: string;
  activationUrl: string;
  licenseId: string;
  /** License `iat`, Unix seconds. */
  issuedAt: number;
}

export interface RecoveryEmailInput {
  email: string;
  licenses: readonly RecoveryEmailLicense[];
  siteUrl: string;
}

export function siteLinks(siteUrl: string): { download: string; recover: string; refund: string } {
  const base = siteUrl.replace(/\/+$/, "");
  return { download: `${base}/#download`, recover: `${base}/recover/`, refund: `${base}/refund/` };
}

const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];

/** "30 November 2026" (UTC). */
export function formatDate(unixSeconds: number): string {
  const date = new Date(unixSeconds * 1000);
  return `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]} ${date.getUTCFullYear()}`;
}

export function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

const ACTIVATE_HELP =
  "Activation happens on your computer; Waxseal does not contact a server to check the key.";

export function licenseEmail(input: LicenseEmailInput): RenderedEmail {
  const links = siteLinks(input.siteUrl);
  const holder = input.name ? `${input.name} <${input.email}>` : input.email;
  const subject = "Your Waxseal license";

  const text = [
    "Thank you for buying Waxseal.",
    "",
    "Your license key:",
    "",
    input.licenseKey,
    "",
    "To activate, open this link on a computer where Waxseal is installed:",
    "",
    input.activationUrl,
    "",
    "Or open Waxseal, choose Activate, and paste the key.",
    ACTIVATE_HELP,
    "",
    "The license covers one person on up to three of their own computers, and",
    "includes every 1.x update.",
    "",
    `Licensed to: ${holder}`,
    `License ID: ${input.licenseId}`,
    `Order reference: ${input.paymentIntentId}`,
    "",
    `Download Waxseal: ${links.download}`,
    `Have this key sent again: ${links.recover}`,
    `Refunds within 14 days of purchase: ${links.refund}`,
    "",
    "Waxseal",
    "",
  ].join("\n");

  const html = layout(
    subject,
    [
      paragraph("Thank you for buying Waxseal."),
      paragraph("Your license key:", "0 0 8px"),
      keyBlock(input.licenseKey),
      button(input.activationUrl, "Open in Waxseal"),
      paragraph(
        `The button opens Waxseal on a computer where it is installed. You can also open Waxseal, choose Activate, and paste the key. ${ACTIVATE_HELP}`,
      ),
      paragraph("The license covers one person on up to three of their own computers, and includes every 1.x update."),
      rule(),
      small(`Licensed to ${holder}`),
      small(`License ID ${input.licenseId} · Order reference ${input.paymentIntentId}`),
      footerLinks([
        [links.download, "Download Waxseal"],
        [links.recover, "Have this key sent again"],
        [links.refund, "Refunds within 14 days"],
      ]),
    ].join("\n"),
  );

  return { subject, text, html };
}

export function recoveryEmail(input: RecoveryEmailInput): RenderedEmail {
  const links = siteLinks(input.siteUrl);
  const many = input.licenses.length > 1;
  const noun = many ? "license keys" : "license key";
  const subject = `Your Waxseal ${noun}`;
  const intro = `Someone asked us to send the Waxseal ${noun} bought with ${input.email}. ${many ? "Here they are." : "Here it is."}`;

  const textBlocks = input.licenses.map((license) =>
    [
      `License ${license.licenseId}, bought ${formatDate(license.issuedAt)}:`,
      "",
      license.licenseKey,
      "",
      `Activate: ${license.activationUrl}`,
    ].join("\n"),
  );
  const text = [
    intro,
    "",
    ...textBlocks.flatMap((block) => [block, ""]),
    "To activate, open the link on a computer where Waxseal is installed, or open Waxseal,",
    "choose Activate, and paste the key.",
    "",
    "If you did not ask for this, you can ignore this email. Nothing about your license",
    "has changed.",
    "",
    `Download Waxseal: ${links.download}`,
    "",
    "Waxseal",
    "",
  ].join("\n");

  const htmlBlocks = input.licenses.map((license) =>
    [
      paragraph(`License ${license.licenseId}, bought ${formatDate(license.issuedAt)}:`, "0 0 8px"),
      keyBlock(license.licenseKey),
      button(license.activationUrl, "Open in Waxseal"),
    ].join("\n"),
  );
  const html = layout(
    subject,
    [
      paragraph(intro),
      ...htmlBlocks,
      paragraph("The button opens Waxseal on a computer where it is installed. You can also open Waxseal, choose Activate, and paste the key."),
      paragraph("If you did not ask for this, you can ignore this email. Nothing about your license has changed."),
      rule(),
      footerLinks([[links.download, "Download Waxseal"]]),
    ].join("\n"),
  );

  return { subject, text, html };
}

// --- HTML pieces. Inline styles only; colors from the brand palette ("Paper"). ---------------

const SERIF = "Georgia,'Times New Roman',serif";
const SANS = "-apple-system,'Segoe UI',Helvetica,Arial,sans-serif";
const MONO = "'IBM Plex Mono',Menlo,Consolas,'Liberation Mono',monospace";

function layout(title: string, body: string): string {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(title)}</title>
</head>
<body style="margin:0;padding:0;background-color:#F6F1E7;color:#1D1A16;">
<div style="max-width:560px;margin:0 auto;padding:40px 24px;font-family:${SERIF};font-size:17px;line-height:1.55;color:#1D1A16;">
<p style="margin:0 0 28px;font-family:${SANS};font-size:12px;letter-spacing:0.12em;text-transform:uppercase;color:#7A7064;">Waxseal</p>
${body}
</div>
</body>
</html>
`;
}

function paragraph(text: string, margin = "0 0 16px"): string {
  return `<p style="margin:${margin};">${escapeHtml(text)}</p>`;
}

function keyBlock(licenseKey: string): string {
  return `<p style="margin:0 0 20px;padding:14px 16px;background-color:#EFE7D8;border:1px solid #D8CCB6;font-family:${MONO};font-size:13px;line-height:1.5;word-break:break-all;color:#1D1A16;">${escapeHtml(licenseKey)}</p>`;
}

function button(href: string, label: string): string {
  return `<p style="margin:0 0 24px;"><a href="${escapeHtml(href)}" style="display:inline-block;padding:11px 18px;background-color:#8B2A22;color:#FFFFFF;text-decoration:none;border-radius:4px;font-family:${SANS};font-size:15px;">${escapeHtml(label)}</a></p>`;
}

function rule(): string {
  return `<hr style="border:none;border-top:1px solid #D8CCB6;margin:28px 0;">`;
}

function small(text: string): string {
  return `<p style="margin:0 0 6px;font-family:${SANS};font-size:13px;color:#4A433B;">${escapeHtml(text)}</p>`;
}

function footerLinks(links: ReadonlyArray<readonly [string, string]>): string {
  const items = links
    .map(([href, label]) => `<a href="${escapeHtml(href)}" style="color:#24425E;">${escapeHtml(label)}</a>`)
    .join(" &middot; ");
  return `<p style="margin:16px 0 0;font-family:${SANS};font-size:13px;color:#4A433B;">${items}</p>`;
}

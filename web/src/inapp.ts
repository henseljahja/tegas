/**
 * Whether the page runs inside another app's built-in browser, where a login
 * often fails or is blocked. A guess from the user agent.
 */
export function inAppBrowser(userAgent: string): boolean {
  const named =
    /FBAN|FBAV|FB_IAB|Instagram|Line\/|MicroMessenger|WhatsApp|Snapchat|Twitter|LinkedInApp|BytedanceWebview|musical_ly|TikTok|GSA\//;
  // An Android web view says `wv`. An iOS web view leaves out `Safari/`.
  const androidView = /Android.*; wv\)/;
  const iosView = /(iPhone|iPad|iPod)(?!.*Safari\/)/;
  return named.test(userAgent) || androidView.test(userAgent) || iosView.test(userAgent);
}

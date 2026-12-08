/**
 * Whether a page's top block (title, tabs, home stage row) stays pinned under the app bar: a window wider than 600px
 * and at least 42 text sizes tall (672px at 100%, 1008px at 150%), which a media query cannot see.
 */
export const canPinTop = () =>
  innerWidth > 600 && innerHeight >= 42 * parseFloat(getComputedStyle(document.documentElement).fontSize)

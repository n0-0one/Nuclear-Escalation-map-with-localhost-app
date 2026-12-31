/** Phones and tablets: there is no game on them to connect to. An iPad calls itself a Mac. */
export const handheld = /iPhone|iPad|Android|Mobile/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);

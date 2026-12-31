// Where the browser version begins. A phone or tablet gets the light page: it has
// no game of its own, so it shows the maps, a demo battle, and how to get the
// live map on it. Everything else gets the whole interface.

import { handheld } from "./device";

if (handheld && !new URLSearchParams(location.search).has("full")) import("../phone/web");
else import("../main");

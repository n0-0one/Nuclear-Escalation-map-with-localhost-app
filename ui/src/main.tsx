import { render } from "preact";
import "./style.css";
import { App } from "./App";
import { Overlay } from "./Overlay";
import { startHealth } from "./health";
import { secretIpad } from "./remote";
import { start } from "./store";
import { isDesktop, isWeb } from "./transport";
import { Safe } from "./ui/Safe";

if (secretIpad && !isDesktop && !isWeb && location.pathname === "/") {
  // The app took it for a computer; the page for tablets is much lighter.
  location.replace(`./phone${location.hash}`);
} else {
  startHealth();
  start();
  const overlay = new URLSearchParams(location.search).has("overlay");
  if (overlay) document.documentElement.classList.add("overlay-window");
  render(<Safe name="Window" all>{overlay ? <Overlay /> : <App />}</Safe>, document.getElementById("app")!);
}

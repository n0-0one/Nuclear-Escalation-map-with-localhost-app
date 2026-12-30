import { render } from "preact";
import "./style.css";
import { App } from "./App";
import { Overlay } from "./Overlay";
import { startHealth } from "./health";
import { start } from "./store";
import { Safe } from "./ui/Safe";

startHealth();
start();
const overlay = new URLSearchParams(location.search).has("overlay");
if (overlay) document.documentElement.classList.add("overlay-window");
render(<Safe name="Window" all>{overlay ? <Overlay /> : <App />}</Safe>, document.getElementById("app")!);

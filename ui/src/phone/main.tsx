import { render } from "preact";
import "./phone.css";
import { start } from "../store";
import { startAwake } from "./awake";
import { followLite } from "./live";
import { PhoneApp } from "./PhoneApp";

start(followLite);
startAwake();
render(<PhoneApp />, document.getElementById("app")!);

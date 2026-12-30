// What the window shows when a newer version of the app is out.

import { shell } from "../transport";
import { Icon } from "./shared";
import { appUpdate, bannerShown, installUpdate, putOffUpdate, updateError, updating } from "./updates";

/** The small button at the top right: there for as long as a newer version is out. */
export function UpdateChip() {
  const update = appUpdate.value, work = updating.value, error = updateError.value;
  if (!update?.newer) return null;
  return (
    <button
      class={`update material ${error ? "failed" : ""}`}
      onClick={installUpdate}
      disabled={!!work}
      title={error ?? `Version ${update.latest} is ready. One click downloads it, installs it and restarts the app; your settings are kept.`}
    >
      {work ? <span class="spin" /> : Icon.download}
      {work ? (work.restarting ? "Restarting…" : `Downloading ${work.percent}%`) : error ? "Update failed · Try again" : `Update to ${update.latest}`}
    </button>
  );
}

/** The message nobody can miss. It waits until a battle is over (see `bannerShown`). */
export function UpdateBanner() {
  const update = appUpdate.value, work = updating.value;
  if (!bannerShown.value || !update) return null;
  if (work) {
    return (
      <div class="banner material" role="status">
        <span>
          <b>{work.restarting ? `Restarting with version ${update.latest}` : `Downloading version ${update.latest}`}</b>
          <progress max={100} value={work.restarting ? 100 : work.percent} />
        </span>
      </div>
    );
  }
  const trouble = updateError.value ?? (update.stuck ? "It did not go through last time. A security program may have stopped it." : null);
  return (
    <div class="banner material" role="status">
      <span>
        <b>{trouble ? `Version ${update.latest} is not installed yet` : `Version ${update.latest} is out`}</b>
        <small>{trouble ?? "One click: the app downloads it and restarts. Your settings stay."}</small>
      </span>
      <button onClick={installUpdate}>{trouble ? "Try again" : "Update now"}</button>
      {trouble && <button class="plain" onClick={() => shell("open_release_page").catch(() => {})}>Download it yourself</button>}
      <button class="plain" onClick={putOffUpdate}>Later</button>
    </div>
  );
}

// Keeps a mistake in one part of the window from taking the rest with it: only
// that part disappears for a moment and is then drawn afresh.

import { Component, type ComponentChildren } from "preact";
import { reportProblem } from "../health";

interface Props { name: string; /** This is the whole window: when it keeps failing, the page is loaded again. */ all?: boolean; children: ComponentChildren }

export class Safe extends Component<Props, { failed: boolean }> {
  state = { failed: false };
  private timer = 0;
  private times = 0;
  private last = 0;

  componentDidCatch(error: unknown) {
    reportProblem(`${this.props.name}: ${(error as Error)?.stack ?? error}`);
    // a mistake that comes back at once is tried less and less often
    const now = Date.now();
    this.times = now - this.last < 10_000 ? this.times + 1 : 0;
    this.last = now;
    if (this.props.all && this.times > 4) location.reload();
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.setState({ failed: false }), Math.min(5000, 250 * 2 ** this.times));
    this.setState({ failed: true });
  }
  componentWillUnmount() {
    clearTimeout(this.timer);
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

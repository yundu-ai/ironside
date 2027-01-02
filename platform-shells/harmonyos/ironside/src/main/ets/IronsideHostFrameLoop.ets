// IronsideHostFrameLoop.ets
// Shared 120Hz DisplaySync + timer fallback frame loop for HarmonyOS host views.

import displaySync from '@ohos.graphics.displaySync';
import ironsideNative from 'libironside_napi.so';

export class IronsideHostFrameLoop {
  private clockStartMs: number = 0;
  private tickTimerId: number = -1;
  private frameSync: displaySync.DisplaySync | null = null;
  private frameSyncActive: boolean = false;
  private pendingFrameRender: boolean = false;

  resetClock(): void {
    this.clockStartMs = Date.now();
  }

  currentTimestampMs(): number {
    return Math.max(0, Date.now() - this.clockStartMs);
  }

  markDirty(): void {
    this.pendingFrameRender = true;
  }

  ensureRunning(isAlive: () => boolean, onSyncAndRender: () => void): void {
    if (!isAlive() || this.frameSyncActive) {
      return;
    }
    if (!this.pendingFrameRender && ironsideNative.nextDeadlineMs() < 0) {
      return;
    }
    if (this.frameSync === null) {
      try {
        const ds = displaySync.create();
        ds.setExpectedFrameRateRange({ expected: 120, min: 60, max: 120 });
        ds.on('frame', () => {
          this.handleTick(isAlive, onSyncAndRender);
        });
        this.frameSync = ds;
      } catch {
        // Fallback to timer if DisplaySync is unavailable on a preview host.
        this.tickTimerId = setInterval(() => {
          this.handleTick(isAlive, onSyncAndRender);
        }, 11);
        this.frameSyncActive = true;
        return;
      }
    }
    this.frameSyncActive = true;
    this.frameSync.start();
  }

  stop(): void {
    this.frameSyncActive = false;
    this.pendingFrameRender = false;
    if (this.frameSync !== null) {
      try {
        this.frameSync.stop();
      } catch {
        // Ignore stop errors during teardown.
      }
    }
    if (this.tickTimerId !== -1) {
      clearInterval(this.tickTimerId);
      this.tickTimerId = -1;
    }
  }

  private handleTick(isAlive: () => boolean, onSyncAndRender: () => void): void {
    if (!isAlive()) {
      this.stop();
      return;
    }
    const hadPending = this.pendingFrameRender;
    this.pendingFrameRender = false;
    const advanced = ironsideNative.advanceTime(this.currentTimestampMs()) === 1;
    if (hadPending || advanced) {
      // Coalesce ArkUI overlay updates + GPU swap_buffers inside the same VSync window.
      onSyncAndRender();
    }
    if (!this.pendingFrameRender && ironsideNative.nextDeadlineMs() < 0) {
      this.stop();
    }
  }
}

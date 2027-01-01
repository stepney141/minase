import type { MoveSoundKind } from "./types";

export interface OscillatorNodeLike {
  type: OscillatorType;
  readonly frequency: { value: number; setValueAtTime?(value: number, time: number): void };
  connect(destination: unknown): void;
  start(when?: number): void;
  stop(when?: number): void;
}

export interface GainNodeLike {
  readonly gain: {
    value: number;
    setValueAtTime(value: number, time: number): void;
    exponentialRampToValueAtTime(value: number, time: number): void;
  };
  connect(destination: unknown): void;
}

export interface AudioContextLike {
  readonly currentTime: number;
  readonly state: AudioContextState;
  readonly destination: unknown;
  resume(): Promise<void>;
  createOscillator(): OscillatorNodeLike;
  createGain(): GainNodeLike;
}

export interface SoundController {
  isEnabled(): boolean;
  setEnabled(enabled: boolean): void;
  unlock(): Promise<void>;
  play(kind: MoveSoundKind): Promise<void>;
}

export function createSoundController(
  createContext: (() => AudioContextLike | undefined) | undefined,
  initialEnabled: boolean,
): SoundController {
  let enabled = initialEnabled;
  let context: AudioContextLike | undefined;

  async function ensureContext(): Promise<AudioContextLike | undefined> {
    try {
      context ??= createContext?.();
      if (!context || context.state === "closed") return undefined;
      if (context.state === "suspended") await context.resume();
      return context;
    } catch (error) {
      if (
        typeof error === "object" && error !== null &&
        (("name" in error &&
          (error.name === "NotSupportedError" || error.name === "InvalidStateError" || error.name === "NotAllowedError")) ||
          ("message" in error && typeof error.message === "string" && /audio device/i.test(error.message)))
      ) {
        console.warn(error);
        return undefined;
      }
      throw error;
    }
  }

  return {
    isEnabled(): boolean {
      return enabled;
    },
    setEnabled(next: boolean): void {
      enabled = next;
    },
    async unlock(): Promise<void> {
      await ensureContext();
    },
    async play(kind: MoveSoundKind): Promise<void> {
      if (!enabled) return;
      const ctx = await ensureContext();
      if (!enabled || !ctx) return;
      const tones = kind === "move" ? [310] : kind === "promote" ? [660, 880] : [523, 659, 784];
      const duration = kind === "game_end" ? 0.25 : 0.075;
      tones.forEach((frequency, index) => {
        const start = ctx.currentTime + index * (kind === "promote" ? 0.05 : 0);
        const oscillator = ctx.createOscillator();
        const gain = ctx.createGain();
        oscillator.type = "triangle";
        oscillator.frequency.value = frequency;
        gain.gain.setValueAtTime(0.12 / tones.length, start);
        gain.gain.exponentialRampToValueAtTime(0.001, start + duration);
        oscillator.connect(gain);
        gain.connect(ctx.destination);
        oscillator.start(start);
        oscillator.stop(start + duration);
      });
    },
  };
}

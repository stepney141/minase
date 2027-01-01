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
  return {
    isEnabled(): boolean {
      return enabled;
    },
    setEnabled(next: boolean): void {
      enabled = next;
    },
    async unlock(): Promise<void> {
      context ??= createContext?.();
      if (context?.state === "suspended") await context.resume();
    },
    async play(kind: MoveSoundKind): Promise<void> {
      if (!enabled) return;
      context ??= createContext?.();
      if (!context || context.state === "closed") return;
      if (context.state === "suspended") await context.resume();
      if (!enabled) return;
      const tones = kind === "move" ? [310] : kind === "promote" ? [660, 880] : [523, 659, 784];
      const duration = kind === "game_end" ? 0.25 : 0.075;
      tones.forEach((frequency, index) => {
        const start = context!.currentTime + index * (kind === "promote" ? 0.05 : 0);
        const oscillator = context!.createOscillator();
        const gain = context!.createGain();
        oscillator.type = "triangle";
        oscillator.frequency.value = frequency;
        gain.gain.setValueAtTime(0.12 / tones.length, start);
        gain.gain.exponentialRampToValueAtTime(0.001, start + duration);
        oscillator.connect(gain);
        gain.connect(context!.destination);
        oscillator.start(start);
        oscillator.stop(start + duration);
      });
    },
  };
}

import type { Key } from "shogiground/types";

import { hasSingleStep, secondStepDests } from "./move-candidates";
import type { MoveCandidate } from "./move-candidates";

export type InputState =
  | { readonly kind: "idle" }
  | {
      readonly kind: "awaitingSecondStep";
      readonly from: Key;
      readonly mid: Key;
    };

export type InputEvent =
  | { readonly type: "select"; readonly key: Key }
  | { readonly type: "unselect"; readonly key: Key }
  | {
      readonly type: "moved";
      readonly orig: Key;
      readonly dest: Key;
      readonly promote: boolean;
    };

export type InputEffect =
  | { readonly type: "submit"; readonly usi: string }
  | {
      readonly type: "selectSecondStep";
      readonly mid: Key;
      readonly dests: readonly Key[];
    }
  | { readonly type: "restore" }
  | { readonly type: "none" };

export interface InputStep {
  readonly state: InputState;
  readonly effect: InputEffect;
}

const IDLE: InputState = { kind: "idle" };
const NONE: InputEffect = { type: "none" };

export function stepInput(
  state: InputState,
  event: InputEvent,
  candidates: readonly MoveCandidate[],
): InputStep {
  if (state.kind === "idle") {
    if (event.type !== "moved") {
      return { state, effect: NONE };
    }

    const dests = secondStepDests(candidates, event.orig, event.dest);
    if (dests.length > 0) {
      return {
        state: {
          kind: "awaitingSecondStep",
          from: event.orig,
          mid: event.dest,
        },
        effect: { type: "selectSecondStep", mid: event.dest, dests },
      };
    }

    return {
      state,
      effect: {
        type: "submit",
        usi: `${event.orig}${event.dest}${event.promote ? "+" : ""}`,
      },
    };
  }

  const dests = secondStepDests(candidates, state.from, state.mid);
  if (event.type === "moved") {
    if (event.orig !== state.mid || !dests.includes(event.dest)) {
      return { state, effect: NONE };
    }
    return {
      state: IDLE,
      effect: {
        type: "submit",
        usi: `${state.from}${state.mid}${event.dest}`,
      },
    };
  }

  if (event.type === "unselect") {
    if (event.key !== state.mid) {
      return { state, effect: NONE };
    }
    return hasSingleStep(candidates, state.from, state.mid)
      ? {
          state: IDLE,
          effect: { type: "submit", usi: `${state.from}${state.mid}` },
        }
      : { state: IDLE, effect: { type: "restore" } };
  }

  if (event.key === state.mid || dests.includes(event.key)) {
    return { state, effect: NONE };
  }
  return { state: IDLE, effect: { type: "restore" } };
}

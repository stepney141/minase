import type { Key } from "shogiground/types";

import type { BoardView } from "./board";
import type { Seat } from "./seat";
import { stepInput } from "./input-machine";
import {
  firstStepDests,
  parseMoveCandidates,
  promotionChoice,
  hasSingleStep,
} from "./move-candidates";
import type { InputEffect, InputEvent, InputState } from "./input-machine";
import type { MoveCandidate } from "./move-candidates";

export interface BoardInput {
  beginTurn(legalMoves: readonly string[]): void;
  endTurn(): void;
  onMove(orig: Key, dest: Key, promote: boolean): void;
  onSelect(key: Key): void;
  onUnselect(key: Key): void;
  movePromotionDialog(orig: Key, dest: Key): boolean;
  forceMovePromotion(orig: Key, dest: Key): boolean;
}

export interface SecondStepState {
  readonly active: boolean;
  readonly canFinishSingleStep: boolean;
}

const NO_SECOND_STEP: SecondStepState = { active: false, canFinishSingleStep: false };

export interface BoardInputOptions {
  readonly boardView: BoardView;
  readonly humanSeat: Seat;
  readonly submit: (usi: string) => void;
  readonly currentBoard: () => {
    readonly sfen: string;
    readonly lastMove?: string;
  };
  readonly onSecondStepChange?: (state: SecondStepState) => void;
}

export function createBoardInput({
  boardView,
  humanSeat,
  submit,
  currentBoard,
  onSecondStepChange,
}: BoardInputOptions): BoardInput {
  let candidates: readonly MoveCandidate[] = [];
  let state: InputState = { kind: "idle" };

  function applyEffect(effect: InputEffect): void {
    switch (effect.type) {
      case "submit":
        submit(effect.usi);
        return;
      case "selectSecondStep":
        boardView.setInput({
          color: humanSeat,
          dests: new Map([[effect.mid, effect.dests]]),
          selected: effect.mid,
        });
        return;
      case "restore": {
        const { sfen, lastMove } = currentBoard();
        boardView.setPosition(sfen, lastMove);
        boardView.setInput({
          color: humanSeat,
          dests: firstStepDests(candidates),
        });
        return;
      }
      case "none":
        return;
    }
  }

  function handle(event: InputEvent): void {
    const next = stepInput(state, event, candidates);
    const waitingChanged = state.kind !== next.state.kind;
    state = next.state;
    queueMicrotask(() => applyEffect(next.effect));
    if (waitingChanged) {
      onSecondStepChange?.(state.kind === "idle" ? NO_SECOND_STEP : {
        active: true,
        canFinishSingleStep: hasSingleStep(candidates, state.from, state.mid),
      });
    }
  }

  function isPromotionChoice(
    expected: "forced" | "optional",
    orig: Key,
    dest: Key,
  ): boolean {
    return (
      state.kind === "idle" &&
      promotionChoice(candidates, orig, dest) === expected
    );
  }

  return {
    beginTurn(legalMoves): void {
      candidates = parseMoveCandidates(legalMoves);
      state = { kind: "idle" };
      boardView.setInput({
        color: humanSeat,
        dests: firstStepDests(candidates),
      });
      onSecondStepChange?.(NO_SECOND_STEP);
    },
    endTurn(): void {
      state = { kind: "idle" };
      boardView.setInput(undefined);
      onSecondStepChange?.(NO_SECOND_STEP);
    },
    onMove(orig, dest, promote): void {
      handle({ type: "moved", orig, dest, promote });
    },
    onSelect(key): void {
      handle({ type: "select", key });
    },
    onUnselect(key): void {
      handle({ type: "unselect", key });
    },
    movePromotionDialog(orig, dest): boolean {
      return isPromotionChoice("optional", orig, dest);
    },
    forceMovePromotion(orig, dest): boolean {
      return isPromotionChoice("forced", orig, dest);
    },
  };
}

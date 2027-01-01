export type LanguageCode = "ja" | "en";
export type SeatCode = "black" | "white";
export type WorkspaceMode =
  | "human_vs_ai"
  | "ai_vs_ai"
  | "free_play"
  | "editor_standard"
  | "editor_mate"
  | "analysis"
  | "mate";

export type DiagramKindCode = "standard_game" | "mate_problem";
export type MoveSoundKind = "move" | "promote" | "game_end";

export type PersistedTimeLimitDto =
  | { readonly kind: "fixed_movetime"; readonly movetime_ms: number }
  | { readonly kind: "byoyomi"; readonly main_time_ms: number; readonly byoyomi_seconds: number };

export interface EngineSeatSettingsDto {
  readonly time_limit: PersistedTimeLimitDto;
  readonly threads: number;
  readonly usi_hash_mib: number;
  readonly multipv: number;
}

export interface HumanVsAiSettingsDto {
  readonly human_side: SeatCode;
  readonly time_limit: PersistedTimeLimitDto;
  readonly ponder: boolean;
  readonly engine_threads: number;
  readonly usi_hash_mib: number;
  readonly multipv: number;
}

export interface AiVsAiSettingsDto {
  readonly black: EngineSeatSettingsDto;
  readonly white: EngineSeatSettingsDto;
}

export interface DesktopSettingsDto {
  readonly window_width: number;
  readonly window_height: number;
  readonly language: LanguageCode;
  readonly rules: string;
  readonly sound_enabled: boolean;
  readonly human_vs_ai: HumanVsAiSettingsDto;
  readonly ai_vs_ai: AiVsAiSettingsDto;
}

export type SettingsStatusDto =
  | { readonly status: "ready"; readonly settings: DesktopSettingsDto }
  | {
      readonly status: "corrupted";
      readonly path: string;
      readonly error_kind: string;
      readonly message: string;
    };

export interface BranchChoiceDto {
  readonly node: number;
  readonly usi: string;
  readonly is_selected: boolean;
  readonly is_main_line: boolean;
}

export interface ActiveEntryDto {
  readonly node: number;
  readonly ply: number;
  readonly usi: string;
  readonly board_sfen: string;
  readonly eval_for_graph: string | null;
  readonly comment: string | null;
}

export interface VariationDto {
  readonly rank: number;
  readonly score: string | null;
  readonly pv: string;
}

export interface SearchDisplayDto {
  readonly depth: number | null;
  readonly score: string | null;
  readonly nodes: number | null;
  readonly nps: number | null;
  readonly variations: readonly VariationDto[];
}

export interface ClockSnapshotDto {
  readonly black_ms: number;
  readonly white_ms: number;
  readonly byoyomi_ms: number | null;
  readonly active_side: SeatCode | null;
  readonly pondering: boolean;
  readonly black_display_ms: number;
  readonly white_display_ms: number;
  readonly black_fixed: boolean;
  readonly white_fixed: boolean;
}

export interface MatchSummaryDto {
  readonly active: boolean;
  readonly kind: string | null;
  readonly human_side: SeatCode | null;
  readonly result: string | null;
  readonly termination: string | null;
  readonly winner: SeatCode | null;
}

export type AnalysisStatusDto =
  | { readonly kind: "inactive" }
  | {
      readonly kind: "running";
      readonly multipv: number;
      readonly target_ply: number;
      readonly side_to_move: SeatCode;
      readonly played_move: string | null;
      readonly search: SearchDisplayDto;
    }
  | { readonly kind: "terminal"; readonly reason: string };

export type MateGoalCode = "any" | "shortest" | "examine";
export type MateCheckCode = "all_royals" | "any_royal";

export interface MateSearchOptionsDto {
  readonly goal: MateGoalCode;
  readonly check: MateCheckCode;
  readonly cook_extra_plies: number;
  readonly limit_ms: number | null;
}

export interface MateNoteTrackDto {
  readonly index: number;
  readonly ply: number;
  readonly alternative: string;
  readonly continuation: readonly string[];
  readonly kind: string;
  readonly detail: Record<string, unknown>;
  readonly moves: readonly string[];
  readonly boards: readonly string[];
}

export type MateStatusDto =
  | {
      readonly state: "idle";
      readonly options: MateSearchOptionsDto;
      readonly tt_released: boolean;
    }
  | {
      readonly state: "running";
      readonly options: MateSearchOptionsDto;
      readonly visits: number | null;
      readonly nps: number | null;
      readonly time_ms: number | null;
      readonly tt_released: boolean;
    }
  | {
      readonly state: "finished";
      readonly options: MateSearchOptionsDto;
      readonly outcome: string;
      readonly principal_moves: readonly string[];
      readonly principal_boards: readonly string[];
      readonly shortest_exact: number | null;
      readonly shortest_upper_bound: number | null;
      readonly shortest_line: string | null;
      readonly shortest_reason: string | null;
      readonly notes_status: string | null;
      readonly notes_selection: string | null;
      readonly notes_reason: string | null;
      readonly notes: readonly MateNoteTrackDto[];
      readonly stats_line: string | null;
      readonly tt_released: boolean;
    };

export interface SessionSnapshotDto {
  readonly revision: number;
  readonly mode: WorkspaceMode;
  readonly diagram_kind: DiagramKindCode;
  readonly rules: string;
  readonly initial_sfen: string;
  readonly current_sfen: string;
  readonly usi_position: string;
  readonly current_node: number;
  readonly displayed_ply: number;
  readonly is_live: boolean;
  readonly side_to_move: SeatCode;
  readonly legal_moves: readonly string[];
  readonly entries: readonly ActiveEntryDto[];
  readonly branches_at_current: readonly BranchChoiceDto[];
  readonly is_dirty: boolean;
  readonly file_path: string | null;
  readonly search_black: SearchDisplayDto;
  readonly search_white: SearchDisplayDto;
  readonly clock: ClockSnapshotDto | null;
  readonly match_summary: MatchSummaryDto;
  readonly analysis: AnalysisStatusDto;
  readonly mate: MateStatusDto;
}

export interface BootstrapDto {
  readonly settings_status: SettingsStatusDto;
  readonly snapshot: SessionSnapshotDto | null;
}

export interface PositionPreviewDto {
  readonly sfen: string;
  readonly boards: readonly string[];
  readonly canonical_moves: readonly string[];
}

export type NavigationActionDto =
  | { readonly kind: "select_node"; readonly value: number }
  | { readonly kind: "select_ply"; readonly value: number }
  | { readonly kind: "step_back" }
  | { readonly kind: "step_forward" }
  | { readonly kind: "root" }
  | { readonly kind: "main_end" }
  | { readonly kind: "live" };

export interface ControllerTransitionDto {
  readonly snapshot: SessionSnapshotDto;
  readonly sound: MoveSoundKind | null;
}

export interface DesktopBackend {
  bootstrap(): Promise<BootstrapDto>;
  recoverCorruptedSettings(): Promise<BootstrapDto>;
  exitApp(): Promise<void>;
  updateSettings(settings: DesktopSettingsDto): Promise<SessionSnapshotDto>;
  setLanguage(language: LanguageCode, confirmAbortMatch: boolean): Promise<SessionSnapshotDto>;
  setSoundEnabled(enabled: boolean): Promise<DesktopSettingsDto>;
  setRules(rules: string, confirmDiscardDirty?: boolean): Promise<SessionSnapshotDto>;
  queryDestinations(boardSfen: string, square: string): Promise<readonly string[]>;
  previewPosition(baseSfen: string, moves: readonly string[], rules: string): Promise<PositionPreviewDto>;
  applyEditorPosition(input: string, kind: DiagramKindCode, confirmDiscardDirty: boolean): Promise<SessionSnapshotDto>;
  importSfenOrUsi(input: string, kind: DiagramKindCode, confirmDiscardDirty: boolean): Promise<SessionSnapshotDto>;
  exportCurrentSfen(): Promise<string>;
  exportUsiPosition(): Promise<string>;
  newKifu(rules: string | null, confirmDiscardDirty: boolean): Promise<SessionSnapshotDto>;
  openKifuDialog(confirmDiscardDirty: boolean): Promise<SessionSnapshotDto | null>;
  saveKifuDialog(saveAs: boolean): Promise<SessionSnapshotDto | null>;
  switchMode(target: WorkspaceMode, confirmAbortMatch: boolean): Promise<SessionSnapshotDto>;
  navigate(action: NavigationActionDto): Promise<SessionSnapshotDto>;
  startHumanVsAi(fromCurrentPosition: boolean): Promise<SessionSnapshotDto>;
  startAiVsAi(fromCurrentPosition: boolean): Promise<SessionSnapshotDto>;
  abortMatch(): Promise<SessionSnapshotDto>;
  resignHuman(): Promise<ControllerTransitionDto>;
  playMove(usiMove: string): Promise<ControllerTransitionDto>;
  setAnalysisMultiPv(multipv: number): Promise<SessionSnapshotDto>;
  startMateSearch(options: MateSearchOptionsDto): Promise<SessionSnapshotDto>;
  stopMateSearch(): Promise<SessionSnapshotDto>;
  subscribeError(listener: (error: { kind: string; message: string }) => void): Promise<() => void>;
  subscribeCloseRequested(listener: () => void): Promise<() => void>;
  subscribeState(listener: (transition: ControllerTransitionDto) => void): Promise<() => void>;
}

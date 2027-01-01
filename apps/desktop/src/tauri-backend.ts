import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ControllerTransitionDto, DesktopBackend } from "./types";

export { isTauri };
export const tauriBackend: DesktopBackend = {
  bootstrap: () => invoke("desktop_bootstrap"),
  recoverCorruptedSettings: () => invoke("desktop_recover_corrupted_settings"),
  exitApp: () => invoke("desktop_exit_app"),
  updateSettings: settings => invoke("desktop_update_settings", { settings }),
  setLanguage: (language, confirmAbortMatch) => invoke("desktop_set_language", { language, confirmAbortMatch }),
  setSoundEnabled: enabled => invoke("desktop_set_sound_enabled", { enabled }),
  setRules: (rules, confirmDiscardDirty = false) => invoke("desktop_set_rules", { rules, confirmDiscardDirty }),
  queryDestinations: (boardSfen, square) => invoke("desktop_query_destinations", { boardSfen, square }),
  previewPosition: (baseSfen, moves, rules) => invoke("desktop_preview_position", { baseSfen, moves, rules }),
  applyEditorPosition: (input, kind, confirmDiscardDirty) => invoke("desktop_apply_editor_position", { input, kind, confirmDiscardDirty }),
  importSfenOrUsi: (input, kind, confirmDiscardDirty) => invoke("desktop_import_sfen_or_usi", { input, kind, confirmDiscardDirty }),
  exportCurrentSfen: () => invoke("desktop_export_current_sfen"),
  exportUsiPosition: () => invoke("desktop_export_usi_position"),
  newKifu: (rules, confirmDiscardDirty) => invoke("desktop_new_kifu", { rules, confirmDiscardDirty }),
  openKifuDialog: confirmDiscardDirty => invoke("desktop_open_kifu_dialog", { confirmDiscardDirty }),
  saveKifuDialog: saveAs => invoke("desktop_save_kifu_dialog", { saveAs }),
  switchMode: (target, confirmAbortMatch) => invoke("desktop_switch_mode", { target, confirmAbortMatch }),
  setAnalysisMultiPv: multipv => invoke("desktop_set_analysis_multipv", { multipv }),
  startMateSearch: options => invoke("desktop_start_mate_search", { options }),
  stopMateSearch: () => invoke("desktop_stop_mate_search"),
  navigate: action => invoke("desktop_navigate", { action }),
  startHumanVsAi: fromCurrentPosition => invoke("desktop_start_human_vs_ai", { fromCurrentPosition }),
  startAiVsAi: fromCurrentPosition => invoke("desktop_start_ai_vs_ai", { fromCurrentPosition }),
  abortMatch: () => invoke("desktop_abort_match"),
  resignHuman: () => invoke("desktop_resign_human"),
  playMove: usiMove => invoke("desktop_play_move", { usiMove }),
  subscribeError: listener => listen<{kind: string; message: string}>("desktop://error", event => listener(event.payload)),
  subscribeCloseRequested: listener => listen("desktop://close-requested", () => listener()),
  subscribeState: listener => listen<ControllerTransitionDto>("desktop://state", event => listener(event.payload)),
};

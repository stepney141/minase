import type { DestinationQuery } from "@stepney141/minase-chushogi-ui/board";
import { destination_squares } from "../wasm/rules.js";
import { initializeRules } from "./rules-wasm";

export const fetchDestinations: DestinationQuery = async (board, square) => {
  await initializeRules();
  return destination_squares(board, square);
};

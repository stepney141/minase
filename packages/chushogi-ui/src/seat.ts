export const SEATS = ["black", "white"] as const;

export type Seat = (typeof SEATS)[number];

export type BoardOrientation = Seat;

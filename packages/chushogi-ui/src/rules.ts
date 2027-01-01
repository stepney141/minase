import { tr, type Localized } from "./i18n";

export const RULE_PRESETS = ["JCSA", "lishogi", "hachu"] as const;
export type RulePresetName = (typeof RULE_PRESETS)[number];

export type LionCounterOption =
  | "lion-counter:protected"
  | "lion-counter:protected-non-lion"
  | "lion-counter:unconditional-non-lion";

export type PromotionOption =
  | "promotion:standard"
  | "promotion:one-move-recovery"
  | "promotion:zone-with-entry-delay";

export type RepetitionOption =
  | "repetition:fourfold-draw"
  | "repetition:forbid-any"
  | "repetition:forbid-fourth";

export type ExhaustionOption =
  | "exhaustion:standard"
  | "exhaustion:none"
  | "exhaustion:immediate-bare-king";

export const RULE_MODIFIERS = [
  "kirin-promotion-recapture",
  "per-step-protection",
  "lance-last-rank-rescue",
  "go-between-last-rank-rescue",
  "deferred-pawn-last-rank-only",
  "forced-last-rank-promotion",
  "royal-capture-only",
] as const;
export type RuleModifierOption = (typeof RULE_MODIFIERS)[number];

export type RuleGroupKey = "lion-counter" | "promotion" | "repetition" | "exhaustion";

export interface RuleSelection {
  readonly lionCounter: LionCounterOption;
  readonly promotion: PromotionOption;
  readonly repetition: RepetitionOption;
  readonly exhaustion: ExhaustionOption;
  readonly modifiers: ReadonlySet<RuleModifierOption>;
}

interface PresetMetadata {
  readonly id: RulePresetName;
  readonly label: Localized;
  readonly description: Localized;
}

interface OptionMetadata<T extends string> {
  readonly value: T;
  readonly label: Localized;
  readonly chip: Localized;
  readonly description: Localized;
}

interface ModifierMetadata {
  readonly value: RuleModifierOption;
  readonly group: RuleGroupKey;
  readonly label: Localized;
  readonly chip: Localized;
  readonly description: Localized;
}

interface GroupMetadata<T extends string> {
  readonly key: RuleGroupKey;
  readonly field: "lionCounter" | "promotion" | "repetition" | "exhaustion";
  readonly label: Localized;
  readonly baseLegend: Localized;
  readonly modifierLegend: Localized;
  readonly note?: Localized;
  readonly standard: T;
  readonly options: readonly OptionMetadata<T>[];
}

export const PRESET_METADATA: readonly PresetMetadata[] = [
  {
    id: "JCSA",
    label: { ja: "JCSA標準", en: "JCSA standard" },
    description: {
      ja: "日本中将棋連盟の標準規則です。千日手のみLishogi式の4回反復裁定を採用します。",
      en: "Japan Chu Shogi Association standard rules, using Lishogi-style fourfold repetition.",
    },
  },
  {
    id: "lishogi",
    label: { ja: "Lishogi", en: "Lishogi" },
    description: {
      ja: "足条件なし先獅子、麒麟成獅子の取り返し、香車の最奥段救済、裸玉即時裁定、王駒実捕獲終局を採用します。",
      en: "Unconditional non-Lion ban, Kirin-Lion recapture, Lance last-rank rescue, immediate bare-king loss, and royal-capture-only win.",
    },
  },
  {
    id: "hachu",
    label: { ja: "HaChu既定", en: "HaChu defaults" },
    description: {
      ja: "HaChuの既定設定です。足条件なし先獅子、段階別足判定、HaChu式歩兵成り、最奥段強制成り、既出局面禁止、駒枯れなし、王駒実捕獲終局を採用します。",
      en: "HaChu defaults: unconditional non-Lion ban, per-step protection, HaChu Pawn promotion, forced last-rank promotion, no repeats, no exhaustion, and royal-capture-only win.",
    },
  },
];

const LION_GROUP: GroupMetadata<LionCounterOption> = {
  key: "lion-counter",
  field: "lionCounter",
  label: { ja: "獅子", en: "Lion" },
  baseLegend: { ja: "先獅子の制限", en: "Lion counter-capture rule" },
  modifierLegend: { ja: "獅子に関する追加特例", en: "Additional Lion exceptions" },
  note: {
    ja: "「足」とは、獅子が取られたと仮定した盤面で、その獅子のいた升に利いている味方駒の利き（裏足を含む）を指します。",
    en: "A Lion is “protected” when a friendly piece controls the square it stood on after capture (including discovered control).",
  },
  standard: "lion-counter:protected",
  options: [
    {
      value: "lion-counter:protected",
      label: { ja: "足条件付き先獅子", en: "Protected-Lion counter ban" },
      chip: { ja: "足条件付き先獅子", en: "Protected counter" },
      description: {
        ja: "非獅子に獅子を取られた直後の1手は、付け喰いを除き、足のある相手獅子をどの駒でも取れません。",
        en: "Right after a non-Lion captures your Lion, you cannot capture a protected opponent Lion with any piece (except via a valuable double capture).",
      },
    },
    {
      value: "lion-counter:protected-non-lion",
      label: { ja: "足条件付き先獅子（非獅子限定）", en: "Protected-Lion ban (non-Lion only)" },
      chip: { ja: "先獅子（非獅子限定）", en: "Protected (non-Lion)" },
      description: {
        ja: "足条件付きの先獅子禁止を非獅子による捕獲だけに限定し、獅子同士の捕獲は通常の獅子規則に従います。",
        en: "Applies the protected-Lion counter-capture ban only to non-Lion pieces; Lion-on-Lion captures follow the usual Lion rules.",
      },
    },
    {
      value: "lion-counter:unconditional-non-lion",
      label: { ja: "足条件なし先獅子（非獅子限定）", en: "Unconditional ban (non-Lion only)" },
      chip: { ja: "足条件なし先獅子", en: "Unconditional counter" },
      description: {
        ja: "非獅子に獅子を取られた直後の1手は、足の有無にかかわらず非獅子で相手獅子を取れません。",
        en: "Right after a non-Lion captures your Lion, you cannot capture the opponent's Lion with a non-Lion, whether or not it is protected.",
      },
    },
  ],
};

const PROMOTION_GROUP: GroupMetadata<PromotionOption> = {
  key: "promotion",
  field: "promotion",
  label: { ja: "成り", en: "Promotion" },
  baseLegend: { ja: "基本の成り方", en: "Base promotion rule" },
  modifierLegend: {
    ja: "最奥段（歩兵・香車・仲人）の特例",
    en: "Last-rank exceptions (Pawn, Lance, and Go-Between)",
  },
  note: {
    ja: "「敵陣」とは、相手側の最奥4段を指します。",
    en: "The promotion zone is the four ranks farthest from the player.",
  },
  standard: "promotion:standard",
  options: [
    {
      value: "promotion:standard",
      label: { ja: "連盟標準の成り", en: "Standard promotion" },
      chip: { ja: "標準の成り", en: "Standard promo" },
      description: {
        ja: "敵陣へ入る着手で成れます。不成後は、敵陣内や出陣時の捕獲、再入陣、および歩兵の最奥段到達で成る機会を得ます。",
        en: "Pieces promote on entering the zone. After declining, they can promote by capturing in or leaving the zone, re-entering, or (for Pawns) reaching the last rank.",
      },
    },
    {
      value: "promotion:one-move-recovery",
      label: { ja: "Hodges式成り権回復", en: "One-move promotion recovery" },
      chip: { ja: "1手後成り回復", en: "1-move recovery" },
      description: {
        ja: "敵陣内で不成を選んだ後、その駒を敵陣内でさらに1回動かすと、次の敵陣内の非捕獲移動でも成れます。",
        en: "After declining promotion inside the zone, moving that piece once more inside the zone restores non-capturing promotion on its next move inside the zone.",
      },
    },
    {
      value: "promotion:zone-with-entry-delay",
      label: { ja: "HaChu式の寛容な成り", en: "Zone promotion with entry delay" },
      chip: { ja: "敵陣内成り（1手待機）", en: "Zone promo (delay)" },
      description: {
        ja: "移動元か移動先が敵陣なら非捕獲でも成れます。入陣時に不成を選んだ場合のみ、その側の直後の1手番は非捕獲で成れません。",
        en: "A piece can promote without capturing if the move starts or ends in the zone; declining on entry delays non-capturing promotion for one turn.",
      },
    },
  ],
};

const REPETITION_GROUP: GroupMetadata<RepetitionOption> = {
  key: "repetition",
  field: "repetition",
  label: { ja: "反復", en: "Repetition" },
  baseLegend: { ja: "同一局面の反復", en: "Repetition rule" },
  modifierLegend: { ja: "追加特例", en: "Additional exceptions" },
  standard: "repetition:fourfold-draw",
  options: [
    {
      value: "repetition:fourfold-draw",
      label: { ja: "Lishogi式4回反復", en: "Fourfold repetition draw" },
      chip: { ja: "4回反復裁定", en: "4-fold draw" },
      description: {
        ja: "可逆手が12手以上続いた後の同一局面4回目は原則引き分けとし、一方だけが継続攻撃していた場合はその側の負けとします。",
        en: "After 12 reversible plies, the fourth occurrence is a draw unless only one side kept attacking throughout, in which case that side loses.",
      },
    },
    {
      value: "repetition:forbid-any",
      label: { ja: "既出局面の再現禁止", en: "Forbid any repetition" },
      chip: { ja: "既出局面禁止", en: "Forbid repeats" },
      description: {
        ja: "同じ手番の既出局面を再現する着手そのものを不合法として禁止します。",
        en: "Forbids any move that reproduces an earlier position with the same side to move.",
      },
    },
    {
      value: "repetition:forbid-fourth",
      label: { ja: "4回目の出現禁止", en: "Forbid fourth occurrence" },
      chip: { ja: "4回目再現禁止", en: "Forbid 4th" },
      description: {
        ja: "同じ手番の同一局面が4回目に現れる着手だけを不合法として禁止します。",
        en: "Forbids only moves that would cause a position with the same side to move to occur a fourth time.",
      },
    },
  ],
};

const EXHAUSTION_GROUP: GroupMetadata<ExhaustionOption> = {
  key: "exhaustion",
  field: "exhaustion",
  label: { ja: "終局", en: "Game end" },
  baseLegend: { ja: "駒枯れの裁定", en: "Exhaustion rule" },
  modifierLegend: { ja: "終局に関する追加特例", en: "Additional game-end exceptions" },
  note: {
    ja: "「王駒」とは、王将、玉将、および太子を指します。",
    en: "“Royal piece” means a King or Crown Prince.",
  },
  standard: "exhaustion:standard",
  options: [
    {
      value: "exhaustion:standard",
      label: { ja: "連盟標準の駒枯れ", en: "Standard exhaustion" },
      chip: { ja: "標準の駒枯れ", en: "Standard exhaustion" },
      description: {
        ja: "双方に王駒が1枚ずつで一方にだけ余分な駒が1枚残る場合に裁定します。歩兵と仲人は成りが必要で、直後の取り返しを認めます。",
        en: "Adjudicates when each side has one royal and only one side has one extra piece (Pawns and Go-Betweens must promote; immediate recapture is allowed).",
      },
    },
    {
      value: "exhaustion:none",
      label: { ja: "駒枯れを採用しない", en: "No exhaustion rule" },
      chip: { ja: "駒枯れなし", en: "No exhaustion" },
      description: {
        ja: "駒枯れや裸玉では終局せず、王駒の詰みまたは捕獲だけで勝敗を決めます。",
        en: "Does not adjudicate exhaustion or bare kings; games end only by checkmate or royal capture.",
      },
    },
    {
      value: "exhaustion:immediate-bare-king",
      label: { ja: "Lishogi式裸玉即時裁定", en: "Immediate bare-king loss" },
      chip: { ja: "裸玉即時裁定", en: "Bare-king loss" },
      description: {
        ja: "有効な駒が王駒1枚だけになった側の敗北を、相手の駒数・王手・隣接条件を満たした時点で即時に裁定します。",
        en: "Immediately awards a loss to a bare-king side once the opponent has sufficient pieces and no immediate recapture or threat remains.",
      },
    },
  ],
};

export const GROUP_METADATA = [
  LION_GROUP,
  PROMOTION_GROUP,
  REPETITION_GROUP,
  EXHAUSTION_GROUP,
] as const;

export const MODIFIER_METADATA: readonly ModifierMetadata[] = [
  {
    value: "kirin-promotion-recapture",
    group: "lion-counter",
    label: { ja: "麒麟成獅子の直後取り返し", en: "Recapture Kirin-promoted Lion" },
    chip: { ja: "麒麟成獅子取り返し", en: "Kirin-Lion recapture" },
    description: {
      ja: "麒麟が獅子を取って同じ着手で獅子へ成った場合、その新しい獅子を直後に取り返すことを認めます。",
      en: "Allows immediately recapturing a Lion newly promoted from a Kirin that just captured a Lion.",
    },
  },
  {
    value: "per-step-protection",
    group: "lion-counter",
    label: { ja: "段階別に足を判定する", en: "Judge protection per step" },
    chip: { ja: "段階別足判定", en: "Per-step protection" },
    description: {
      ja: "相手獅子の唯一の足である歩兵か仲人を第1段階で取った直後に足が消えたとみなし、第2段階で獅子を取ることを認めます。",
      en: "Treats a Pawn or Go-Between protector captured on step 1 as removed, allowing capturing the Lion on step 2.",
    },
  },
  {
    value: "lance-last-rank-rescue",
    group: "promotion",
    label: { ja: "香車の最奥段救済", en: "Lance last-rank rescue" },
    chip: { ja: "香車最奥段救済", en: "Lance rescue" },
    description: {
      ja: "香車にも歩兵と同様に、最奥段へ進む非捕獲着手で追加の成る機会を与えます。",
      en: "Gives Lances an extra non-capturing promotion chance upon reaching the last rank, like Pawns.",
    },
  },
  {
    value: "go-between-last-rank-rescue",
    group: "promotion",
    label: { ja: "仲人の最奥段救済", en: "Go-Between last-rank rescue" },
    chip: { ja: "仲人最奥段救済", en: "Go-Between rescue" },
    description: {
      ja: "仲人にも歩兵と同様に、最奥段へ進む非捕獲着手で追加の成る機会を与えます。",
      en: "Gives Go-Betweens an extra non-capturing promotion chance upon reaching the last rank, like Pawns.",
    },
  },
  {
    value: "deferred-pawn-last-rank-only",
    group: "promotion",
    label: { ja: "HaChu式歩兵の成り", en: "Deferred Pawn last-rank only" },
    chip: { ja: "HaChu式歩兵成り", en: "HaChu Pawn promo" },
    description: {
      ja: "歩兵の最奥段非捕獲救済を廃し、入陣時に不成を選んだ歩兵は以後、最奥段への成れる着手でのみ強制的に成ります。",
      en: "Replaces the Pawn last-rank rescue: a Pawn that declined on entry can promote only on a promotable move to the last rank (forced).",
    },
  },
  {
    value: "forced-last-rank-promotion",
    group: "promotion",
    label: { ja: "歩兵・香車の最奥段強制成り", en: "Forced last-rank promotion" },
    chip: { ja: "最奥段強制成り", en: "Forced last-rank" },
    description: {
      ja: "歩兵と香車が成れる着手で最奥段へ到達する場合、不成を選べず必ず成ります。",
      en: "Pawns and Lances reaching the last rank on a promotable move must promote.",
    },
  },
  {
    value: "royal-capture-only",
    group: "exhaustion",
    label: { ja: "王駒の実捕獲で終局する", en: "Royal capture only" },
    chip: { ja: "王駒実捕獲終局", en: "Royal capture only" },
    description: {
      ja: "詰みだけでは終局せず、最後の王駒が実際に取られるまで対局を続けます。",
      en: "Checkmate alone does not end the game; play continues until the last royal piece is actually captured.",
    },
  },
];

export const RULE_GROUP_OPTIONS = [
  ["lion-counter:protected", "lion-counter:protected-non-lion", "lion-counter:unconditional-non-lion"],
  ["promotion:standard", "promotion:one-move-recovery", "promotion:zone-with-entry-delay"],
  ["repetition:fourfold-draw", "repetition:forbid-any", "repetition:forbid-fourth"],
  ["exhaustion:standard", "exhaustion:none", "exhaustion:immediate-bare-king"],
] as const;

export function applyRulePreset(preset: RulePresetName): RuleSelection {
  switch (preset) {
    case "JCSA":
      return {
        lionCounter: RULE_GROUP_OPTIONS[0][0],
        promotion: RULE_GROUP_OPTIONS[1][0],
        repetition: RULE_GROUP_OPTIONS[2][0],
        exhaustion: RULE_GROUP_OPTIONS[3][0],
        modifiers: new Set(),
      };
    case "lishogi":
      return {
        lionCounter: RULE_GROUP_OPTIONS[0][2],
        promotion: RULE_GROUP_OPTIONS[1][0],
        repetition: RULE_GROUP_OPTIONS[2][0],
        exhaustion: RULE_GROUP_OPTIONS[3][2],
        modifiers: new Set(["kirin-promotion-recapture", "lance-last-rank-rescue", "royal-capture-only"]),
      };
    case "hachu":
      return {
        lionCounter: RULE_GROUP_OPTIONS[0][2],
        promotion: RULE_GROUP_OPTIONS[1][0],
        repetition: RULE_GROUP_OPTIONS[2][1],
        exhaustion: RULE_GROUP_OPTIONS[3][1],
        modifiers: new Set([
          "per-step-protection",
          "deferred-pawn-last-rank-only",
          "forced-last-rank-promotion",
          "royal-capture-only",
        ]),
      };
  }
}

export function parseCanonicalRules(canonical: string): RuleSelection {
  const tokens = canonical.split("+");
  function group<T extends string>(options: readonly T[]): T {
    const matched = options.filter((option) => tokens.includes(option));
    if (matched.length !== 1) throw new Error(`Invalid rule group: ${options[0]}`);
    return matched[0]!;
  }
  const selection = {
    lionCounter: group(RULE_GROUP_OPTIONS[0]),
    promotion: group(RULE_GROUP_OPTIONS[1]),
    repetition: group(RULE_GROUP_OPTIONS[2]),
    exhaustion: group(RULE_GROUP_OPTIONS[3]),
    modifiers: new Set(RULE_MODIFIERS.filter((option) => tokens.includes(option))),
  };
  if (formatRulesExpression(selection) !== canonical) throw new Error(`Noncanonical rules: ${canonical}`);
  return selection;
}

export function formatRulesExpression(selection: RuleSelection): string {
  const modifiers = RULE_MODIFIERS.filter((option) => selection.modifiers.has(option));
  return [
    selection.lionCounter,
    ...modifiers.filter((option) => RULE_MODIFIERS.indexOf(option) < 2),
    selection.promotion,
    ...modifiers.filter((option) => RULE_MODIFIERS.indexOf(option) >= 2 && RULE_MODIFIERS.indexOf(option) < 6),
    selection.repetition,
    selection.exhaustion,
    ...modifiers.filter((option) => option === "royal-capture-only"),
  ].join("+");
}

export function matchingPreset(selection: RuleSelection): RulePresetName | "custom" {
  return (
    RULE_PRESETS.find((preset) => formatRulesExpression(applyRulePreset(preset)) === formatRulesExpression(selection)) ??
    "custom"
  );
}

export interface RuleDifferenceChip {
  readonly id: string;
  readonly group: RuleGroupKey;
  readonly label: string;
  readonly description: string;
}

export function describeRuleDifferences(selection: RuleSelection): readonly RuleDifferenceChip[] {
  const chips: RuleDifferenceChip[] = [];
  for (const group of GROUP_METADATA) {
    const value = selection[group.field];
    if (value !== group.standard) {
      const option = group.options.find((item) => item.value === value);
      if (option === undefined) throw new Error(`Unknown rule option: ${value}`);
      chips.push({
        id: option.value,
        group: group.key,
        label: tr(option.chip),
        description: tr(option.description),
      });
    }
    for (const modifier of MODIFIER_METADATA) {
      if (modifier.group === group.key && selection.modifiers.has(modifier.value)) {
        chips.push({
          id: modifier.value,
          group: group.key,
          label: tr(modifier.chip),
          description: tr(modifier.description),
        });
      }
    }
  }
  return chips;
}

export function groupStatus(
  selection: RuleSelection,
  group: (typeof GROUP_METADATA)[number],
): { readonly text: string; readonly different: boolean } {
  const baseChanged = selection[group.field] !== group.standard;
  const activeModifiers = MODIFIER_METADATA.filter(
    (item) => item.group === group.key && selection.modifiers.has(item.value),
  ).length;
  if (!baseChanged && activeModifiers === 0) {
    return { text: tr({ ja: "標準", en: "Standard" }), different: false };
  }
  if (baseChanged && activeModifiers === 0) {
    return { text: tr({ ja: "変更", en: "Changed" }), different: true };
  }
  if (!baseChanged) {
    return {
      text: tr({ ja: `特例 +${activeModifiers}`, en: `+${activeModifiers} extra` }),
      different: true,
    };
  }
  return {
    text: tr({ ja: `変更・+${activeModifiers}`, en: `Changed +${activeModifiers}` }),
    different: true,
  };
}


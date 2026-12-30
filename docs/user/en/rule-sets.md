# Rule sets

English | [日本語](../ja/rule-sets.md)

Minase requires a rule set (via `RuleSet` or `RulesFile`) to start a game.
This guide explains the built-in presets, how to write rule sets, and what each option and modifier flag does.
For formal definitions and historical sources, see Articles 29 to 33 of the [rulebook](../../rules/chu-shogi.md) (Japanese).

## Presets

Preset and option names are ASCII case-insensitive.

| Preset | Description | Equivalent option list |
|---|---|---|
| `JCSA` | Japan Chu Shogi Association rules, with the repetition rule replaced by `repetition:fourfold-draw` | `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard` |
| `lishogi` | The rules used on lishogi | `lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only` |
| `hachu` | HaChu's default settings ("Okazaki rule" off, "Promote on entry" on, "Allow repeats" off) | `lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only` |

## How to specify a rule set

`RuleSet` accepts three forms.

### 1. Preset

Pass one preset name directly, such as `JCSA`, `lishogi`, or `hachu`.

### 2. Preset with changes (diff form)

Start with a preset name and append only the changes, separated by `+`.

- A group option (`key:value`) replaces the preset's choice in that group.
- A modifier flag enables that modifier.
- A modifier flag prefixed with `no-` removes a modifier enabled by the preset.

For example, `lishogi+exhaustion:none` is lishogi without bare-king adjudication, and `lishogi+no-kirin-promotion-recapture` drops one modifier.
A change that leaves the preset unchanged is rejected (for example, `lishogi+royal-capture-only`, because `lishogi` already enables that modifier), as are duplicate group or modifier entries and `no-` without a leading preset.

### 3. Complete list

Write no preset and include exactly one option from each of the four groups (`lion-counter:`, `promotion:`, `repetition:`, and `exhaustion:`), plus any modifier flags, separated by `+`.
Item order does not matter.
For example, `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard` is equivalent to `JCSA`.

## Rules file (`RulesFile`)

Instead of joining items with `+`, you can write any of the three forms above in a text file with one item (a preset, group option, or modifier flag) per line, using `#` to start a comment.
Pass the file path with `setoption name RulesFile value /path/to/rules.txt` in USI or `option RulesFile=/path/to/rules.txt` in CECP instead of setting `RuleSet`.

```text
# lishogi without bare-king adjudication
lishogi
exhaustion:none
```

## Option groups

Every rule set selects one option from each of the four groups below.

### Lion recapture (`lion-counter:`)

| Option | Behavior |
|---|---|
| `lion-counter:protected` | After a non-lion captures a lion, the opponent cannot recapture a protected lion on the next move, but may recapture an unprotected lion immediately (JCSA / Okazaki rule). |
| `lion-counter:protected-non-lion` | Same protection check as `lion-counter:protected`, but the restriction applies only when recapturing with a non-lion piece. Lion-captures-lion still follows normal lion capture rules (HaChu with "Okazaki rule" enabled). |
| `lion-counter:unconditional-non-lion` | After a non-lion captures a lion, the opponent cannot recapture a lion with a non-lion piece on the next move regardless of protection. Lion-captures-lion still follows normal lion capture rules (lishogi / HaChu default). |

### Promotion (`promotion:`)

| Option | Behavior |
|---|---|
| `promotion:standard` | Standard JCSA promotion rules: promote on entering the promotion zone, or after deferring, on capturing inside or while leaving the zone, or on leaving and re-entering the zone (a deferred pawn may also promote without capturing on reaching the farthest rank). |
| `promotion:one-move-recovery` | A piece that declines promotion on a move ending in the promotion zone regains the right to promote on a non-capturing move ending in the zone after making one more move ending in the zone (George Hodges's *Middle Shogi Manual* style). |
| `promotion:zone-with-entry-delay` | Non-capturing moves starting or ending in the promotion zone may promote. A piece that enters the zone and declines promotion cannot promote on a non-capturing move on that side's next turn, though capturing promotions remain allowed (HaChu with "Promote on entry" disabled). |

### Repetition (`repetition:`)

| Option | Behavior |
|---|---|
| `repetition:fourfold-draw` | Adjudicated on the 4th occurrence of the same position once at least 12 consecutive reversible plies have elapsed since the start of the game or the last irreversible move. It is a draw unless only one side made exclusively attacking moves during the cycle, in which case that side loses (lishogi). |
| `repetition:forbid-any` | Any move that repeats a previously seen position with the same side to move is illegal (HaChu default). |
| `repetition:forbid-fourth` | Only a move that would cause the 4th occurrence of a previously seen position with the same side to move is illegal; the 2nd and 3rd occurrences remain legal. |

Minase does not offer the JCSA initiator-obligation repetition rule (`repetition:initiator-obligation` in the rulebook) as a selectable option.

### Bare king and exhaustion (`exhaustion:`)

| Option | Behavior |
|---|---|
| `exhaustion:standard` | Standard JCSA bare-king rule: a lone royal (ignoring immobile farthest-rank pawns and lances) loses against a royal plus one extra piece, except an unpromoted pawn or go-between must promote first, and the bare-king side gets one grace move if it is to move and can immediately capture the extra piece or the opponent's last royal. Two bare kings that cannot capture each other draw. |
| `exhaustion:none` | No bare-king adjudication; games end only by checkmate, royal capture, repetition, or having no legal moves (HaChu default). |
| `exhaustion:immediate-bare-king` | Lishogi bare-king rule: a bare king loses immediately when the opponent has at least 2 valuable pieces (including a royal, excluding pawns, go-betweens, and immobile farthest-rank lances), the bare-king side cannot capture an opponent royal on the next move, and the opponent either has 3 or more such pieces or none of them is adjacent to the bare king. Two bare kings that cannot capture each other draw. |

## Modifier flags

Modifier flags are optional rules that can be added to any rule set, or removed from a preset with `no-`.

| Modifier | Behavior |
|---|---|
| `kirin-promotion-recapture` | Allows immediately recapturing a lion that was just promoted from a kirin capturing a lion (lishogi). |
| `per-step-protection` | When a lion uses a two-step move to capture an opponent's lion, checks protection after removing a pawn or go-between taken on the first step, allowing the second step to capture the lion if that piece was its only protector (HaChu). |
| `lance-last-rank-rescue` | Gives a lance that declined promotion an extra chance to promote without capturing on reaching the farthest rank, like a pawn (lishogi / JCSA correspondence rule). |
| `go-between-last-rank-rescue` | Gives a go-between that declined promotion an extra chance to promote without capturing on reaching the farthest rank, like a pawn (Okazaki rule). |
| `deferred-pawn-last-rank-only` | Replaces the standard farthest-rank pawn rescue: a pawn that declined promotion on entering the zone can only promote (and must promote) on an eligible move ending on the farthest rank (HaChu). |
| `forced-last-rank-promotion` | Forward-only pieces (pawns and lances) must promote whenever making an eligible promotion move to the farthest rank (HaChu). |
| `royal-capture-only` | Checkmate alone does not end the game; play continues until the last royal is actually captured (lishogi / HaChu). |

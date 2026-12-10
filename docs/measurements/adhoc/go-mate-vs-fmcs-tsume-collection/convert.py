"""fmcs付属の作品集の問題（fmcs-tsume-collection の problems.csv）を minase 用のSFENへ変換する。

引数: <fmcs-tsume-collectionの測定ディレクトリ> <出力ディレクトリ>
出力ディレクトリに positions.csv（id, 手数, SFEN）を書く。攻め方を先手とし、手番は先手である。
"""
import csv, sys
from pathlib import Path

# fmcsの駒面 → minaseのSFENの駒文字（成駒は + を前置する）。
GLYPH = {
    "歩": "P", "と": "+P", "玉": "K", "王": "K", "金": "G", "ヒ": "+G", "銀": "S", "立": "+S",
    "銅": "C", "黄": "+C", "猛": "F", "豹": "F", "ク": "+F", "香": "L", "白": "+L", "駒": "+L",
    "反": "A", "鯨": "+A", "盲": "T", "虎": "T", "鹿": "+T", "酔": "E", "醉": "E", "象": "E",
    "太": "+E", "麒": "O", "師": "+O", "鳳": "X", "本": "+X", "横": "M", "猪": "+M", "竪": "V",
    "牛": "+V", "角": "B", "マ": "+B", "飛": "R", "リ": "+R", "馬": "H", "鷹": "+H", "龍": "D",
    "鷲": "+D", "獅": "N", "奔": "Q", "仲": "I", "卆": "+I", "卒": "+I", "豕": "+I",
}
FILES = "123456789abc"
RANKS = "123456789ABC"


def parse_side(text):
    """「17奔25金a9馬」を {(筋, 段): 駒面} へ変換する。筋と段は1始まり。"""
    text = "".join(text.split())
    if len(text) % 3:
        raise ValueError(f"駒列の長さが3の倍数でない: {text!r}")
    pieces = {}
    for i in range(0, len(text), 3):
        file, rank, glyph = text[i], text[i + 1].upper(), text[i + 2]
        square = (FILES.index(file) + 1, RANKS.index(rank) + 1)
        if square in pieces or glyph not in GLYPH:
            raise ValueError(f"駒を読めない: {text[i:i + 3]!r}")
        pieces[square] = glyph
    return pieces


def to_sfen(attacker, defender):
    rows = []
    for rank in range(1, 13):
        row, empty = "", 0
        for file in range(12, 0, -1):
            if (file, rank) in attacker:
                letter = GLYPH[attacker[(file, rank)]]
            elif (file, rank) in defender:
                letter = GLYPH[defender[(file, rank)]].lower()
            else:
                empty += 1
                continue
            row += (str(empty) if empty else "") + letter
            empty = 0
        rows.append(row + (str(empty) if empty else ""))
    return "/".join(rows) + " b - 1"


def main():
    src, out = Path(sys.argv[1]), Path(sys.argv[2])
    rows = []
    for p in csv.DictReader(open(src / "problems.csv")):
        body = p["body"]
        if not body.startswith("最善詰 "):
            raise ValueError(f"{p['id']}: 規則名が最善詰でない")
        sides, limit = body[len("最善詰 "):].rsplit("#", 1)
        attacker_text, defender_text = sides.split(",")
        rows.append({"id": p["id"], "limit": int(limit),
                     "sfen": to_sfen(parse_side(attacker_text), parse_side(defender_text))})
    with open(out / "positions.csv", "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0]))
        w.writeheader(); w.writerows(rows)
    print(len(rows))


if __name__ == "__main__":
    main()

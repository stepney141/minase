"""Prepare the two intervention builds and a separate counting probe from e0575487."""

import json
import runpy
import struct
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

DIRECT = Path("crates/minase/src/eval/nnue/network/direct.rs")
ORDER = Path("crates/minase/src/search/alphabeta/ordering.rs")
LIB = Path("crates/minase/src/lib.rs")
LOAD = """        let from = self.linear[features::feature_index(side, piece, mv.from)];
        let to = self.linear[features::feature_index(side, moved, mv.to)];"""
FIXED = """        let weight = |row: usize| -> [i16; 2] {
            let bytes = include_bytes!("order-@key.bin");
            std::array::from_fn(|phase| {
                let pos = row * 4 + phase * 2;
                i16::from_le_bytes([bytes[pos], bytes[pos + 1]])
            })
        };
        let from = weight(features::feature_index(side, piece, mv.from));
        let to = weight(features::feature_index(side, moved, mv.to));"""
DELTA = """        let delta = std::array::from_fn(|i| i32::from(to[i]) - i32::from(from[i]));
        interpolate(position.occupied().popcount(), delta)"""
PROBE = """        let diff = |a: [i16;2],b: [i16;2]| -> i64 {
            let delta = std::array::from_fn(|i| i32::from(b[i]) - i32::from(a[i]));
            interpolate(position.occupied().popcount(), delta)
        };
        let original = diff(from,to);
        let value_u = {
@u
            diff(from,to)
        };
        let value_c = {
@c
            diff(from,to)
        };
        static MODE: std::sync::OnceLock<(bool, bool)> = std::sync::OnceLock::new();
        let &(eval_c, order_c) = MODE.get_or_init(|| match std::env::var("QR_MODE").unwrap().as_str() {
            "uu" => (false,false),
            "uc" => (false,true),
            "cc" => (true,true),
            "cu" => (true,false),
            _ => panic!("unexpected table assignment"),
        });
        assert_eq!(original, if eval_c { value_c } else { value_u });
        let (chosen,inverse) = if order_c { (value_c,value_u) } else { (value_u,value_c) };
        assert!(crate::QR.replace(Some(inverse)).is_none());
        chosen"""
SLOT = """
std::thread_local! {
    pub(crate) static QR: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}
"""
STATS = """
                    if len > 1 {
                        let keys = &self.quiet_order;
                        let mut tied = 0;
                        let mut reversed = 0;
                        let mut changed = 0;
                        for i in 0..len {
                            for j in 0..i {
                                if keys[i].0 != keys[j].0 { continue; }
                                tied += 1;
                                let x = keys[i].1.cmp(&keys[j].1);
                                let y = alternative[i].1.cmp(&alternative[j].1);
                                if x.is_lt() && y.is_gt() || y.is_lt() && x.is_gt() {
                                    reversed += 1;
                                }
                                changed += usize::from((keys[i] < keys[j]) != (alternative[i] < alternative[j]));
                            }
                        }
                        let head = usize::from(keys.iter().min().unwrap().2 != alternative.iter().min().unwrap().2);
                        eprintln!("QR {len} {} {tied} {reversed} {changed} {head}", len * (len-1) / 2);
                    }"""


def replace(source, before, after):
    assert source.count(before) == 1, before
    return source.replace(before, after)


def build(d, raw, archive, subdir, tag):
    policy = json.loads((d / "policy.json").read_bytes())
    assert tag in ["u", "c", "probe"]
    src = d / "source"
    for path in [LIB, DIRECT, ORDER]:
        buf = subprocess.check_output(["git", "show", policy["commit"] + ":" + str(path)])
        if tag == "u":
            assert (src / path).read_bytes() == buf
        (src / path).write_bytes(buf)
    convert = runpy.run_path(str(subdir / "convert.py"))["convert"]
    table = {}
    for key, label in [("u", "before"), ("c", "corrected")]:
        data = (raw / (label + ".bin")).read_bytes()
        net = policy["converted_sha256"][key]
        assert sha256(data).hexdigest() == policy["originals"][key]
        converted = (archive / (net + ".bin")).read_bytes()
        assert sha256(converted).hexdigest() == net and convert(data) == converted
        row = data[192 : 192 + 54720]
        table[key] = struct.unpack("<27360h", row)
        (src / DIRECT.parent / ("order-" + key + ".bin")).write_bytes(row)
    assert table["u"][1::2] == table["c"][1::2]
    assert sum(a != b for a, b in zip(*table.values(), strict=True)) == 6016
    code = (src / DIRECT).read_text()
    if tag == "probe":
        assert LOAD + "\n" + DELTA in code
        code = replace(
            code,
            DELTA,
            PROBE.replace("@u", FIXED.replace("@key", "u")).replace(
                "@c", FIXED.replace("@key", "c")
            ),
        )
        (src / LIB).write_text((src / LIB).read_text() + SLOT)
        order = (src / ORDER).read_text()
        start = "                    for moves in self.quiets.chunk_by(|a, b| a.from == b.from) {"
        order = replace(
            order, start, "                    let mut alternative = Vec::new();\n" + start
        )
        end = "                            ));\n                        }\n                        offset += moves.len();"
        order = replace(
            order,
            end,
            """                            ));
                            let alt = crate::QR.take().expect("only Direct here");
                            alternative.push((self.quiet_order.last().unwrap().0, Reverse(alt), index));
                        }
                        offset += moves.len();""",
        )
        target = "                    let len = self.quiet_order.len();"
        (src / ORDER).write_text(replace(order, target, target + STATS))
    else:
        code = replace(code, LOAD, FIXED.replace("@key", tag))
    (src / DIRECT).write_text(code)
    for path in [LIB, DIRECT, ORDER]:
        print(tag, path, sha256((src / path).read_bytes()).hexdigest())


if __name__ == "__main__":
    assert __debug__
    build(*map(Path, sys.argv[1:5]), sys.argv[5])

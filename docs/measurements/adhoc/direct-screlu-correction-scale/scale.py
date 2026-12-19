"""Apply a rational multiple of the midgame correction without retraining."""
from hashlib import sha256
from pathlib import Path
import json
import runpy
import struct
import sys


def scaled(src, out, numerators):
    lookup = runpy.run_path(str(src / "adhoc/direct-screlu-correction-and-piece-removal/source.py"))
    convert = runpy.run_path(str(src / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"))["convert"]
    raw = [lookup["payload"](k, out) for k in ("before","corrected")]
    pre, post = [lookup["sections"](b) for b in raw]
    assert [k for k in pre if pre[k] != post[k]] == ["linear_midgame"]
    base = pre["linear_midgame"]
    delta = [b-a for a,b in zip(base,post["linear_midgame"],strict=True)]
    assert sum(d != 0 for d in delta) == 6016 and not any(delta[13536:])
    for row in range(47*144):
        state, square = divmod(row,144)
        rank, file = divmod(square,12)
        assert delta[row] == delta[row + 11 - 2*file]
        assert delta[row] == -delta[(47+state)*144+(11-rank)*12+file]
    expected = {0:"d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264",
                2:"d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"}
    manifest = {}
    for n in numerators:
        # The inputs are small integers and each half-integer is exactly representable.
        weights = tuple(a + round(d*n/2) for a,d in zip(base,delta,strict=True))
        tensor = bytearray(raw[0])
        for i,w in enumerate(weights):
            struct.pack_into("<h",tensor,192+4*i,w)
        tensor[144:176] = sha256(tensor[192:]).digest()
        check = lookup["sections"](tensor)
        assert check == dict(pre,linear_midgame=weights)
        if n in expected:
            assert tensor == raw[n//2]
        payload = convert(bytes(tensor))
        digest = sha256(payload).hexdigest()
        if n in expected:
            assert digest == expected[n]
        with (out/(digest+".bin")).open("xb") as file:
            file.write(payload)
        manifest[n] = dict(sha256=digest,multiplier=n/2,minimum=min(weights),maximum=max(weights),
                           changed=sum(w!=b for w,b in zip(weights,base,strict=True)))
    with (out/"weights.json").open("x") as f:
        json.dump(manifest,f,indent=2)


if __name__=="__main__":
    scaled(Path(sys.argv[1]),Path(sys.argv[2]),[0, 1, 2, 3])

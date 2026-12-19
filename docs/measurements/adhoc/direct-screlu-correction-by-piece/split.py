"""Isolate the existing midgame correction for unpromoted pawns and go-betweens."""
from hashlib import sha256
from pathlib import Path
import runpy
import struct
import sys


def main(work, directory):
    docs = work / "docs/measurements"
    lookup = runpy.run_path(str(docs / "adhoc/direct-screlu-correction-and-piece-removal/source.py"))
    convert = runpy.run_path(str(docs / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"))["convert"]
    raw = [lookup["payload"](key, directory) for key in ("before", "corrected")]
    left,right = map(lookup["sections"],raw)
    assert [k for k in left if left[k]!=right[k]] == ["linear_midgame"]
    # The 144 features for the lion-capture square do not encode a board piece.
    selected = {(side*47+state)*144+square
                for side in (0,1) for state in (29,30) for square in range(144)}
    assert len(selected)==576 and max(selected)<13536
    pre,post = left["linear_midgame"],right["linear_midgame"]
    changed = {i for i,(a,b) in enumerate(zip(pre,post,strict=True)) if a!=b}
    assert len(changed)==6016
    assert not any(i>=13536 for i in changed)
    print("changed",len(changed & selected),len(changed - selected))
    nets = {}
    for name,items in (("none",set()),("two",selected),("other",changed-selected),("all",changed)):
        mixed = bytearray(raw[0])
        for i in items:
            struct.pack_into("<h",mixed,192+4*i,post[i])
        mixed[144:176] = sha256(mixed[192:]).digest()
        parts=lookup["sections"](mixed)
        assert all(v==left[key] for key,v in parts.items() if key!="linear_midgame")
        nets[name] = parts["linear_midgame"]
        assert {i for i,x in enumerate(nets[name]) if x!=pre[i]}==changed & items
        if name in ("none","all"):
            assert mixed==raw[int(name=="all")]
        tensor = convert(bytes(mixed))
        digest = sha256(tensor).hexdigest()
        print(name,digest,len(tensor))
        with (directory/(digest+".bin")).open("xb") as f:
            f.write(tensor)
    assert all(a+d==b+c for a,b,c,d in zip(*nets.values(),strict=True))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
